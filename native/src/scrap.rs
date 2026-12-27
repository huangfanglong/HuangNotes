//! Small files beside the library that the app writes for itself.

use std::fs;
use std::io::Result;
use std::path::{Path, PathBuf};

/// A folder of files of one kind.
#[derive(Clone, Debug)]
pub struct Scraps {
    folder: PathBuf,
    end: &'static str,
}

impl Scraps {
    pub fn new(folder: PathBuf, end: &'static str) -> Self {
        Self { folder, end }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Names are ids of notes. Anything else could lead out of the folder.
    fn path(&self, name: &str) -> Option<PathBuf> {
        let good = !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric());
        good.then(|| self.folder.join(format!("{name}.{}", self.end)))
    }

    pub fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)?).ok()
    }

    pub fn write(&self, name: &str, text: &str) -> Result<PathBuf> {
        let path = self.path(name).ok_or_else(|| std::io::Error::other("no name for a file"))?;
        whole(&path, text)?;
        Ok(path)
    }

    pub fn remove(&self, name: &str) {
        if let Some(path) = self.path(name) {
            let _ = fs::remove_file(path);
        }
    }

    /// Removes all files of this kind.
    pub fn clear(&self) {
        for path in fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                // Left by a browser part that hadn't let go of it.
                let _ = fs::remove_dir_all(path);
            } else if path.extension().is_some_and(|end| end == self.end) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

/// Writes all of a file or nothing of it.
pub fn whole(path: &Path, text: &str) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, text)?;
    fs::rename(partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrap_is_there_until_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let scraps = Scraps::new(dir.path().join("drafts"), "json");
        assert_eq!(scraps.read("abc"), None);
        scraps.write("abc", "one").unwrap();
        scraps.write("abc", "two").unwrap();
        assert_eq!(scraps.read("abc").as_deref(), Some("two"));
        scraps.remove("abc");
        assert_eq!(scraps.read("abc"), None);
        scraps.write("x", "1").unwrap();
        fs::write(dir.path().join("drafts/other.txt"), "stays").unwrap();
        scraps.clear();
        assert_eq!((scraps.read("x"), fs::read_dir(dir.path().join("drafts")).unwrap().count()), (None, 1));
    }

    #[test]
    fn a_name_never_leads_out_of_the_folder() {
        let scraps = Scraps::new("folder".into(), "json");
        for name in ["", "../library", "a/b", "a\\b", "C:", "x.y"] {
            assert!(scraps.path(name).is_none() && scraps.write(name, "").is_err(), "{name}");
        }
    }
}
