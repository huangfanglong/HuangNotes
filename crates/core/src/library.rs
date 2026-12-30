use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

use crate::ROOT;
use crate::crypto::Keyring;
use crate::db::{self, Pool, Reader};
use crate::error::{Error, Result};
use crate::files;
use crate::fonts;
use crate::ids::{Clock, now_ms, random_name};

/// Where a library lives.
#[derive(Clone, Debug)]
pub struct Options {
    /// Holds `library.db`, `files/` and `backups/`.
    pub dir: PathBuf,
    /// Names this device. Keep it outside `dir`: when the library folder is
    /// copied to another computer or restored from a backup, the copy must
    /// count its edits as a device of its own.
    pub device_file: PathBuf,
}

/// Where a note goes among its siblings.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    First,
    #[default]
    Last,
    After(String),
    Before(String),
}

/// What a transaction touched, for whoever shows the library.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// Notes whose title, properties or state changed.
    pub notes: BTreeSet<String>,
    /// Notes whose content changed, and the hash of what they hold now.
    pub content: BTreeMap<String, String>,
    /// Notes whose list of children changed.
    pub parents: BTreeSet<String>,
    /// Names of changed settings.
    pub settings: BTreeSet<String>,
    /// Too much changed to list it.
    pub everything: bool,
    /// The change came from another device.
    pub synced: bool,
}

impl Changes {
    fn is_empty(&self) -> bool {
        !self.everything
            && self.notes.is_empty()
            && self.content.is_empty()
            && self.parents.is_empty()
            && self.settings.is_empty()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Totals {
    pub notes: i64,
    pub words: i64,
    pub files: i64,
    pub file_bytes: i64,
}

/// An open library. Clones share it.
#[derive(Clone)]
pub struct Library(pub(crate) Arc<Inner>);

pub(crate) struct Inner {
    pub dir: PathBuf,
    device_file: PathBuf,
    writer: Mutex<Connection>,
    readers: Pool,
    pub clock: Clock,
    pub protection: RwLock<Option<Keyring>>,
    pub recent: Mutex<Recent>,
    events: broadcast::Sender<Changes>,
    turn: AtomicI64,
}

/// Contents handed to an editor lately. A save names the version it started
/// from, and if the note changed meanwhile that version is the base of a merge.
#[derive(Default)]
pub(crate) struct Recent(VecDeque<(String, String, Arc<Value>)>);

impl Recent {
    pub fn remember(&mut self, note: &str, hash: &str, content: Arc<Value>) {
        self.0.retain(|(n, h, _)| !(n == note && h == hash));
        self.0.push_back((note.to_owned(), hash.to_owned(), content));
        while self.0.len() > 48 {
            self.0.pop_front();
        }
    }

    pub fn find(&self, note: &str, hash: &str) -> Option<Arc<Value>> {
        self.0.iter().find(|(n, h, _)| n == note && h == hash).map(|(_, _, c)| c.clone())
    }

    pub fn forget_all(&mut self) {
        self.0.clear();
    }
}

#[derive(Serialize, Deserialize)]
struct DeviceFile {
    library: String,
    device: String,
    /// Changes with every push, here and in the library. When the two differ,
    /// the library is a copy or was restored.
    pushed: String,
}

impl Library {
    pub fn open(options: &Options) -> Result<Self> {
        std::fs::create_dir_all(options.dir.join("files"))?;
        let path = options.dir.join("library.db");
        let db = db::open_writer(&path)?;
        let library = match db::get_kv(&db, "library")? {
            Some(id) => id,
            None => {
                let id = random_name(12);
                db::set_kv(&db, "library", &id)?;
                id
            }
        };
        let device = identify(&db, &library, &options.device_file)?;
        let clock = Clock::new(device);
        if let Some(last) = db::get_kv(&db, "clock")? {
            clock.observe(&last);
        }
        db.execute(
            "INSERT OR IGNORE INTO notes (id, kind, title, title_clock, meta, meta_clocks, state_clock, created_at, edited_at)
             VALUES (?, 'root', '', '', '{}', '{}', '', ?, 0)",
            params![ROOT, now_ms()],
        )?;
        let (events, _) = broadcast::channel(256);
        Ok(Self(Arc::new(Inner {
            dir: options.dir.clone(),
            device_file: options.device_file.clone(),
            writer: Mutex::new(db),
            readers: Pool::new(path),
            clock,
            protection: RwLock::new(None),
            recent: Mutex::default(),
            events,
            turn: AtomicI64::new(now_ms() << 12),
        })))
    }

    pub fn dir(&self) -> &Path {
        &self.0.dir
    }

    /// This device's name in the sync history.
    pub fn device(&self) -> &str {
        self.0.clock.device()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Changes> {
        self.0.events.subscribe()
    }

    pub(crate) fn read(&self) -> Result<Reader<'_>> {
        self.0.readers.get()
    }

    /// Runs `work` in one transaction and announces what it changed.
    pub(crate) fn write<T>(&self, work: impl FnOnce(&Write) -> Result<T>) -> Result<T> {
        self.write_from(None, work)
    }

    /// Like `write`, for changes that arrived from a remote.
    pub(crate) fn write_from<T>(&self, remote: Option<i64>, work: impl FnOnce(&Write) -> Result<T>) -> Result<T> {
        let (out, mut changes, odd) = {
            let mut db = self.0.writer.lock();
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let write = Write { tx, lib: self, remote, changes: RefCell::default() };
            let out = work(&write)?;
            let odd = files::touched(&write.tx)?;
            let Write { tx, changes, .. } = write;
            let changes = changes.into_inner();
            if !changes.is_empty() {
                db::set_kv(&tx, "clock", &self.0.clock.stamp())?;
            }
            tx.commit()?;
            (out, changes, odd)
        };
        if !changes.is_empty() {
            changes.synced = remote.is_some();
            if changes.notes.len() + changes.content.len() + changes.parents.len() > 600 {
                changes = Changes { everything: true, synced: changes.synced, ..Changes::default() };
            }
            // Fails only when nobody listens.
            let _ = self.0.events.send(changes);
        }
        for hash in odd {
            // What was written is stored all the same. The next sweep tries it again.
            if let Err(e) = self.settle_file(&hash) {
                tracing::warn!("a file of a protected note stays as it is for now: {e}");
            }
        }
        Ok(out)
    }

    /// Runs `work` on the writing connection outside a transaction.
    pub(crate) fn maintain<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        work(&self.0.writer.lock())
    }

    /// A setting that follows the library to every device.
    pub fn setting(&self, key: &str) -> Result<Option<Value>> {
        let text: Option<String> = self
            .read()?
            .prepare_cached("SELECT value FROM settings WHERE key = ?")?
            .query_row([key], |r| r.get(0))
            .optional()?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> Result<()> {
        self.write(|w| w.set_setting(key, value))
    }

    /// All settings whose names begin like this, but not those that were taken back.
    pub fn settings_with(&self, begin: &str) -> Result<Vec<(String, Value)>> {
        let db = self.read()?;
        let mut query = db.prepare_cached(
            "SELECT key, value FROM settings WHERE substr(key, 1, length(?1)) = ?1 AND value <> 'null' ORDER BY key",
        )?;
        let rows = query.query_map([begin], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        let read = |row: rusqlite::Result<(String, String)>| {
            row.map(|(key, value)| Some((key, serde_json::from_str(&value).ok()?))).transpose()
        };
        Ok(rows.filter_map(read).collect::<rusqlite::Result<_>>()?)
    }

    /// A setting for this device only.
    pub fn local(&self, key: &str) -> Result<Option<Value>> {
        let text = db::get_kv(&*self.read()?, &format!("local:{key}"))?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set_local(&self, key: &str, value: &Value) -> Result<()> {
        self.maintain(|db| match value {
            Value::Null => db::delete_kv(db, &format!("local:{key}")),
            value => db::set_kv(db, &format!("local:{key}"), &value.to_string()),
        })
    }

    pub fn totals(&self) -> Result<Totals> {
        Ok(self.read()?.query_row(
            "SELECT (SELECT COUNT(*) FROM notes WHERE trashed_at IS NULL AND purged = 0 AND kind <> 'root'),
               (SELECT COALESCE(SUM(words), 0) FROM notes WHERE trashed_at IS NULL AND purged = 0),
               (SELECT COUNT(*) FROM files WHERE here = 1 OR unused_since IS NULL),
               (SELECT COALESCE(SUM(size), 0) FROM files WHERE here = 1 OR unused_since IS NULL)",
            [],
            |r| Ok(Totals { notes: r.get(0)?, words: r.get(1)?, files: r.get(2)?, file_bytes: r.get(3)? }),
        )?)
    }

    /// Notes a push in the library and in the device file.
    pub(crate) fn note_push(&self) -> Result<()> {
        let pushed = random_name(12);
        self.maintain(|db| {
            db::set_kv(db, "pushed", &pushed)?;
            let library = db::get_kv(db, "library")?.unwrap_or_default();
            write_device_file(&self.0.device_file, &DeviceFile { library, device: self.device().into(), pushed })
        })
    }
}

fn identify(db: &Connection, library: &str, path: &Path) -> Result<String> {
    let known = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<DeviceFile>(&b).ok());
    let pushed = db::get_kv(db, "pushed")?.unwrap_or_default();
    match known {
        Some(file) if file.library == library && file.pushed == pushed => Ok(file.device),
        _ => {
            let file = DeviceFile { library: library.into(), device: random_name(8), pushed };
            write_device_file(path, &file)?;
            Ok(file.device)
        }
    }
}

fn write_device_file(path: &Path, file: &DeviceFile) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("tmp");
    std::fs::write(&partial, serde_json::to_vec(file)?)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// One transaction.
pub(crate) struct Write<'a> {
    pub tx: Transaction<'a>,
    pub lib: &'a Library,
    /// The remote whose changes are being applied, if any.
    pub remote: Option<i64>,
    changes: RefCell<Changes>,
}

/// Things that sync. The names are part of the sync format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entity {
    Note,
    Branch,
    Content,
    Revision,
    Relation,
    File,
    Writing,
    Setting,
}

impl Entity {
    pub const ALL: [Entity; 8] = [
        Entity::Note,
        Entity::Branch,
        Entity::Content,
        Entity::Revision,
        Entity::Relation,
        Entity::File,
        Entity::Writing,
        Entity::Setting,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Entity::Note => "note",
            Entity::Branch => "branch",
            Entity::Content => "content",
            Entity::Revision => "revision",
            Entity::Relation => "relation",
            Entity::File => "file",
            Entity::Writing => "writing",
            Entity::Setting => "setting",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.name() == name)
    }
}

impl Write<'_> {
    pub fn stamp(&self) -> String {
        self.lib.0.clock.stamp()
    }

    /// Queues an entity for every remote that doesn't have this state yet.
    pub fn mark(&self, entity: Entity, key: &str) -> Result<()> {
        self.queue(entity, key, self.remote)
    }

    /// Queues an entity whose state is new to all remotes, including the one
    /// whose changes are being applied.
    pub fn mark_everywhere(&self, entity: Entity, key: &str) -> Result<()> {
        self.queue(entity, key, None)
    }

    fn queue(&self, entity: Entity, key: &str, except: Option<i64>) -> Result<()> {
        self.tx
            .prepare_cached(
                "INSERT INTO dirty SELECT id, ?1, ?2, ?3 FROM remotes WHERE id IS NOT ?4
                 ON CONFLICT DO UPDATE SET turn = excluded.turn",
            )?
            .execute(params![entity.name(), key, self.turn(), except])?;
        Ok(())
    }

    pub fn turn(&self) -> i64 {
        self.lib.0.turn.fetch_add(1, Ordering::Relaxed)
    }

    pub fn changed_note(&self, id: &str) {
        self.changes.borrow_mut().notes.insert(id.to_owned());
    }

    pub fn changed_content(&self, id: &str, hash: &str) {
        self.changes.borrow_mut().content.insert(id.to_owned(), hash.to_owned());
    }

    pub fn changed_children(&self, id: &str) {
        self.changes.borrow_mut().parents.insert(id.to_owned());
    }

    pub fn changed_everything(&self) {
        self.changes.borrow_mut().everything = true;
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> Result<()> {
        self.put_setting(key, &value.to_string(), &self.stamp())?;
        self.mark(Entity::Setting, key)
    }

    pub fn put_setting(&self, key: &str, value: &str, clock: &str) -> Result<()> {
        self.tx.execute(
            "INSERT INTO settings VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, clock = excluded.clock",
            params![key, value, clock],
        )?;
        if key == fonts::SETTING {
            self.put_file_uses(&format!("setting {key}"), &fonts::files(&serde_json::from_str(value)?))?;
        }
        self.changed_setting(key);
        Ok(())
    }

    pub fn changed_setting(&self, key: &str) {
        self.changes.borrow_mut().settings.insert(key.to_owned());
    }
}

pub(crate) fn exists(db: &Connection, id: &str) -> Result<()> {
    let found = db.prepare_cached("SELECT 1 FROM notes WHERE id = ? AND purged = 0")?.exists([id])?;
    if found { Ok(()) } else { Err(Error::NoSuchNote) }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::NewNote;

    /// A library in a temporary folder that goes away with it.
    pub struct TestLibrary {
        pub lib: Library,
        pub dir: tempfile::TempDir,
    }

    impl std::ops::Deref for TestLibrary {
        type Target = Library;
        fn deref(&self) -> &Library {
            &self.lib
        }
    }

    pub fn options(dir: &Path) -> Options {
        Options { dir: dir.join("library"), device_file: dir.join("device.json") }
    }

    pub fn library() -> TestLibrary {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::open(&options(dir.path())).unwrap();
        TestLibrary { lib, dir }
    }

    pub fn doc(paragraphs: &[&str]) -> Value {
        serde_json::json!({ "type": "doc", "content": paragraphs.iter().map(|p| match *p {
            "" => serde_json::json!({ "type": "paragraph" }),
            text => serde_json::json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] }),
        }).collect::<Vec<_>>() })
    }

    impl TestLibrary {
        /// Closes it and opens it again, as when the app is started anew.
        pub fn reopen(self) -> Self {
            let Self { lib, dir } = self;
            drop(lib);
            Self { lib: Library::open(&options(dir.path())).unwrap(), dir }
        }

        pub fn add(&self, parent: &str, title: &str) -> String {
            self.add_text(parent, title, &[])
        }

        pub fn add_text(&self, parent: &str, title: &str, paragraphs: &[&str]) -> String {
            self.create(NewNote {
                parent: parent.into(),
                title: title.into(),
                content: Some(doc(paragraphs)),
                ..NewNote::default()
            })
            .unwrap()
        }

        /// As if the note had arrived from another device, but not yet what it says.
        pub fn lose_text(&self, id: &str) {
            self.write(|w| Ok(w.tx.execute("DELETE FROM contents WHERE note_id = ?", [id])?)).unwrap();
        }

        pub fn text(&self, id: &str) -> String {
            huangnotes_doc::text::plain(&self.note(id).unwrap().content.unwrap())
        }

        pub fn titles(&self, parent: &str) -> Vec<String> {
            self.children(parent).unwrap().into_iter().map(|r| r.title).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::testing::*;
    use super::*;

    #[test]
    fn a_copied_library_becomes_a_new_device() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let first = {
            let lib = Library::open(&options).unwrap();
            lib.note_push().unwrap();
            lib.device().to_owned()
        };
        assert_eq!(Library::open(&options).unwrap().device(), first);

        // Restore an older state of the library next to a newer device file.
        let backup = dir.path().join("old.db");
        std::fs::copy(options.dir.join("library.db"), &backup).unwrap();
        Library::open(&options).unwrap().note_push().unwrap();
        std::fs::copy(&backup, options.dir.join("library.db")).unwrap();
        assert_ne!(Library::open(&options).unwrap().device(), first);
    }

    #[test]
    fn settings_and_local_settings_are_separate() {
        let lib = library();
        lib.set_setting("goal", &1000.into()).unwrap();
        lib.set_local("goal", &5.into()).unwrap();
        assert_eq!(lib.setting("goal").unwrap(), Some(1000.into()));
        assert_eq!(lib.local("goal").unwrap(), Some(5.into()));
        lib.set_local("goal", &Value::Null).unwrap();
        assert_eq!(lib.local("goal").unwrap(), None);
    }

    #[test]
    fn settings_of_one_kind_are_found_by_how_they_begin() {
        let lib = library();
        for (key, value) in
            [("shape:b", json!(2)), ("shape:a", json!({ "x": 1 })), ("shape:c", Value::Null), ("shapes", json!(3))]
        {
            lib.set_setting(key, &value).unwrap();
        }
        let found = lib.settings_with("shape:").unwrap();
        assert_eq!(found, [("shape:a".to_owned(), json!({ "x": 1 })), ("shape:b".to_owned(), json!(2))]);
        assert!(lib.settings_with("sh%:").unwrap().is_empty());
    }
}
