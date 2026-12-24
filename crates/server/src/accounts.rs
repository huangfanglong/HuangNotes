//! One password for browsers, one token for each device. Only hashes and a
//! locked key are stored.
//!
//! The command line changes the same file while the server runs, so nothing here
//! relies on what was read earlier: a removed device is out at its next request.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use huangnotes_core::{Key, WrappedKey};
use parking_lot::{Mutex, MutexGuard};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    /// A random key locked with the password. Opening it proves the password.
    password: Option<WrappedKey>,
    /// Hash of each device's token and the name it was given.
    devices: HashMap<String, Device>,
    /// Hash of each browser session and when it ends, in unix seconds.
    sessions: HashMap<String, u64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub added: u64,
}

/// What the file held, and when it was written.
struct Known {
    stamp: Option<(SystemTime, u64)>,
    stored: Stored,
}

pub struct Accounts {
    path: PathBuf,
    known: Mutex<Known>,
    failures: Mutex<(u32, Option<Instant>)>,
    /// Checking a password takes 64 MB of memory, so one at a time.
    checking: tokio::sync::Mutex<()>,
}

pub const SESSION: Duration = Duration::from_secs(60 * 60 * 24 * 30);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn hash(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn read(path: &Path) -> anyhow::Result<Stored> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Stored::default()),
        Err(e) => Err(e).with_context(|| format!("{} can't be read", path.display())),
    }
}

fn token() -> String {
    // Base64 of 32 random bytes, in the alphabet that is safe everywhere.
    Key::generate().to_text().trim_end_matches('=').replace('+', "-").replace('/', "_")
}

impl Accounts {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join("server.json");
        Ok(Self {
            known: Mutex::new(Known { stamp: stamp(&path), stored: read(&path)? }),
            path,
            failures: Mutex::default(),
            checking: tokio::sync::Mutex::default(),
        })
    }

    fn current(&self) -> MutexGuard<'_, Known> {
        let mut known = self.known.lock();
        let stamp = stamp(&self.path);
        if stamp != known.stamp {
            match read(&self.path) {
                Ok(stored) => *known = Known { stamp, stored },
                Err(e) => tracing::warn!("{e:#}"),
            }
        }
        known
    }

    fn change<T>(&self, change: impl FnOnce(&mut Stored) -> anyhow::Result<T>) -> anyhow::Result<T> {
        // One writer at a time, so that neither overwrites what the other did.
        let turn = File::create(self.path.with_extension("lock"))?;
        turn.lock()?;
        let mut stored = read(&self.path)?;
        let result = change(&mut stored)?;
        self.save(&stored)?;
        *self.known.lock() = Known { stamp: stamp(&self.path), stored };
        Ok(result)
    }

    fn save(&self, stored: &Stored) -> anyhow::Result<()> {
        let partial = self.path.with_extension("partial");
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        serde_json::to_writer_pretty(options.open(&partial)?, stored)?;
        fs::rename(partial, &self.path)?;
        Ok(())
    }

    pub fn has_password(&self) -> bool {
        self.current().stored.password.is_some()
    }

    /// Sets the password and signs every browser out.
    pub fn set_password(&self, password: &str) -> anyhow::Result<()> {
        if password.chars().count() < 10 {
            bail!("Use at least 10 characters.");
        }
        let password = WrappedKey::wrap(&Key::generate(), password)?;
        self.change(|stored| {
            stored.password = Some(password);
            stored.sessions.clear();
            Ok(())
        })
    }

    /// Returns a session token, or how many seconds to wait, or `None` for a
    /// wrong password.
    pub async fn sign_in(&self, password: String) -> Result<Option<String>, u64> {
        let _turn = self.checking.lock().await;
        if let (count, Some(last)) = *self.failures.lock()
            && count >= 5
        {
            // 2, 4, 8 ... seconds, at most ten minutes.
            let pause = Duration::from_secs(1 << (count - 4).min(9)).min(Duration::from_secs(600));
            if let Some(left) = pause.checked_sub(last.elapsed()) {
                return Err(left.as_secs() + 1);
            }
        }
        let Some(lock) = self.current().stored.password.clone() else { return Ok(None) };
        let right = tokio::task::spawn_blocking(move || lock.unwrap(&password).is_ok()).await.unwrap_or(false);
        if !right {
            let mut failures = self.failures.lock();
            *failures = (failures.0 + 1, Some(Instant::now()));
            return Ok(None);
        }
        *self.failures.lock() = (0, None);
        let token = token();
        let saved = self.change(|stored| {
            stored.sessions.retain(|_, ends| *ends > now());
            stored.sessions.insert(hash(&token), now() + SESSION.as_secs());
            Ok(())
        });
        if let Err(e) = saved {
            tracing::warn!("saving a session: {e}");
        }
        Ok(Some(token))
    }

    pub fn is_session(&self, token: &str) -> bool {
        self.current().stored.sessions.get(&hash(token)).is_some_and(|ends| *ends > now())
    }

    pub fn sign_out(&self, token: &str) {
        let saved = self.change(|stored| {
            stored.sessions.remove(&hash(token));
            Ok(())
        });
        if let Err(e) = saved {
            tracing::warn!("ending a session: {e}");
        }
    }

    /// Creates a token for a desktop app or a web clipper. It is shown once.
    pub fn add_device(&self, name: &str) -> anyhow::Result<String> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Give the device a name.");
        }
        let token = token();
        self.change(|stored| {
            if stored.devices.values().any(|d| d.name == name) {
                bail!("There is a device called {name} already.");
            }
            stored.devices.insert(hash(&token), Device { name: name.into(), added: now() });
            Ok(())
        })?;
        Ok(token)
    }

    pub fn remove_device(&self, name: &str) -> anyhow::Result<bool> {
        self.change(|stored| {
            let before = stored.devices.len();
            stored.devices.retain(|_, d| d.name != name);
            Ok(stored.devices.len() < before)
        })
    }

    pub fn devices(&self) -> Vec<Device> {
        let mut devices: Vec<Device> = self.current().stored.devices.values().cloned().collect();
        devices.sort_by(|a, b| a.name.cmp(&b.name));
        devices
    }

    pub fn is_device(&self, token: &str) -> bool {
        self.current().stored.devices.contains_key(&hash(token))
    }
}
