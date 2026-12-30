//! Keeps the library in sync in the background: one worker for each remote.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use huangnotes_bridges::{HttpRemote, MailConfig, MailRemote, SignIn, TelegramClient, TelegramConfig};
use huangnotes_core::Library;
use huangnotes_core::sync::{self, Other, Outcome, Progress, RemoteInfo, SyncOptions, Underway, Vault};
use huangnotes_remote::{Carrier, FolderRemote, Limits, Remote};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex as AsyncMutex, Notify, broadcast};
use tokio::time::{Instant, sleep_until, timeout};

use crate::Event;
use crate::error::{CallError, Result};
use crate::secrets::Secrets;
use crate::{cloud, onedrive};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Idle,
    Syncing,
    Offline,
    /// Something only the user can put right.
    Attention,
    Paused,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub id: i64,
    pub kind: String,
    /// The account, address or folder.
    pub name: String,
    pub state: State,
    pub message: Option<String>,
    pub progress: Option<Progress>,
    pub synced_at: Option<i64>,
    pub waiting: u32,
    /// Bytes that the library takes up there.
    pub stored: u64,
    /// What a program such as OneDrive hasn't uploaded yet. `None` where nobody
    /// does that, or it can't be told.
    pub uploading: Option<Underway>,
    /// Another device stores a library of its own there.
    pub other: Option<Beside>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Beside {
    #[serde(flatten)]
    library: Other,
    /// Someone has said that it should stay that way.
    apart: bool,
}

struct Worker {
    id: i64,
    kind: String,
    config: Mutex<Value>,
    /// What it does now, or why it can't. Whether the user wants it to rest is another matter.
    state: Mutex<(State, Option<String>, Option<Progress>)>,
    paused: AtomicBool,
    remote: AsyncMutex<Option<Arc<dyn Remote>>>,
    telegram: Mutex<Option<TelegramClient>>,
    limits: Mutex<Option<Limits>>,
    underway: Mutex<Option<Underway>>,
    reach: Mutex<Reach>,
    /// Held while it syncs.
    turn: AsyncMutex<()>,
    /// First and latest local change that hasn't been sent.
    changed: Mutex<Option<(Instant, Instant)>>,
    nudge: Notify,
    /// Skip the remaining pause.
    now: AtomicBool,
    stopped: AtomicBool,
    finished: Notify,
}

/// A place that was reached and checked but isn't connected yet.
struct Draft {
    kind: String,
    config: Value,
    /// A folder to make when it is connected.
    make: Option<PathBuf>,
    secrets: Vec<(&'static str, String)>,
    remote: Arc<dyn Remote>,
    telegram: Option<TelegramClient>,
}

pub struct SyncManager {
    lib: Library,
    secrets: Arc<Secrets>,
    events: broadcast::Sender<Event>,
    workers: Mutex<BTreeMap<i64, Arc<Worker>>>,
    draft: AsyncMutex<Option<Draft>>,
    telegram: AsyncMutex<Option<(TelegramClient, i32, String)>>,
    /// The window is in use. Without anyone looking, checks are rarer.
    active: AtomicBool,
    hub: Option<PathBuf>,
}

/// How often to look whether a program such as OneDrive has uploaded everything,
/// as long as it hasn't, and while nobody uses the window.
const LOOK: Duration = Duration::from_secs(3);
const LOOK_RARELY: Duration = Duration::from_secs(30);

/// A folder that the user chose. Whatever brings files there has no name here.
fn some_folder(path: impl Into<PathBuf>) -> FolderRemote {
    let name = "the program that keeps this folder in sync".into();
    FolderRemote::carried(path, Carrier { name, uploaded: cloud::uploaded })
}

fn in_onedrive(path: impl Into<PathBuf>) -> FolderRemote {
    FolderRemote::carried(path, Carrier { name: "OneDrive".into(), uploaded: cloud::uploaded })
}

/// How long a place has been in reach, by the clock of the computer. That one also
/// counts while it sleeps.
#[derive(Clone, Copy, Default)]
struct Reach {
    since: i64,
    /// The last time everything there was read. 0 while it is out of reach.
    synced: i64,
}

impl Reach {
    const MINUTE: i64 = 60_000;

    fn synced(&mut self, now: i64) {
        // What happened during a longer break may still be on its way here.
        if self.synced == 0 || now < self.since || now - self.synced > 30 * Self::MINUTE {
            self.since = now;
        }
        self.synced = now;
    }

    /// OneDrive and its like need a few minutes to bring what is new.
    fn is_steady(&self, now: i64) -> bool {
        self.synced - self.since >= 10 * Self::MINUTE && now - self.synced <= 30 * Self::MINUTE
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Writing pauses this long before changes go out, so that a paragraph travels
/// once and not word by word.
const QUIET: Duration = Duration::from_secs(8);
/// Changes never wait longer than this, however busy the writing.
const LONGEST: Duration = Duration::from_secs(120);

impl SyncManager {
    pub(crate) fn start(
        lib: Library,
        secrets: Arc<Secrets>,
        events: broadcast::Sender<Event>,
        hub: Option<PathBuf>,
    ) -> Result<Arc<Self>> {
        let manager = Arc::new(Self {
            lib,
            secrets,
            events,
            workers: Mutex::default(),
            draft: AsyncMutex::default(),
            telegram: AsyncMutex::default(),
            active: AtomicBool::new(true),
            hub,
        });
        for remote in manager.lib.remotes()? {
            manager.spawn(remote, None, None);
        }
        manager.watch_changes();
        Ok(manager)
    }

    fn spawn(self: &Arc<Self>, info: RemoteInfo, remote: Option<Arc<dyn Remote>>, telegram: Option<TelegramClient>) {
        let worker = Arc::new(Worker {
            id: info.id,
            kind: info.kind,
            config: Mutex::new(info.config),
            state: Mutex::new((State::Idle, None, None)),
            paused: AtomicBool::new(info.paused),
            remote: AsyncMutex::new(remote),
            telegram: Mutex::new(telegram),
            limits: Mutex::new(None),
            underway: Mutex::new(None),
            reach: Mutex::default(),
            turn: AsyncMutex::default(),
            changed: Mutex::new(None),
            nudge: Notify::new(),
            now: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            finished: Notify::new(),
        });
        self.workers.lock().insert(info.id, worker.clone());
        tokio::spawn(self.clone().run(worker));
    }

    fn watch_changes(self: &Arc<Self>) {
        let mut changes = self.lib.subscribe();
        let manager = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                match changes.recv().await {
                    Ok(change) if change.synced => continue,
                    Err(broadcast::error::RecvError::Closed) => return,
                    _ => {}
                }
                let Some(manager) = manager.upgrade() else { return };
                let now = Instant::now();
                for worker in manager.workers.lock().values() {
                    let mut changed = worker.changed.lock();
                    let first = changed.map_or(now, |(first, _)| first);
                    // Only the first change has to wake the worker; later ones
                    // are read when the pause runs out.
                    if changed.replace((first, now)).is_none() {
                        worker.nudge.notify_one();
                    }
                }
            }
        });
    }

    async fn run(self: Arc<Self>, worker: Arc<Worker>) {
        let mut failures = 0u32;
        while !worker.stopped.load(Ordering::Relaxed) {
            if worker.paused.load(Ordering::Relaxed) {
                *worker.reach.lock() = Reach::default();
                worker.finished.notify_waiters();
                worker.nudge.notified().await;
                continue;
            }
            worker.now.store(false, Ordering::Relaxed);
            *worker.changed.lock() = None;
            self.set_state(&worker, State::Syncing, None);
            let result = self.sync_once(&worker).await;
            if worker.stopped.load(Ordering::Relaxed) {
                return;
            }
            let pause = match result {
                Ok(outcome) => {
                    failures = 0;
                    self.look(&worker).await;
                    if worker.kind == "onedrive" && !onedrive::is_running() {
                        // Everything is in its folder, but it goes no further.
                        *worker.reach.lock() = Reach::default();
                        self.set_state(&worker, State::Offline, Some(onedrive::NOT_RUNNING.into()));
                    } else {
                        worker.reach.lock().synced(now_ms());
                        self.set_state(&worker, State::Idle, None);
                    }
                    let Outcome { conflicts, recovered, rescued, .. } = outcome;
                    if !conflicts.is_empty() || !recovered.is_empty() || !rescued.is_empty() {
                        let _ = self.events.send(Event::Merged { conflicts, recovered, rescued });
                    }
                    None
                }
                // It was to rest, perhaps only for a moment. It goes on where it was.
                Err(e) if e.code == "stopped" => {
                    self.set_state(&worker, State::Idle, None);
                    continue;
                }
                Err(e) => {
                    failures += 1;
                    *worker.reach.lock() = Reach::default();
                    // Whatever broke, start from a fresh connection.
                    *worker.remote.lock().await = None;
                    let calm = matches!(e.code, "offline" | "wait");
                    let state = if calm { State::Offline } else { State::Attention };
                    tracing::info!("sync with {} stopped: {}", worker.kind, e.message);
                    self.set_state(&worker, state, Some(e.message));
                    Some(Duration::from_secs(if calm { 15 << failures.min(5) } else { 600 }))
                }
            };
            worker.finished.notify_waiters();
            self.wait(&worker, pause).await;
        }
    }

    /// Waits until the next sync is due. After a failure changes don't shorten
    /// the pause.
    async fn wait(&self, worker: &Worker, pause: Option<Duration>) {
        let start = Instant::now();
        let limits =
            worker.limits.lock().unwrap_or(Limits { max_object: 0, push_interval: 30, poll_interval: 60, settle: 0 });
        loop {
            let flags = [&worker.now, &worker.stopped, &worker.paused];
            if flags.iter().any(|flag| flag.load(Ordering::Relaxed)) {
                return;
            }
            let due = match pause {
                Some(pause) => start + pause,
                None => {
                    let factor = if self.active.load(Ordering::Relaxed) { 1 } else { 5 };
                    let poll = start + Duration::from_secs(limits.poll_interval * factor);
                    match *worker.changed.lock() {
                        Some((first, last)) => {
                            let settled = (last + QUIET).min(first + LONGEST);
                            poll.min(settled.max(start + Duration::from_secs(limits.push_interval)))
                        }
                        None => poll,
                    }
                }
            };
            if due <= Instant::now() {
                return;
            }
            let underway = worker.underway.lock().is_some_and(|u| u.files > 0);
            let gap = if self.active.load(Ordering::Relaxed) { LOOK } else { LOOK_RARELY };
            tokio::select! {
                _ = sleep_until(due) => {}
                _ = tokio::time::sleep(gap), if underway => self.look(worker).await,
                _ = worker.nudge.notified() => {}
            }
        }
    }

    /// Looks how far a program such as OneDrive has come with what was put into
    /// its folder.
    async fn look(&self, worker: &Worker) {
        let Ok(remote) = self.remote(worker).await else { return };
        match sync::underway(&self.lib, worker.id, &*remote).await {
            Ok(now) => {
                let before = std::mem::replace(&mut *worker.underway.lock(), now);
                if before != now {
                    self.announce();
                }
            }
            Err(e) => tracing::warn!("looking after the files of {}: {e}", worker.kind),
        }
    }

    async fn sync_once(self: &Arc<Self>, worker: &Arc<Worker>) -> Result<Outcome> {
        let _turn = worker.turn.lock().await;
        let vault = self.vault()?;
        let remote = self.remote(worker).await?;
        let fetch_up_to = match self.lib.local("fetchFiles")?.as_ref().and_then(Value::as_str) {
            Some("opened") => 0,
            Some("all") => u64::MAX,
            _ => 64 << 20,
        };
        let report = |progress: Progress| {
            worker.state.lock().2 = Some(progress);
            self.announce();
            !worker.paused.load(Ordering::Relaxed) && !worker.stopped.load(Ordering::Relaxed)
        };
        let outcome = sync::sync(&self.lib, worker.id, &*remote, &vault, SyncOptions { fetch_up_to }, &report).await;
        self.keep_session(worker)?;
        Ok(outcome?)
    }

    /// Telegram hands out further keys as data centres are contacted.
    fn keep_session(&self, worker: &Worker) -> Result<()> {
        let session = worker.telegram.lock().as_ref().map(|client| BASE64.encode(client.session()));
        match session {
            Some(session) => self.secrets.set(&secret(worker.id, "session"), &session),
            None => Ok(()),
        }
    }

    fn vault(&self) -> Result<Vault> {
        let id = self.lib.vault_id()?.ok_or_else(|| CallError::invalid("Sync isn't set up yet."))?;
        self.secrets.get(&format!("vault:{id}")).and_then(|key| Vault::from_key_text(&id, &key)).ok_or_else(|| {
            CallError {
                code: "signed-out",
                message: "The sync key is no longer on this device. Disconnect this place and connect it again.".into(),
            }
        })
    }

    async fn remote(&self, worker: &Worker) -> Result<Arc<dyn Remote>> {
        let mut slot = worker.remote.lock().await;
        if let Some(remote) = &*slot {
            *worker.limits.lock() = Some(remote.limits());
            return Ok(remote.clone());
        }
        let config = worker.config.lock().clone();
        let text = |name: &str| config.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let saved = |name: &str| self.secrets.get(&secret(worker.id, name)).unwrap_or_default();
        let remote: Arc<dyn Remote> = match worker.kind.as_str() {
            "folder" => Arc::new(some_folder(text("path"))),
            "onedrive" => {
                let mut path = PathBuf::from(text("path"));
                if !path.is_dir() {
                    // Perhaps the user moved OneDrive to another folder or drive.
                    let moved = onedrive::find().into_iter().find(|one| one.name == text("name"));
                    if let Some(moved) = moved.map(|one| one.path.join(onedrive::FOLDER)).filter(|path| path.is_dir()) {
                        path = moved;
                        self.save_config(worker, json!({ "path": path, "name": text("name") }))?;
                    }
                }
                Arc::new(in_onedrive(path))
            }
            "hub" => Arc::new(FolderRemote::new(self.hub.clone().unwrap_or_default())),
            "server" => Arc::new(HttpRemote::new(&text("url"), &saved("token"))?),
            "mail" => {
                let mut mail: MailConfig = serde_json::from_value(config.clone())?;
                mail.password = saved("password");
                let (remote, mail) = MailRemote::connect(mail).await?;
                let mut config = serde_json::to_value(&mail)?;
                config["name"] = mail.user.clone().into();
                self.save_config(worker, config)?;
                Arc::new(remote)
            }
            "telegram" => {
                let api_id = config.get("apiId").and_then(Value::as_i64).unwrap_or_default() as i32;
                let session = BASE64.decode(saved("session")).unwrap_or_default();
                let config = TelegramConfig { api_id, api_hash: saved("hash") };
                let client = TelegramClient::connect(config, Some(&session)).await?;
                if client.account().await?.is_none() {
                    return Err(CallError {
                        code: "signed-out",
                        message: "Telegram signed this device out. Disconnect Telegram and connect it again.".into(),
                    });
                }
                let remote = client.remote().await?;
                *worker.telegram.lock() = Some(client);
                Arc::new(remote)
            }
            other => return Err(CallError::invalid(format!("This version can't sync with {other}."))),
        };
        *worker.limits.lock() = Some(remote.limits());
        *slot = Some(remote.clone());
        Ok(remote)
    }

    fn save_config(&self, worker: &Worker, config: Value) -> Result<()> {
        if *worker.config.lock() != config {
            self.lib.update_remote(worker.id, &config)?;
            *worker.config.lock() = config;
        }
        Ok(())
    }

    /// Whether nothing that other devices did should be unknown here, because all
    /// places have been in reach for a while.
    pub fn is_steady(&self) -> bool {
        let now = now_ms();
        self.workers.lock().values().all(|worker| worker.reach.lock().is_steady(now))
    }

    fn set_state(&self, worker: &Worker, state: State, message: Option<String>) {
        *worker.state.lock() = (state, message, None);
        self.announce();
    }

    fn announce(&self) {
        if let Ok(remotes) = self.status() {
            let _ = self.events.send(Event::Sync { remotes });
        }
    }

    pub fn status(&self) -> Result<Vec<SyncStatus>> {
        let workers = self.workers.lock();
        let apart = self.apart()?;
        let mut out = Vec::new();
        for info in self.lib.remotes()? {
            let worker = workers.get(&info.id);
            let state = worker.filter(|w| !w.paused.load(Ordering::Relaxed)).map(|w| w.state.lock().clone());
            let uploading = worker.and_then(|w| *w.underway.lock());
            let (state, message, progress) = state.unwrap_or((State::Paused, None, None));
            let name = info.config.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            out.push(SyncStatus {
                id: info.id,
                kind: info.kind,
                name,
                state,
                message,
                progress,
                synced_at: info.synced_at,
                waiting: info.waiting,
                stored: info.stored,
                uploading,
                other: info.other.map(|library| Beside { apart: apart.contains(&library.id), library }),
            });
        }
        Ok(out)
    }

    pub fn set_active(&self, active: bool) {
        let before = self.active.swap(active, Ordering::Relaxed);
        if active && !before {
            // Someone came back, perhaps from another device.
            self.sync_now();
        }
    }

    pub fn sync_now(&self) {
        for worker in self.workers.lock().values() {
            worker.now.store(true, Ordering::Relaxed);
            worker.nudge.notify_one();
        }
    }

    pub fn pause(&self, id: i64, paused: bool) -> Result<()> {
        self.lib.pause_remote(id, paused)?;
        if let Some(worker) = self.workers.lock().get(&id) {
            worker.paused.store(paused, Ordering::Relaxed);
            worker.nudge.notify_one();
        }
        self.announce();
        Ok(())
    }

    fn worker(&self, id: i64) -> Result<Arc<Worker>> {
        self.workers.lock().get(&id).cloned().ok_or_else(|| CallError::invalid("This isn't connected."))
    }

    /// Brings this library together with the other one that lies in the same place.
    /// Everything here is added to it, and its passphrase is the one that counts.
    pub async fn join(&self, id: i64, passphrase: &str) -> Result<()> {
        let remote = self.remote(&*self.worker(id)?).await?;
        let (header, vault) = sync::open_other(&self.lib, &*remote, passphrase).await?;
        let workers: Vec<Arc<Worker>> = self.workers.lock().values().cloned().collect();
        // No sync may be under way meanwhile.
        let mut turns = Vec::new();
        for worker in &workers {
            turns.push(worker.turn.lock().await);
        }
        let left = self.lib.vault_id()?;
        self.secrets.set(&format!("vault:{}", vault.id()), &vault.key_text())?;
        self.lib.move_to(&header)?;
        if let Some(left) = left {
            self.secrets.forget(&format!("vault:{left}"))?;
        }
        drop(turns);
        self.announce();
        self.sync_now();
        Ok(())
    }

    /// Libraries that were stored apart from this one on purpose.
    fn apart(&self) -> Result<Vec<String>> {
        Ok(self.lib.local("apart")?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
    }

    fn leave_apart(&self, libraries: impl IntoIterator<Item = String>) -> Result<()> {
        let mut all = self.apart()?;
        all.extend(libraries);
        all.sort();
        all.dedup();
        Ok(self.lib.set_local("apart", &json!(all))?)
    }

    /// The other library in this place is to stay apart.
    pub fn keep_apart(&self, id: i64) -> Result<()> {
        let other = self.lib.remotes()?.into_iter().find(|r| r.id == id).and_then(|r| r.other);
        self.leave_apart(other.map(|other| other.id))?;
        self.announce();
        Ok(())
    }

    /// Accepts whatever certificate the mail server shows next, after the user
    /// was told that it changed.
    pub async fn trust(&self, id: i64) -> Result<()> {
        let worker = self.worker(id)?;
        let mut config = worker.config.lock().clone();
        config["certificate"] = Value::Null;
        self.lib.update_remote(id, &config)?;
        *worker.config.lock() = config;
        *worker.remote.lock().await = None;
        self.sync_now();
        Ok(())
    }

    /// Disconnects. What is stored there stays, and so does the library here.
    pub async fn remove(&self, id: i64) -> Result<()> {
        let worker = self.workers.lock().remove(&id);
        if let Some(worker) = worker {
            worker.stopped.store(true, Ordering::Relaxed);
            worker.nudge.notify_one();
            let client = worker.telegram.lock().take();
            if let Some(client) = client {
                // Best effort: without a connection the user can still end the
                // session in Telegram's own settings.
                let _ = timeout(Duration::from_secs(10), client.sign_out()).await;
            }
        }
        self.lib.forget_remote(id)?;
        self.secrets.forget(&secret(id, ""))?;
        self.announce();
        Ok(())
    }

    /// Reaches a place and looks what is there, before anything is stored.
    pub async fn prepare(&self, kind: &str, fields: &Value) -> Result<Value> {
        let text = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        if self.lib.remotes()?.iter().any(|r| r.kind == kind && matches!(kind, "telegram" | "hub" | "onedrive")) {
            return Err(CallError::invalid("This is connected already."));
        }
        let draft = match kind {
            "folder" => {
                let path = PathBuf::from(text("path"));
                if !path.is_dir() {
                    return Err(CallError::invalid("That folder doesn't exist."));
                }
                Draft {
                    kind: kind.into(),
                    config: json!({ "path": path, "name": path }),
                    make: None,
                    secrets: Vec::new(),
                    remote: Arc::new(some_folder(path)),
                    telegram: None,
                }
            }
            "onedrive" => {
                let accounts = onedrive::find();
                let chosen = accounts.iter().find(|one| accounts.len() == 1 || one.path == Path::new(&text("path")));
                let Some(one) = chosen else {
                    if accounts.is_empty() {
                        return Err(CallError::invalid(
                            "OneDrive isn't set up on this computer. Open the OneDrive app and sign in, then choose it here again.",
                        ));
                    }
                    return Ok(json!({ "accounts": accounts }));
                };
                let path = one.path.join(onedrive::FOLDER);
                Draft {
                    kind: kind.into(),
                    config: json!({ "path": path, "name": one.name }),
                    make: Some(path.clone()),
                    secrets: Vec::new(),
                    remote: Arc::new(in_onedrive(path)),
                    telegram: None,
                }
            }
            "hub" => {
                let path = self.hub.clone().ok_or_else(|| CallError::invalid("This isn't a server."))?;
                std::fs::create_dir_all(&path)?;
                Draft {
                    kind: kind.into(),
                    config: json!({ "name": "This server" }),
                    make: None,
                    secrets: Vec::new(),
                    remote: Arc::new(FolderRemote::new(path)),
                    telegram: None,
                }
            }
            "server" => {
                let (url, token) = (text("url"), text("token"));
                Draft {
                    kind: kind.into(),
                    config: json!({ "url": url, "name": url }),
                    make: None,
                    remote: Arc::new(HttpRemote::new(&url, &token)?),
                    secrets: vec![("token", token)],
                    telegram: None,
                }
            }
            "mail" => {
                let password = text("password");
                let mut config: MailConfig = serde_json::from_value(fields.clone())?;
                config.password = password.clone();
                let (remote, config) = MailRemote::connect(config).await?;
                let mut saved = serde_json::to_value(&config)?;
                saved["name"] = config.user.clone().into();
                Draft {
                    kind: kind.into(),
                    config: saved,
                    make: None,
                    secrets: vec![("password", password)],
                    remote: Arc::new(remote),
                    telegram: None,
                }
            }
            "telegram" => {
                let signing_in = self.telegram.lock().await;
                let (client, api_id, hash) =
                    signing_in.as_ref().ok_or_else(|| CallError::invalid("Sign in to Telegram first."))?;
                let name = client.account().await?.ok_or_else(|| CallError::invalid("Sign in to Telegram first."))?;
                let remote = Arc::new(client.remote().await?);
                Draft {
                    kind: kind.into(),
                    config: json!({ "apiId": api_id, "name": name }),
                    make: None,
                    // Taken after the channel was found, which it then remembers.
                    secrets: vec![("hash", hash.clone()), ("session", BASE64.encode(client.session()))],
                    remote,
                    telegram: Some(client.clone()),
                }
            }
            _ => return Err(CallError::invalid("This version can't sync with that.")),
        };
        let there = match &draft.make {
            Some(folder) if !folder.is_dir() => Vec::new(),
            _ => sync::libraries(&*draft.remote).await?,
        };
        let (folder, name) = (draft.make.clone(), draft.config.get("name").cloned());
        *self.draft.lock().await = Some(draft);
        Ok(json!({
            // The account, address or folder.
            "name": name,
            // Where the files will be, if the user didn't choose the place.
            "folder": folder,
            "waits": (kind == "onedrive" && !onedrive::is_running()).then_some(onedrive::NOT_RUNNING),
            // When a library was first stored there, oldest first.
            "libraries": there.iter().map(|l| l.created_at).collect::<Vec<_>>(),
            // This library already has a passphrase from another place.
            "known": self.lib.vault_id()?.is_some(),
        }))
    }

    /// Connects the prepared place.
    pub async fn connect(self: &Arc<Self>, passphrase: &str, new: bool) -> Result<()> {
        let mut slot = self.draft.lock().await;
        let draft = slot.as_ref().ok_or_else(|| CallError::invalid("Choose a place to sync with first."))?;
        if let Some(folder) = &draft.make {
            std::fs::create_dir_all(folder)?;
        }
        if new && self.lib.vault_id()?.is_none() {
            let there = sync::libraries(&*draft.remote).await?;
            self.leave_apart(there.iter().map(|library| library.id().to_owned()))?;
        }
        let (id, vault) = sync::attach(&self.lib, &*draft.remote, &draft.kind, &draft.config, passphrase, new).await?;
        self.secrets.set(&format!("vault:{}", vault.id()), &vault.key_text())?;
        for (name, value) in &draft.secrets {
            self.secrets.set(&secret(id, name), value)?;
        }
        let info = self.lib.remotes()?.into_iter().find(|r| r.id == id);
        if let (Some(info), Some(draft)) = (info, slot.take()) {
            self.spawn(info, Some(draft.remote), draft.telegram);
        }
        *self.telegram.lock().await = None;
        self.announce();
        Ok(())
    }

    pub async fn change_passphrase(&self, old: &str, new: &str) -> Result<()> {
        let workers: Vec<Arc<Worker>> = self.workers.lock().values().cloned().collect();
        let mut remotes = Vec::new();
        for worker in &workers {
            remotes.push(self.remote(worker).await?);
        }
        let remotes: Vec<&dyn Remote> = remotes.iter().map(|r| &**r).collect();
        Ok(sync::change_passphrase(&self.lib, &remotes, old, new).await?)
    }

    /// Fetches a file that a note is about to show.
    pub async fn fetch(&self, hash: &str) {
        let workers: Vec<Arc<Worker>> = self.workers.lock().values().cloned().collect();
        for worker in workers {
            let (Ok(vault), Ok(remote)) = (self.vault(), self.remote(&worker).await) else { continue };
            match sync::fetch_file(&self.lib, worker.id, &*remote, &vault, hash).await {
                Ok(true) => return,
                Ok(false) => {}
                Err(e) => tracing::info!("fetching a file from {}: {e}", worker.kind),
            }
        }
    }

    pub async fn flush(&self, limit: Duration) {
        let workers: Vec<Arc<Worker>> = self.workers.lock().values().cloned().collect();
        let waiting =
            |id: i64| self.lib.remotes().is_ok_and(|all| all.iter().any(|r| r.id == id && r.waiting > 0 && !r.paused));
        let deadline = Instant::now() + limit;
        for worker in workers {
            // A sync that is under way may have started before the last words
            // were written, so one that ends is not always enough.
            while waiting(worker.id) && worker.state.lock().0 != State::Attention {
                let finished = worker.finished.notified();
                worker.now.store(true, Ordering::Relaxed);
                worker.nudge.notify_one();
                let ended = tokio::time::timeout_at(deadline, finished).await.is_ok();
                if !ended || worker.state.lock().0 == State::Offline {
                    break;
                }
            }
        }
    }

    // Signing in to Telegram, step by step. The interface asks for each piece
    // when it is needed; nothing typed here is kept except the session.

    pub async fn telegram_start(&self, api_id: i32, api_hash: &str) -> Result<()> {
        let hash = api_hash.trim().to_owned();
        let config = TelegramConfig { api_id, api_hash: hash.clone() };
        let client = TelegramClient::connect(config, None).await?;
        *self.telegram.lock().await = Some((client, api_id, hash));
        Ok(())
    }

    async fn signing_in(&self) -> Result<TelegramClient> {
        let slot = self.telegram.lock().await;
        slot.as_ref().map(|(client, _, _)| client.clone()).ok_or_else(|| CallError::invalid("Start signing in again."))
    }

    pub async fn telegram_phone(&self, phone: &str) -> Result<()> {
        Ok(self.signing_in().await?.request_code(phone.trim()).await?)
    }

    pub async fn telegram_code(&self, code: &str) -> Result<Value> {
        Ok(signed(self.signing_in().await?.submit_code(code.trim()).await?))
    }

    pub async fn telegram_password(&self, password: &str) -> Result<Value> {
        Ok(signed(self.signing_in().await?.submit_password(password).await?))
    }

    pub async fn telegram_qr(&self) -> Result<Value> {
        let (url, expires) = self.signing_in().await?.qr_url().await?;
        Ok(json!({ "url": url, "expires": expires }))
    }

    pub async fn telegram_qr_poll(&self) -> Result<Value> {
        Ok(self.signing_in().await?.qr_poll().await?.map_or(Value::Null, signed))
    }
}

fn signed(result: SignIn) -> Value {
    match result {
        SignIn::Done { name } => json!({ "name": name }),
        SignIn::Password { hint } => json!({ "password": true, "hint": hint }),
    }
}

fn secret(id: i64, name: &str) -> String {
    format!("remote:{id}:{name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, Host, Setup};
    use huangnotes_core::{NewNote, Options, ROOT};

    /// A computer with one note, whose library is new to the folder.
    async fn computer(dir: &Path, name: &str, shared: &Path, passphrase: &str) -> Arc<App> {
        let own = dir.join(name);
        // Not a desktop, for that keeps its key in the store of the system.
        let setup = Setup {
            library: Options { dir: own.join("library"), device_file: own.join("device.json") },
            secrets: own.join("secrets"),
            host: Host::Server,
            hub: None,
        };
        let app = App::open(setup).unwrap();
        app.lib.create(NewNote { parent: ROOT.into(), title: name.into(), ..NewNote::default() }).unwrap();
        app.sync.prepare("folder", &json!({ "path": shared })).await.unwrap();
        app.sync.connect(passphrase, true).await.unwrap();
        app
    }

    async fn until(app: &App, what: &str, done: impl Fn(&App, &SyncStatus) -> bool) {
        for _ in 0..200 {
            let status = app.sync.status().unwrap().remove(0);
            if status.state == State::Idle && status.synced_at.is_some() && done(app, &status) {
                return;
            }
            app.sync.sync_now();
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}: {:?}", app.sync.status());
    }

    /// Two computers were set up before the files of the first had reached the second.
    #[tokio::test]
    async fn libraries_made_apart_come_together() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|name| dir.path().join(name));
        for folder in [&first, &second] {
            std::fs::create_dir(folder).unwrap();
        }
        let laptop = computer(dir.path(), "laptop", &first, "a passphrase of the laptop").await;
        until(&laptop, "stored", |_, s| s.other.is_none() && s.waiting == 0).await;
        let desktop = computer(dir.path(), "desktop", &second, "another on the desktop").await;
        until(&desktop, "stored", |_, s| s.other.is_none() && s.waiting == 0).await;
        // Then the files arrive.
        copy_all(&first, &second);
        until(&desktop, "notices the other", |_, s| s.other.as_ref().is_some_and(|o| o.library.older && !o.apart))
            .await;

        let id = desktop.sync.status().unwrap()[0].id;
        assert!(desktop.sync.join(id, "another on the desktop").await.is_err());
        desktop.sync.join(id, "a passphrase of the laptop").await.unwrap();
        until(&desktop, "has both", |app, s| s.other.is_none() && app.lib.children(ROOT).unwrap().len() == 2).await;
        copy_all(&second, &first);
        until(&laptop, "has both", |app, _| app.lib.children(ROOT).unwrap().len() == 2).await;

        // Whoever wants it that way isn't asked again.
        let third = computer(dir.path(), "third", &second, "a passphrase of its own").await;
        until(&third, "chose to stay apart", |_, s| s.other.as_ref().is_some_and(|o| o.library.older && o.apart)).await;
        until(&laptop, "stays as it is", |app, _| app.lib.children(ROOT).unwrap().len() == 2).await;
    }

    /// A place in which nothing is stored before somebody allows it.
    struct Slow {
        inner: huangnotes_remote::MemoryRemote,
        allowed: tokio::sync::Semaphore,
        asked: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl Remote for Slow {
        fn limits(&self) -> Limits {
            self.inner.limits()
        }
        async fn list(&self, cursor: Option<&str>) -> huangnotes_remote::Result<huangnotes_remote::Listing> {
            self.inner.list(cursor).await
        }
        async fn put(&self, name: &str, body: Vec<u8>) -> huangnotes_remote::Result<huangnotes_remote::RemoteObject> {
            if name.contains("-b-") {
                self.asked.fetch_add(1, Ordering::SeqCst);
                self.allowed.acquire().await.unwrap().forget();
            }
            self.inner.put(name, body).await
        }
        async fn get(&self, object: &huangnotes_remote::RemoteObject) -> huangnotes_remote::Result<Vec<u8>> {
            self.inner.get(object).await
        }
        async fn delete(&self, objects: &[huangnotes_remote::RemoteObject]) -> huangnotes_remote::Result<()> {
            self.inner.delete(objects).await
        }
    }

    #[tokio::test]
    async fn what_was_paused_stays_so_until_it_is_to_go_on() {
        // While the last of its files is being stored, and while there are more.
        for files in [1, 3] {
            let dir = tempfile::tempdir().unwrap();
            let setup = Setup {
                library: Options { dir: dir.path().join("library"), device_file: dir.path().join("device.json") },
                secrets: dir.path().join("secrets"),
                host: Host::Server,
                hub: None,
            };
            let app = App::open(setup).unwrap();
            for n in 0..files {
                let hash = app.lib.add_file("picture.gif", format!("GIF89a {n}").as_bytes()).unwrap().hash;
                let id = app.lib.create(NewNote { parent: ROOT.into(), ..NewNote::default() }).unwrap();
                app.lib.set_meta(&id, json!({ "cover": hash }).as_object().unwrap()).unwrap();
            }
            let slow = Arc::new(Slow {
                inner: huangnotes_remote::MemoryRemote::new(),
                allowed: tokio::sync::Semaphore::new(0),
                asked: 0.into(),
            });
            *app.sync.draft.lock().await = Some(Draft {
                kind: "folder".into(),
                config: json!({}),
                make: None,
                secrets: Vec::new(),
                remote: slow.clone(),
                telegram: None,
            });
            app.sync.connect("a long passphrase", true).await.unwrap();
            let status = || app.sync.status().unwrap().remove(0);
            let stored = || slow.inner.names().iter().filter(|name| name.contains("-b-")).count();
            let soon = async |done: &dyn Fn() -> bool| {
                for _ in 0..400 {
                    if done() {
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                false
            };
            assert!(soon(&|| slow.asked.load(Ordering::SeqCst) == 1).await);
            assert_eq!(status().state, State::Syncing);

            app.sync.pause(status().id, true).unwrap();
            assert_eq!(status().state, State::Paused);
            slow.allowed.add_permits(100);
            assert!(soon(&|| stored() == 1).await);
            // Not even when somebody comes back to the window, or asks for it.
            app.sync.set_active(false);
            app.sync.set_active(true);
            app.sync.sync_now();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!((status().state, stored(), app.lib.remotes().unwrap()[0].paused), (State::Paused, 1, true));

            app.sync.pause(status().id, false).unwrap();
            assert!(soon(&|| stored() == files && status().state == State::Idle).await, "{:?}", app.sync.status());
        }
    }

    fn copy_all(from: &Path, to: &Path) {
        for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                std::fs::create_dir_all(&target).unwrap();
                copy_all(&entry.path(), &target);
            } else if !target.exists() {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    #[test]
    fn a_place_is_steady_once_it_was_in_reach_for_a_while() {
        const MINUTE: i64 = Reach::MINUTE;
        let start = 1_800_000_000_000;
        let mut reach = Reach::default();
        assert!(!reach.is_steady(start));
        for minute in 0..10 {
            reach.synced(start + minute * MINUTE);
            assert!(!reach.is_steady(start + minute * MINUTE));
        }
        reach.synced(start + 10 * MINUTE);
        assert!(reach.is_steady(start + 11 * MINUTE));
        // The computer slept.
        let morning = start + 600 * MINUTE;
        assert!(!reach.is_steady(morning));
        reach.synced(morning);
        assert!(!reach.is_steady(morning));
        reach.synced(morning + 12 * MINUTE);
        assert!(reach.is_steady(morning + 12 * MINUTE));
        // Its date is put right by a day.
        let back = morning - 1440 * MINUTE;
        reach.synced(back);
        assert!(!reach.is_steady(back));
        reach.synced(back + 10 * MINUTE);
        assert!(reach.is_steady(back + 10 * MINUTE));
    }
}
