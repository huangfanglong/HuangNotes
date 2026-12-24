//! Passwords, sessions and keys this device needs to sync on its own.
//!
//! They sit in one encrypted file. Its key is in the operating system's
//! credential store, which on Windows can't hold anything as large as a
//! Telegram session. A server has no such store and keeps the key in a file
//! next to it, readable by its own user only.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use huangnotes_core::Key;
use parking_lot::Mutex;

use crate::error::{CallError, Result};

pub struct Secrets {
    file: PathBuf,
    key: Key,
    values: Mutex<BTreeMap<String, String>>,
    /// The key is in the operating system's credential store.
    pub in_keychain: bool,
}

const ABOUT: &str = "secrets";

impl Secrets {
    /// `account` names the entry in the credential store. `None` keeps the key
    /// in a file.
    pub fn open(dir: &Path, account: Option<&str>) -> Result<Self> {
        fs::create_dir_all(dir)?;
        let file = dir.join("secrets.bin");
        let from_store = account.and_then(|account| match store_key(account) {
            Ok(key) => Some(key),
            Err(e) => {
                tracing::warn!("no credential store, keeping the key in a file: {e}");
                None
            }
        });
        let in_keychain = from_store.is_some();
        let key = match from_store {
            Some(key) => key,
            None => file_key(&dir.join("secrets.key"))?,
        };
        let values = match fs::read(&file) {
            Ok(sealed) => {
                key.open(ABOUT, &sealed).and_then(|plain| serde_json::from_slice(&plain).ok()).unwrap_or_else(|| {
                    tracing::warn!("saved sign-ins can't be read and have to be entered again");
                    BTreeMap::new()
                })
            }
            Err(_) => BTreeMap::new(),
        };
        Ok(Self { file, key, values: Mutex::new(values), in_keychain })
    }

    pub fn get(&self, name: &str) -> Option<String> {
        self.values.lock().get(name).cloned()
    }

    pub fn set(&self, name: &str, value: &str) -> Result<()> {
        let mut values = self.values.lock();
        if values.get(name).is_some_and(|v| v == value) {
            return Ok(());
        }
        values.insert(name.to_owned(), value.to_owned());
        self.save(&values)
    }

    /// Removes every secret whose name starts with `prefix`.
    pub fn forget(&self, prefix: &str) -> Result<()> {
        let mut values = self.values.lock();
        values.retain(|name, _| !name.starts_with(prefix));
        self.save(&values)
    }

    fn save(&self, values: &BTreeMap<String, String>) -> Result<()> {
        let sealed = self.key.seal(ABOUT, &serde_json::to_vec(values)?);
        write_private(&self.file, &sealed)?;
        Ok(())
    }
}

fn store_key(account: &str) -> Result<Key, keyring::Error> {
    let entry = keyring::Entry::new("HuangNotes", account)?;
    match entry.get_password() {
        Ok(text) => match Key::from_text(&text) {
            Some(key) => Ok(key),
            None => new_key(&entry),
        },
        Err(keyring::Error::NoEntry) => new_key(&entry),
        Err(e) => Err(e),
    }
}

fn new_key(entry: &keyring::Entry) -> Result<Key, keyring::Error> {
    let key = Key::generate();
    entry.set_password(&key.to_text())?;
    Ok(key)
}

fn file_key(path: &Path) -> Result<Key> {
    if let Ok(text) = fs::read_to_string(path) {
        return Key::from_text(text.trim())
            .ok_or_else(|| CallError::invalid("The key file for saved sign-ins is damaged."));
    }
    let key = Key::generate();
    write_private(path, key.to_text().as_bytes())?;
    Ok(key)
}

/// Writes a file that only its owner can read, all of it or nothing.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let partial = path.with_extension("partial");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_secrets_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        {
            let secrets = Secrets::open(dir.path(), None).unwrap();
            secrets.set("telegram:session", "SESSIONDATA").unwrap();
            secrets.set("mail:password", "x").unwrap();
            secrets.forget("mail").unwrap();
        }
        let sealed = fs::read(dir.path().join("secrets.bin")).unwrap();
        assert!(!sealed.windows(11).any(|w| w == b"SESSIONDATA"));
        let secrets = Secrets::open(dir.path(), None).unwrap();
        assert_eq!(secrets.get("telegram:session").as_deref(), Some("SESSIONDATA"));
        assert_eq!(secrets.get("mail:password"), None);
    }
}
