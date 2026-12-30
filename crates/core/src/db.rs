use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::Duration;

use parking_lot::{Condvar, Mutex};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::error::{Error, Result};

/// What the remotes hold. Kept apart because format 1 had it in another shape.
const OBJECTS: &str = "
CREATE TABLE objects (
  id INTEGER PRIMARY KEY,
  remote INTEGER NOT NULL,
  name TEXT NOT NULL,
  locator TEXT NOT NULL,
  size INTEGER NOT NULL,
  done INTEGER NOT NULL DEFAULT 0,       -- 0 to do, 1 applied, 2 gone, 3 unreadable
  at INTEGER NOT NULL,                   -- when it was first seen here, or found to be gone
  written INTEGER NOT NULL DEFAULT 0,    -- when a pack was written, by a clock that all devices keep in step
  due INTEGER,                           -- from when a pack is to be written anew, because of something deleted for good
  spent INTEGER,                         -- since when nothing in a pack is of use
  -- Kept up to date by the triggers below.
  bytes INTEGER NOT NULL DEFAULT 0,      -- size of everything in a pack
  bytes_live INTEGER NOT NULL DEFAULT 0,
  live INTEGER NOT NULL DEFAULT 0,       -- number of things in it that are of use
  UNIQUE (remote, name)
);
CREATE INDEX objects_todo ON objects(remote, name) WHERE done = 0;
-- What each pack holds. `live` is what may stand in no other pack.
CREATE TABLE pack_items (
  entity TEXT NOT NULL,
  key TEXT NOT NULL,
  pack INTEGER NOT NULL,                 -- id of the object
  size INTEGER NOT NULL,
  live INTEGER NOT NULL,
  PRIMARY KEY (entity, key, pack)
) WITHOUT ROWID;
CREATE INDEX pack_items_pack ON pack_items(pack);
CREATE TRIGGER pack_items_added AFTER INSERT ON pack_items BEGIN
  UPDATE objects SET bytes = bytes + new.size, bytes_live = bytes_live + new.size * new.live, live = live + new.live WHERE id = new.pack;
END;
CREATE TRIGGER pack_items_changed AFTER UPDATE ON pack_items BEGIN
  UPDATE objects SET bytes = bytes + new.size - old.size, live = live + new.live - old.live,
    bytes_live = bytes_live + new.size * new.live - old.size * old.live WHERE id = new.pack;
END;
CREATE TRIGGER pack_items_removed AFTER DELETE ON pack_items BEGIN
  UPDATE objects SET bytes = bytes - old.size, bytes_live = bytes_live - old.size * old.live, live = live - old.live WHERE id = old.pack;
END;
";

/// What this device has put into a folder until the program that carries the
/// files has uploaded it.
const UNDERWAY: &str = "
CREATE TABLE underway (
  remote INTEGER NOT NULL,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (remote, name)
) WITHOUT ROWID;
";

const PLACES: &str = "ALTER TABLE notes ADD COLUMN places TEXT;";

const SCHEMA: &str = "
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE notes (
  seq INTEGER PRIMARY KEY,               -- also the row in `search`
  id TEXT NOT NULL UNIQUE,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,                   -- empty while protected
  sealed_title BLOB,
  title_clock TEXT NOT NULL,
  meta TEXT NOT NULL,                    -- JSON object
  meta_clocks TEXT NOT NULL,             -- JSON object, a clock for each key of meta
  protected INTEGER NOT NULL DEFAULT 0,
  trashed_at INTEGER,
  trash_root TEXT,                       -- the note that was thrown away and took this one along
  trash_parent TEXT,                     -- where it goes back to
  places TEXT,                           -- once thrown away, all places it was known to have: /id clock/id clock
  purged INTEGER NOT NULL DEFAULT 0,     -- gone for good; the row stays so that other devices learn of it
  seen TEXT,                             -- once purged, the edits that the device knew of which did it
  state_clock TEXT NOT NULL,             -- for protected, trashed_at, trash_* and purged
  created_at INTEGER NOT NULL,
  edited_at INTEGER NOT NULL,
  words INTEGER NOT NULL DEFAULT 0,
  chars INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX notes_edited ON notes(edited_at DESC) WHERE trashed_at IS NULL AND purged = 0;
CREATE INDEX notes_trash ON notes(trash_root) WHERE trashed_at IS NOT NULL;
CREATE INDEX notes_protected ON notes(id) WHERE protected = 1;

-- One row for each place a note has in the tree.
CREATE TABLE branches (
  parent_id TEXT NOT NULL,
  note_id TEXT NOT NULL,
  pos TEXT NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0,
  clock TEXT NOT NULL,
  PRIMARY KEY (parent_id, note_id)
) WITHOUT ROWID;
CREATE INDEX branches_order ON branches(parent_id, pos, note_id) WHERE deleted = 0;
CREATE INDEX branches_note ON branches(note_id, parent_id) WHERE deleted = 0;

CREATE TABLE contents (
  note_id TEXT PRIMARY KEY,
  body BLOB NOT NULL,                    -- zstd of canonical JSON, encrypted when sealed
  sealed INTEGER NOT NULL DEFAULT 0,
  hash TEXT NOT NULL,
  versions TEXT NOT NULL,
  merged INTEGER NOT NULL DEFAULT 0,     -- made by an automatic merge and not edited since
  clock TEXT NOT NULL
);

-- What a note looked like before the edits other devices may not have seen.
CREATE TABLE bases (
  note_id TEXT PRIMARY KEY,
  body BLOB NOT NULL,
  versions TEXT NOT NULL,
  at INTEGER NOT NULL
);

CREATE TABLE revisions (
  id TEXT PRIMARY KEY,
  note_id TEXT NOT NULL,
  at INTEGER NOT NULL,
  reason TEXT NOT NULL,
  label TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL,
  words INTEGER NOT NULL,
  body BLOB NOT NULL,
  sealed INTEGER NOT NULL DEFAULT 0,
  versions TEXT NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0,
  clock TEXT NOT NULL
);
CREATE INDEX revisions_note ON revisions(note_id, at DESC) WHERE deleted = 0;

CREATE TABLE relations (
  id TEXT PRIMARY KEY,
  from_id TEXT NOT NULL,
  to_id TEXT NOT NULL,
  label TEXT NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0,
  clock TEXT NOT NULL
);
CREATE INDEX relations_from ON relations(from_id) WHERE deleted = 0;
CREATE INDEX relations_to ON relations(to_id) WHERE deleted = 0;

CREATE TABLE files (
  hash TEXT PRIMARY KEY,
  size INTEGER NOT NULL,
  mime TEXT NOT NULL,
  name TEXT NOT NULL,
  width INTEGER,
  height INTEGER,
  animated INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  here INTEGER NOT NULL,                 -- the bytes are on this device
  sealed INTEGER NOT NULL DEFAULT 0,     -- stored encrypted on this device
  clock TEXT NOT NULL,
  unused_since INTEGER                   -- when it was found that nothing shows it any more
);
CREATE INDEX files_away ON files(hash) WHERE here = 0;

CREATE TABLE writing (
  day TEXT NOT NULL,
  device TEXT NOT NULL,
  book TEXT NOT NULL,
  added INTEGER NOT NULL,
  removed INTEGER NOT NULL,
  clock TEXT NOT NULL,
  PRIMARY KEY (day, device, book)
) WITHOUT ROWID;

CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, clock TEXT NOT NULL) WITHOUT ROWID;

-- Derived from the tables above, for this device only.
CREATE TABLE links (from_id TEXT NOT NULL, to_id TEXT NOT NULL, PRIMARY KEY (from_id, to_id)) WITHOUT ROWID;
CREATE INDEX links_to ON links(to_id);
CREATE TABLE tags (tag TEXT NOT NULL, note_id TEXT NOT NULL, PRIMARY KEY (tag, note_id)) WITHOUT ROWID;
CREATE INDEX tags_note ON tags(note_id);
-- A `?` in place of a hash: the note is locked, and which files it shows is not known.
CREATE TABLE file_uses (hash TEXT NOT NULL, owner TEXT NOT NULL, PRIMARY KEY (hash, owner)) WITHOUT ROWID;
CREATE INDEX file_uses_owner ON file_uses(owner);
CREATE VIRTUAL TABLE search USING fts5(
  title, body, content='', contentless_delete=1, prefix='2 3',
  tokenize='unicode61 remove_diacritics 2'
);

-- Sync.
CREATE TABLE remotes (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  config TEXT NOT NULL,
  cursor TEXT,
  synced_at INTEGER,
  paused INTEGER NOT NULL DEFAULT 0,
  listed_at INTEGER                      -- when all of its objects were last listed
);
CREATE TABLE dirty (
  remote INTEGER NOT NULL,
  entity TEXT NOT NULL,
  key TEXT NOT NULL,
  turn INTEGER NOT NULL,                 -- changes whenever the entry is marked again
  PRIMARY KEY (remote, entity, key)
) WITHOUT ROWID;
{OBJECTS}
{UNDERWAY}
CREATE TABLE sent_files (remote INTEGER NOT NULL, hash TEXT NOT NULL, PRIMARY KEY (remote, hash)) WITHOUT ROWID;
";

const VERSION: i64 = 4;

/// From format 1, which knew the contents of small packs only. The large ones
/// are read once more to learn what is in them.
const FROM_1: &str = "
DROP INDEX objects_todo;
ALTER TABLE objects RENAME TO old_objects;
ALTER TABLE pack_items RENAME TO old_pack_items;
{OBJECTS}
INSERT INTO objects (remote, name, locator, size, done, at)
  SELECT remote, name, locator, size, done, CAST(strftime('%s', 'now') AS INTEGER) * 1000 FROM old_objects;
INSERT INTO pack_items
  SELECT i.entity, i.key, o.id, 1, 1 FROM old_pack_items i JOIN objects o ON o.remote = i.remote AND o.name = i.pack;
UPDATE objects SET done = 0
  WHERE done = 1 AND name GLOB 'hn1-????????-[ps]-*' AND id NOT IN (SELECT pack FROM pack_items);
UPDATE objects SET done = 1 WHERE done = 0 AND name GLOB 'hn1-????????-m-*';
DROP TABLE old_objects;
DROP TABLE old_pack_items;
ALTER TABLE files ADD COLUMN unused_since INTEGER;
ALTER TABLE notes ADD COLUMN seen TEXT;
ALTER TABLE remotes ADD COLUMN listed_at INTEGER;
{UNDERWAY}
{PLACES}
";

/// Which files may have to change their form, because other notes show them now, or a note that
/// shows them was protected. Only the writing connection has this, and looks at it after every
/// transaction.
const TOUCHED: &str = "
CREATE TEMP TABLE touched (hash TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TEMP TRIGGER use_added AFTER INSERT ON main.file_uses BEGIN
  INSERT OR IGNORE INTO touched VALUES (new.hash);
END;
CREATE TEMP TRIGGER use_ended AFTER DELETE ON main.file_uses BEGIN
  INSERT OR IGNORE INTO touched VALUES (old.hash);
END;
CREATE TEMP TRIGGER note_protected AFTER UPDATE OF protected ON main.notes WHEN new.protected <> old.protected BEGIN
  INSERT OR IGNORE INTO touched SELECT hash FROM file_uses
    WHERE owner = new.id OR owner IN (SELECT 'revision ' || id FROM revisions WHERE note_id = new.id);
END;
";

fn tune(db: &Connection) -> Result<()> {
    db.busy_timeout(Duration::from_secs(10))?;
    db.set_prepared_statement_cache_capacity(128);
    db.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA cache_size = -32000; PRAGMA mmap_size = 268435456;")?;
    Ok(())
}

pub(crate) fn open_writer(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    tune(&db)?;
    // FULL costs one disk flush a second while typing and means that a power
    // cut can't take back a paragraph that was already saved.
    db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA secure_delete = FAST;")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let build = |sql: &str| {
        let sql = sql.replace("{OBJECTS}", OBJECTS).replace("{UNDERWAY}", UNDERWAY).replace("{PLACES}", PLACES);
        let done = db.execute_batch(&format!("BEGIN; {sql} PRAGMA user_version = {VERSION}; COMMIT;"));
        if done.is_err() {
            let _ = db.execute_batch("ROLLBACK");
        }
        done
    };
    match version {
        0 => build(SCHEMA)?,
        1 => build(FROM_1)?,
        2 => build("{UNDERWAY} {PLACES}")?,
        3 => build(PLACES)?,
        VERSION => {}
        newer => {
            return Err(Error::invalid(format!(
                "This library was opened by a newer HuangNotes (format {newer}). Update this one to use it."
            )));
        }
    }
    db.execute_batch(TOUCHED)?;
    Ok(db)
}

/// Read-only connections. They see the last committed state and never wait for
/// the writer.
pub(crate) struct Pool {
    path: PathBuf,
    idle: Mutex<(Vec<Connection>, usize)>,
    returned: Condvar,
}

const READERS: usize = 6;

impl Pool {
    pub fn new(path: PathBuf) -> Self {
        Self { path, idle: Mutex::new((Vec::new(), 0)), returned: Condvar::new() }
    }

    pub fn get(&self) -> Result<Reader<'_>> {
        let mut state = self.idle.lock();
        loop {
            if let Some(db) = state.0.pop() {
                return Ok(Reader { pool: self, db: Some(db) });
            }
            if state.1 < READERS {
                state.1 += 1;
                drop(state);
                return match self.open() {
                    Ok(db) => Ok(Reader { pool: self, db: Some(db) }),
                    Err(e) => {
                        self.idle.lock().1 -= 1;
                        Err(e)
                    }
                };
            }
            self.returned.wait(&mut state);
        }
    }

    fn open(&self) -> Result<Connection> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(&self.path, flags)?;
        tune(&db)?;
        Ok(db)
    }
}

pub(crate) struct Reader<'a> {
    pool: &'a Pool,
    db: Option<Connection>,
}

impl Deref for Reader<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.db.as_ref().expect("held until drop")
    }
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        if let Some(db) = self.db.take() {
            self.pool.idle.lock().0.push(db);
            self.pool.returned.notify_one();
        }
    }
}

pub(crate) fn get_kv(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db.prepare_cached("SELECT value FROM kv WHERE key = ?")?.query_row([key], |r| r.get(0)).optional()?)
}

pub(crate) fn set_kv(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.prepare_cached("INSERT INTO kv VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")?
        .execute(params![key, value])?;
    Ok(())
}

pub(crate) fn delete_kv(db: &Connection, key: &str) -> Result<()> {
    db.execute("DELETE FROM kv WHERE key = ?", [key])?;
    Ok(())
}
