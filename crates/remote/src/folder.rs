use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use tokio::fs;

use crate::{Limits, Listing, Remote, RemoteError, RemoteObject, Result, valid_name};

/// Keeps objects as files in a folder: a network share, a USB stick, or a folder
/// that Proton Drive, Syncthing or another client carries between machines.
/// The server uses the same layout for its hub.
pub struct FolderRemote {
    root: PathBuf,
}

impl FolderRemote {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        if !valid_name(name) {
            return Err(RemoteError::Other(format!("{name} is not a valid object name.")));
        }
        // Spread files over 256 folders so none of them grows too long to list.
        let shard = name.bytes().fold(0u8, |sum, b| sum.wrapping_mul(31).wrapping_add(b));
        Ok(self.root.join(format!("{shard:02x}")).join(name))
    }
}

fn fail(path: &Path, error: std::io::Error) -> RemoteError {
    match error.kind() {
        ErrorKind::NotFound => RemoteError::Offline(format!("the folder {}", path.display())),
        _ => RemoteError::Other(format!("{}: {error}", path.display())),
    }
}

#[async_trait]
impl Remote for FolderRemote {
    fn limits(&self) -> Limits {
        Limits { max_object: 32 << 20, push_interval: 10, poll_interval: 20 }
    }

    async fn list(&self, _cursor: Option<&str>) -> Result<Listing> {
        // An unplugged drive must read as offline, not as an empty library.
        let mut shards = fs::read_dir(&self.root).await.map_err(|e| fail(&self.root, e))?;
        let mut found = Vec::new();
        while let Some(shard) = shards.next_entry().await.map_err(|e| fail(&self.root, e))? {
            if !shard.file_type().await.is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Ok(mut files) = fs::read_dir(shard.path()).await else { continue };
            while let Ok(Some(file)) = files.next_entry().await {
                let name = file.file_name().to_string_lossy().into_owned();
                if !valid_name(&name) {
                    continue;
                }
                let Ok(meta) = file.metadata().await else { continue };
                let modified = meta.modified().ok();
                found.push((modified, RemoteObject { locator: name.clone(), name, size: meta.len() }));
            }
        }
        found.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        Ok(Listing { objects: found.into_iter().map(|(_, o)| o).collect(), cursor: None })
    }

    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject> {
        let path = self.path(name)?;
        fs::metadata(&self.root).await.map_err(|e| fail(&self.root, e))?;
        let parent = path.parent().unwrap_or(&self.root);
        fs::create_dir_all(parent).await.map_err(|e| fail(parent, e))?;
        // A sync client may pick the file up at any moment, so it appears whole
        // or not at all. The temporary name is one `valid_name` rejects.
        let partial = path.with_file_name(format!("{name}~"));
        fs::write(&partial, &body).await.map_err(|e| fail(&partial, e))?;
        fs::rename(&partial, &path).await.map_err(|e| fail(&path, e))?;
        Ok(RemoteObject { name: name.into(), locator: name.into(), size: body.len() as u64 })
    }

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>> {
        let path = self.path(&object.name)?;
        match fs::read(&path).await {
            Ok(body) => Ok(body),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                fs::metadata(&self.root).await.map_err(|e| fail(&self.root, e))?;
                Err(RemoteError::Missing(object.name.clone()))
            }
            Err(e) => Err(fail(&path, e)),
        }
    }

    async fn delete(&self, objects: &[RemoteObject]) -> Result<()> {
        for object in objects {
            let path = self.path(&object.name)?;
            match fs::remove_file(&path).await {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(fail(&path, e)),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    async fn refuses_names_that_leave_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let remote = FolderRemote::new(dir.path());
        for name in ["../x", "hn1-../x", "hn1-a/b", "HN1-A", "hn1-a..b"] {
            assert!(remote.put(name, vec![]).await.is_err(), "{name}");
        }
    }
}
