use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use tokio::fs;

use crate::{Limits, Listing, Remote, RemoteError, RemoteObject, Result, valid_name};

/// Keeps objects as files in a folder: a network share, a USB stick, or a folder
/// that OneDrive, Proton Drive or Syncthing carries between machines. The server
/// uses the same layout for its hub.
pub struct FolderRemote {
    root: PathBuf,
    carrier: Option<Carrier>,
}

/// Another program that carries files between devices.
#[derive(Clone, Debug)]
pub struct Carrier {
    /// How messages name it.
    pub name: String,
    /// Tells which files in a folder it has uploaded, or `None` if that can't be
    /// told for this folder.
    pub uploaded: fn(folder: &Path, files: &[PathBuf]) -> Option<Vec<bool>>,
}

impl FolderRemote {
    /// A folder that all devices reach directly.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into(), carrier: None }
    }

    /// A folder that may be carried between devices by another program. What
    /// one device changes gets to the others late and in any order.
    pub fn carried(root: impl Into<PathBuf>, by: Carrier) -> Self {
        Self { root: root.into(), carrier: Some(by) }
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        if !valid_name(name) {
            return Err(RemoteError::Other(format!("{name} is not a valid object name.")));
        }
        // Spread files over 256 folders so none of them grows too long to list.
        let shard = name.bytes().fold(0u8, |sum, b| sum.wrapping_mul(31).wrapping_add(b));
        Ok(self.root.join(format!("{shard:02x}")).join(name))
    }

    fn fail(&self, path: &Path, error: std::io::Error) -> RemoteError {
        match (error.kind(), &self.carrier) {
            (ErrorKind::NotFound, _) => RemoteError::Offline(format!("the folder {}", path.display())),
            (_, Some(carrier)) if is_online_only(&error) => RemoteError::Offline(carrier.name.clone()),
            _ => RemoteError::Other(format!("{}: {error}", path.display())),
        }
    }
}

/// Windows shows files that are only online like any other. Reading one fails
/// if the program that would fetch it isn't running or has no connection.
fn is_online_only(error: &std::io::Error) -> bool {
    // ERROR_CLOUD_FILE_...: PROVIDER_NOT_RUNNING, NOT_IN_SYNC, AUTHENTICATION_FAILED,
    // INSUFFICIENT_RESOURCES, NETWORK_UNAVAILABLE, UNSUCCESSFUL, IN_USE, REQUEST_ABORTED,
    // ACCESS_DENIED, REQUEST_CANCELED, PROVIDER_TERMINATED, REQUEST_TIMEOUT, US_MESSAGE_TIMEOUT
    cfg!(windows)
        && matches!(error.raw_os_error(), Some(362 | 377 | 386..=389 | 391 | 393 | 395 | 398 | 404 | 426 | 475))
}

/// A file that was written halfway before a crash, or the second copy that a
/// carrier makes when two devices wrote the same file at once.
fn is_leftover(name: &str, modified: Option<SystemTime>) -> bool {
    let old = modified.and_then(|at| at.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(86_400));
    old && name.starts_with("hn1-") && !valid_name(name)
}

#[async_trait]
impl Remote for FolderRemote {
    fn limits(&self) -> Limits {
        match self.carrier {
            None => Limits { max_object: 32 << 20, push_interval: 10, poll_interval: 20, settle: 0 },
            // Every push is one more file to carry, and OneDrive keeps deleted
            // ones for a month.
            Some(_) => Limits { max_object: 32 << 20, push_interval: 60, poll_interval: 20, settle: 3600 },
        }
    }

    async fn list(&self, _cursor: Option<&str>) -> Result<Listing> {
        // An unplugged drive must read as offline, not as an empty library, and
        // a file that can't be seen for a moment must not count as deleted.
        let mut shards = fs::read_dir(&self.root).await.map_err(|e| self.fail(&self.root, e))?;
        let mut found = Vec::new();
        while let Some(shard) = shards.next_entry().await.map_err(|e| self.fail(&self.root, e))? {
            let folder = shard.path();
            if !shard.file_type().await.map_err(|e| self.fail(&folder, e))?.is_dir() {
                continue;
            }
            let mut files = match fs::read_dir(&folder).await {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                files => files.map_err(|e| self.fail(&folder, e))?,
            };
            while let Some(file) = files.next_entry().await.map_err(|e| self.fail(&folder, e))? {
                let name = file.file_name().to_string_lossy().into_owned();
                if !name.starts_with("hn1-") {
                    continue;
                }
                let meta = match file.metadata().await {
                    Err(e) if e.kind() == ErrorKind::NotFound => continue,
                    meta => meta.map_err(|e| self.fail(&file.path(), e))?,
                };
                let modified = meta.modified().ok();
                if valid_name(&name) {
                    found.push((modified, RemoteObject { locator: name.clone(), name, size: meta.len() }));
                } else if is_leftover(&name, modified) {
                    let _ = fs::remove_file(file.path()).await;
                }
            }
        }
        found.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        Ok(Listing { objects: found.into_iter().map(|(_, o)| o).collect(), cursor: None })
    }

    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject> {
        let path = self.path(name)?;
        fs::metadata(&self.root).await.map_err(|e| self.fail(&self.root, e))?;
        let parent = path.parent().unwrap_or(&self.root);
        fs::create_dir_all(parent).await.map_err(|e| self.fail(parent, e))?;
        // A sync client may pick the file up at any moment, so it appears whole
        // or not at all. The temporary name is one `valid_name` rejects.
        let partial = path.with_file_name(format!("{name}~"));
        fs::write(&partial, &body).await.map_err(|e| self.fail(&partial, e))?;
        fs::rename(&partial, &path).await.map_err(|e| self.fail(&path, e))?;
        Ok(RemoteObject { name: name.into(), locator: name.into(), size: body.len() as u64 })
    }

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>> {
        let path = self.path(&object.name)?;
        match fs::read(&path).await {
            Ok(body) => Ok(body),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                fs::metadata(&self.root).await.map_err(|e| self.fail(&self.root, e))?;
                Err(RemoteError::Missing(object.name.clone()))
            }
            Err(e) => Err(self.fail(&path, e)),
        }
    }

    async fn delete(&self, objects: &[RemoteObject]) -> Result<()> {
        for object in objects {
            let path = self.path(&object.name)?;
            match fs::remove_file(&path).await {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(self.fail(&path, e)),
            }
        }
        Ok(())
    }

    async fn carried(&self, objects: &[RemoteObject]) -> Option<Vec<bool>> {
        let (root, look) = (self.root.clone(), self.carrier.as_ref()?.uploaded);
        let files = objects.iter().map(|object| self.path(&object.name)).collect::<Result<Vec<_>>>().ok()?;
        tokio::task::spawn_blocking(move || look(&root, &files)).await.ok()?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn onedrive() -> Carrier {
        // As if it had uploaded everything except what is called "new".
        let uploaded = |_: &Path, files: &[PathBuf]| {
            Some(files.iter().map(|file| !file.to_string_lossy().ends_with("-new")).collect())
        };
        Carrier { name: "OneDrive".into(), uploaded }
    }

    #[tokio::test]
    async fn asks_its_carrier_what_is_uploaded() {
        let dir = tempfile::tempdir().unwrap();
        let remote = FolderRemote::carried(dir.path(), onedrive());
        let old = remote.put("hn1-p-old", b"one".to_vec()).await.unwrap();
        let new = remote.put("hn1-p-new", b"two".to_vec()).await.unwrap();
        assert_eq!(remote.carried(&[old.clone(), new]).await, Some(vec![true, false]));
        assert_eq!(FolderRemote::new(dir.path()).carried(&[old]).await, None);
    }

    #[tokio::test]
    async fn stores_lists_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let remote = FolderRemote::new(dir.path());
        let put = remote.put("hn1-p-a-1", b"one".to_vec()).await.unwrap();
        remote.put("hn1-p-a-2", b"two!".to_vec()).await.unwrap();
        std::fs::write(dir.path().join("holiday.jpg"), b"not ours").unwrap();

        let listing = remote.list(None).await.unwrap();
        assert_eq!(listing.objects.len(), 2);
        assert_eq!(remote.get(&put).await.unwrap(), b"one");

        remote.delete(std::slice::from_ref(&put)).await.unwrap();
        remote.delete(std::slice::from_ref(&put)).await.unwrap();
        assert!(matches!(remote.get(&put).await, Err(RemoteError::Missing(_))));
    }

    #[tokio::test]
    async fn missing_folder_is_offline_not_empty() {
        let dir = tempfile::tempdir().unwrap();
        let remote = FolderRemote::new(dir.path().join("unplugged"));
        assert!(matches!(remote.list(None).await, Err(RemoteError::Offline(_))));
        assert!(matches!(remote.put("hn1-x", vec![]).await, Err(RemoteError::Offline(_))));
    }

    #[tokio::test]
    async fn leftovers_go_after_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let remote = FolderRemote::carried(dir.path(), onedrive());
        let put = remote.put("hn1-b-1", b"one".to_vec()).await.unwrap();
        let shard = remote.path(&put.name).unwrap().parent().unwrap().to_owned();
        let write = |name: &str, hours: u64| {
            let file = std::fs::File::create(shard.join(name)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(hours * 3600)).unwrap();
        };
        write("hn1-b-1~", 30);
        write("hn1-b-1-DESKTOP-A1B2", 30);
        write("hn1-b-2~", 1);
        write("Holiday.JPG", 300);
        assert_eq!(remote.list(None).await.unwrap().objects, [put]);
        let mut left: Vec<_> =
            std::fs::read_dir(&shard).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["Holiday.JPG", "hn1-b-1", "hn1-b-2~"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_is_only_online_waits_for_its_carrier() {
        let path = Path::new("C:/x");
        let remote = FolderRemote::carried("C:/", onedrive());
        let not_running = remote.fail(path, std::io::Error::from_raw_os_error(362));
        assert_eq!(not_running.to_string(), "Can't reach OneDrive.");
        assert!(matches!(remote.fail(path, std::io::Error::from_raw_os_error(5)), RemoteError::Other(_)));
    }

    #[tokio::test]
    async fn refuses_names_that_leave_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let remote = FolderRemote::new(dir.path());
        for name in ["../x", "hn1-../x", "hn1-a/b", "HN1-A", "hn1-a..b"] {
            assert!(remote.put(name, vec![]).await.is_err(), "{name}");
        }
    }
}
