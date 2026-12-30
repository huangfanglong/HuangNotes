//! Everything the interface can ask for, whether it runs on the desktop or is
//! served by a HuangNotes server.

mod cloud;
mod commands;
mod error;
mod fetch;
mod fonts;
mod license;
pub mod media;
mod onedrive;
mod secrets;
mod syncing;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use huangnotes_core::{Changes, FileInfo, Library, Options, ProtectStatus, Upload};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;

pub use error::{CallError, Result};
pub use secrets::Secrets;
pub use syncing::{SyncManager, SyncStatus};

/// Where the app runs. A server is reached over the network, so it refuses
/// commands that name paths on its own disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Host {
    Desktop,
    Server,
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub library: Options,
    /// Holds sign-ins. Not part of the library, so copying the library doesn't
    /// copy them.
    pub secrets: PathBuf,
    pub host: Host,
    /// Where a server keeps what devices sync through it.
    pub hub: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Changes(Changes),
    Sync {
        remotes: Vec<SyncStatus>,
    },
    /// Two devices changed the same words, or a note lost its place, or one was
    /// deleted elsewhere that had been written in here.
    Merged {
        conflicts: Vec<String>,
        recovered: Vec<String>,
        rescued: Vec<String>,
    },
    Protection {
        status: ProtectStatus,
    },
    Import {
        notes: u32,
    },
}

pub struct App {
    pub lib: Library,
    pub sync: Arc<SyncManager>,
    pub secrets: Arc<Secrets>,
    pub host: Host,
    events: broadcast::Sender<Event>,
    uploads: Mutex<HashMap<u64, Upload>>,
    next_upload: AtomicU64,
    last_use: Mutex<Instant>,
}

impl App {
    /// Opens the library and starts syncing. Call it inside a Tokio runtime.
    pub fn open(setup: Setup) -> Result<Arc<Self>> {
        let lib = Library::open(&setup.library)?;
        let account = (setup.host == Host::Desktop).then_some("library keys");
        let secrets = Arc::new(Secrets::open(&setup.secrets, account)?);
        let (events, _) = broadcast::channel(256);
        let sync = SyncManager::start(lib.clone(), secrets.clone(), events.clone(), setup.hub.clone())?;
        let app = Arc::new(Self {
            lib,
            sync,
            secrets,
            host: setup.host,
            events,
            uploads: Mutex::default(),
            next_upload: AtomicU64::new(1),
            last_use: Mutex::new(Instant::now()),
        });
        app.forward_changes();
        app.keep_house();
        Ok(app)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    fn emit(&self, event: Event) {
        // Fails only when no window is open.
        let _ = self.events.send(event);
    }

    fn forward_changes(self: &Arc<Self>) {
        let mut changes = self.lib.subscribe();
        let events = self.events.clone();
        tokio::spawn(async move {
            loop {
                let change = match changes.recv().await {
                    Ok(change) => change,
                    // Too many to keep up with, so have everything read again.
                    Err(broadcast::error::RecvError::Lagged(_)) => Changes { everything: true, ..Changes::default() },
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                let _ = events.send(Event::Changes(change));
            }
        });
    }

    /// Daily backups, clearing the trash and files that nothing shows any more,
    /// and locking protected notes after a while without use.
    fn keep_house(self: &Arc<Self>) {
        let app = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut minutes = 0u64;
            // Not right after the start: whoever comes back after a while can still
            // take something out.
            let mut trash_in = 3 * 10;
            loop {
                tokio::time::sleep(Duration::from_secs(20)).await;
                let Some(app) = app.upgrade() else { return };
                let idle = app.last_use.lock().elapsed();
                let limit = app.lib.local("lockAfter").ok().flatten().and_then(|v| v.as_u64()).unwrap_or(10);
                if limit > 0
                    && idle > Duration::from_secs(limit * 60)
                    && matches!(app.lib.protection(), Ok(ProtectStatus::Unlocked))
                    && app.lib.lock().is_ok()
                {
                    app.emit(Event::Protection { status: ProtectStatus::Locked });
                }
                if minutes.is_multiple_of(3 * 60) {
                    let lib = app.lib.clone();
                    if let Ok(Err(e)) = tokio::task::spawn_blocking(move || lib.clear_unused_files()).await {
                        tracing::warn!("clearing unused files failed: {e}");
                    }
                    app.settle_files();
                    let keep = app.lib.local("backups").ok().flatten().and_then(|v| v.as_u64()).unwrap_or(7);
                    if keep > 0 {
                        let lib = app.lib.clone();
                        let done = tokio::task::spawn_blocking(move || lib.backup_if_due(keep as usize)).await;
                        if let Ok(Err(e)) = done {
                            tracing::warn!("the daily backup failed: {e}");
                        }
                    }
                }
                minutes += 1;
                trash_in -= 1;
                // It waits as long as another device may have taken something out
                // without this one knowing.
                if trash_in <= 0 && app.sync.is_steady() {
                    let lib = app.lib.clone();
                    match tokio::task::spawn_blocking(move || lib.clear_trash()).await {
                        Ok(Ok(gone)) if gone > 0 => tracing::info!("{gone} notes have left the trash"),
                        Ok(Err(e)) => tracing::warn!("clearing the trash failed: {e}"),
                        _ => {}
                    }
                    trash_in = 3 * 60;
                }
            }
        });
    }

    /// Encrypts and decrypts files that couldn't be when their notes asked for it. Large ones
    /// take a while, so nobody waits for that.
    pub(crate) fn settle_files(&self) {
        let lib = self.lib.clone();
        std::thread::spawn(move || {
            if let Err(e) = lib.settle_files() {
                tracing::warn!("a file of a protected note stays as it is for now: {e}");
            }
        });
    }

    /// Runs one command of the interface.
    pub async fn call(self: &Arc<Self>, command: &str, args: Value) -> Result<Value> {
        commands::call(self, command, args).await
    }

    pub fn begin_upload(&self, name: &str) -> Result<u64> {
        let id = self.next_upload.fetch_add(1, Ordering::Relaxed);
        self.uploads.lock().insert(id, self.lib.upload(name)?);
        Ok(id)
    }

    pub fn write_upload(&self, id: u64, bytes: &[u8]) -> Result<()> {
        let mut uploads = self.uploads.lock();
        let upload = uploads.get_mut(&id).ok_or_else(|| CallError::invalid("That upload has ended."))?;
        Ok(upload.write(bytes)?)
    }

    pub fn finish_upload(&self, id: u64) -> Result<FileInfo> {
        let upload = self.uploads.lock().remove(&id);
        Ok(upload.ok_or_else(|| CallError::invalid("That upload has ended."))?.finish()?)
    }

    pub fn cancel_upload(&self, id: u64) {
        self.uploads.lock().remove(&id);
    }

    /// Answers a request for a file, fetching it from a remote first if it
    /// hasn't arrived yet.
    pub async fn media(&self, hash: &str, width: Option<u32>, range: Option<&str>) -> http::Response<Vec<u8>> {
        if matches!(self.lib.file(hash), Ok(Some(file)) if !file.here) {
            self.sync.fetch(hash).await;
        }
        let (lib, hash, range) = (self.lib.clone(), hash.to_owned(), range.map(str::to_owned));
        tokio::task::spawn_blocking(move || media::respond(&lib, &hash, width, range.as_deref()))
            .await
            .unwrap_or_default()
    }

    /// Sends what still waits. Returns when done or after `limit`.
    pub async fn close(&self, limit: Duration) {
        self.sync.flush(limit).await;
    }
}
