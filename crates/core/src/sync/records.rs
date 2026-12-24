//! What travels between devices. A record is the whole present state of one
//! thing, so records can arrive late, twice or in any order: the newer state
//! wins, field by field where two devices may have changed different fields.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use huangnotes_doc::merge::merge;
use huangnotes_doc::text::Count;
use rusqlite::{Connection, OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;
use serde_json::{Map, Value};

use crate::ROOT;
use crate::content::{Body, body, decode, files};
use crate::crypto::WrappedKey;
use crate::error::{Error, Result};
use crate::history::Reason;
use crate::ids::{Versions, now_ms};
use crate::library::{Entity, Write};
use crate::notes::branch_key;
use crate::protect::{SETTING as PROTECTION, spare_setting};

/// The entity's name and its encoded state. Kept apart so that a version that
/// doesn't know an entity can step over it.
#[derive(Serialize, Deserialize)]
pub(super) struct Record(pub String, pub ByteBuf);

#[derive(Serialize, Deserialize)]
struct NoteState {
    id: String,
    kind: String,
    created_at: i64,
    title: String,
    sealed_title: Option<ByteBuf>,
    title_clock: String,
    meta: String,
    meta_clocks: String,
    protected: bool,
    trashed_at: Option<i64>,
    trash_root: Option<String>,
    trash_parent: Option<String>,
    purged: bool,
    state_clock: String,
}

#[derive(Serialize, Deserialize)]
struct BranchState {
    parent: String,
    note: String,
    pos: String,
    deleted: bool,
    clock: String,
}

#[derive(Serialize, Deserialize)]
struct ContentState {
    note: String,
    body: ByteBuf,
    sealed: bool,
    hash: String,
    versions: Versions,
    merged: bool,
    clock: String,
    words: u32,
    chars: u32,
    edited_at: i64,
}

#[derive(Serialize, Deserialize)]
struct RevisionState {
    id: String,
    note: String,
    at: i64,
    reason: String,
    label: String,
    title: String,
    words: u32,
    body: ByteBuf,
    sealed: bool,
    versions: String,
    deleted: bool,
    clock: String,
}

#[derive(Serialize, Deserialize)]
struct RelationState {
    id: String,
    from: String,
    to: String,
    label: String,
    deleted: bool,
    clock: String,
}

#[derive(Serialize, Deserialize)]
struct FileState {
    hash: String,
    size: i64,
    mime: String,
    name: String,
    width: Option<u32>,
    height: Option<u32>,
    animated: bool,
    created_at: i64,
    clock: String,
}

#[derive(Serialize, Deserialize)]
struct WritingState {
    day: String,
    device: String,
    book: String,
    added: u32,
    removed: u32,
    clock: String,
}

#[derive(Serialize, Deserialize)]
struct SettingState {
    key: String,
    value: String,
    clock: String,
}

fn pack<T: Serialize>(state: &T) -> Result<Vec<u8>> {
    rmp_serde::to_vec_named(state).map_err(|e| Error::Damaged(e.to_string()))
}

fn unpack<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    rmp_serde::from_slice(bytes).map_err(|e| Error::Damaged(e.to_string()))
}

/// Reads the present state of one thing. `None` if it no longer exists here.
pub(super) fn load(db: &Connection, entity: Entity, key: &str) -> Result<Option<Record>> {
    let bytes = match entity {
        Entity::Note => db
            .prepare_cached(
                "SELECT kind, created_at, title, sealed_title, title_clock, meta, meta_clocks, protected,
                   trashed_at, trash_root, trash_parent, purged, state_clock FROM notes WHERE id = ?",
            )?
            .query_row([key], |r| {
                Ok(NoteState {
                    id: key.into(),
                    kind: r.get(0)?,
                    created_at: r.get(1)?,
                    title: r.get(2)?,
                    sealed_title: r.get::<_, Option<Vec<u8>>>(3)?.map(ByteBuf::from),
                    title_clock: r.get(4)?,
                    meta: r.get(5)?,
                    meta_clocks: r.get(6)?,
                    protected: r.get(7)?,
                    trashed_at: r.get(8)?,
                    trash_root: r.get(9)?,
                    trash_parent: r.get(10)?,
                    purged: r.get(11)?,
                    state_clock: r.get(12)?,
                })
            })
            .optional()?
            .map(|s| pack(&s)),
        Entity::Branch => {
            let (parent, note) = key.split_once('/').unwrap_or_default();
            db.prepare_cached("SELECT pos, deleted, clock FROM branches WHERE parent_id = ? AND note_id = ?")?
                .query_row([parent, note], |r| {
                    Ok(BranchState {
                        parent: parent.into(),
                        note: note.into(),
                        pos: r.get(0)?,
                        deleted: r.get(1)?,
                        clock: r.get(2)?,
                    })
                })
                .optional()?
                .map(|s| pack(&s))
        }
        Entity::Content => match body(db, key)? {
            None => None,
            Some(b) => {
                let (words, chars, edited_at) = db
                    .prepare_cached("SELECT words, chars, edited_at FROM notes WHERE id = ?")?
                    .query_row([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                Some(pack(&ContentState {
                    note: key.into(),
                    body: ByteBuf::from(b.bytes),
                    sealed: b.sealed,
                    hash: b.hash,
                    versions: b.versions,
                    merged: b.merged,
                    clock: b.clock,
                    words,
                    chars,
                    edited_at,
                }))
            }
        },
        Entity::Revision => db
            .prepare_cached(
                "SELECT note_id, at, reason, label, title, words, body, sealed, versions, deleted, clock FROM revisions WHERE id = ?",
            )?
            .query_row([key], |r| {
                Ok(RevisionState {
                    id: key.into(),
                    note: r.get(0)?,
                    at: r.get(1)?,
                    reason: r.get(2)?,
                    label: r.get(3)?,
                    title: r.get(4)?,
                    words: r.get(5)?,
                    body: ByteBuf::from(r.get::<_, Vec<u8>>(6)?),
                    sealed: r.get(7)?,
                    versions: r.get(8)?,
                    deleted: r.get(9)?,
                    clock: r.get(10)?,
                })
            })
            .optional()?
            .map(|s| pack(&s)),
        Entity::Relation => db
            .prepare_cached("SELECT from_id, to_id, label, deleted, clock FROM relations WHERE id = ?")?
            .query_row([key], |r| {
                Ok(RelationState {
                    id: key.into(),
                    from: r.get(0)?,
                    to: r.get(1)?,
                    label: r.get(2)?,
                    deleted: r.get(3)?,
                    clock: r.get(4)?,
                })
            })
            .optional()?
            .map(|s| pack(&s)),
        Entity::File => db
            .prepare_cached(
                "SELECT size, mime, name, width, height, animated, created_at, clock FROM files WHERE hash = ?",
            )?
            .query_row([key], |r| {
                Ok(FileState {
                    hash: key.into(),
                    size: r.get(0)?,
                    mime: r.get(1)?,
                    name: r.get(2)?,
                    width: r.get(3)?,
                    height: r.get(4)?,
                    animated: r.get(5)?,
                    created_at: r.get(6)?,
                    clock: r.get(7)?,
                })
            })
            .optional()?
            .map(|s| pack(&s)),
        Entity::Writing => {
            let mut parts = key.splitn(3, '/');
            let mut part = || parts.next().unwrap_or("").to_owned();
            let (day, device, book) = (part(), part(), part());
            db.prepare_cached("SELECT added, removed, clock FROM writing WHERE day = ? AND device = ? AND book = ?")?
                .query_row([&day, &device, &book], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?
                .map(|(added, removed, clock)| pack(&WritingState { day, device, book, added, removed, clock }))
        }
        Entity::Setting => db
            .prepare_cached("SELECT value, clock FROM settings WHERE key = ?")?
            .query_row([key], |r| Ok(SettingState { key: key.into(), value: r.get(0)?, clock: r.get(1)? }))
            .optional()?
            .map(|s| pack(&s)),
    };
    Ok(bytes.transpose()?.map(|b| Record(entity.name().into(), ByteBuf::from(b))))
}

/// What applying records led to.
#[derive(Default)]
pub(super) struct Applied {
    /// Notes whose place in the tree has to be checked.
    pub check: BTreeSet<String>,
    /// Notes where two devices changed the same words.
    pub conflicts: BTreeSet<String>,
}

impl Write<'_> {
    /// Merges one record into the library. Returns its key.
    pub(super) fn apply(&self, record: &Record, out: &mut Applied) -> Result<Option<(Entity, String)>> {
        let Some(entity) = Entity::parse(&record.0) else { return Ok(None) };
        let bytes = &record.1;
        let key = match entity {
            Entity::Note => self.apply_note(unpack(bytes)?, out)?,
            Entity::Branch => self.apply_branch(unpack(bytes)?, out)?,
            Entity::Content => self.apply_content(unpack(bytes)?, out)?,
            Entity::Revision => self.apply_revision(unpack(bytes)?)?,
            Entity::Relation => self.apply_relation(unpack(bytes)?)?,
            Entity::File => self.apply_file(unpack(bytes)?)?,
            Entity::Writing => self.apply_writing(unpack(bytes)?)?,
            Entity::Setting => self.apply_setting(unpack(bytes)?)?,
        };
        Ok(Some((entity, key)))
    }

    fn observe(&self, clock: &str) {
        self.lib.0.clock.observe(clock);
    }

    /// The remote has just shown that it holds this very state.
    fn unmark(&self, entity: Entity, key: &str) -> Result<()> {
        self.tx.prepare_cached("DELETE FROM dirty WHERE remote = ? AND entity = ? AND key = ?")?.execute(params![
            self.remote,
            entity.name(),
            key
        ])?;
        Ok(())
    }

    /// The clock of a row, and what to do with a record that carries `clock`.
    fn newer(&self, entity: Entity, key: &str, sql: &str, args: &[&str], clock: &str) -> Result<bool> {
        self.observe(clock);
        let known: Option<String> =
            self.tx.prepare_cached(sql)?.query_row(rusqlite::params_from_iter(args), |r| r.get(0)).optional()?;
        match known.as_deref().map(|k| clock.cmp(k)) {
            None | Some(Ordering::Greater) => {
                self.mark(entity, key)?;
                Ok(true)
            }
            Some(Ordering::Equal) => {
                self.unmark(entity, key)?;
                Ok(false)
            }
            Some(Ordering::Less) => Ok(false),
        }
    }

    /// A row to hang other records on until the note's own record arrives. Its
    /// empty clocks lose against anything.
    fn ensure_note(&self, id: &str) -> Result<()> {
        self.tx
            .prepare_cached(
                "INSERT OR IGNORE INTO notes (id, kind, title, title_clock, meta, meta_clocks, state_clock, created_at, edited_at)
                 VALUES (?, 'text', '', '', '{}', '{}', '', 0, 0)",
            )?
            .execute([id])?;
        Ok(())
    }

    fn apply_note(&self, note: NoteState, out: &mut Applied) -> Result<String> {
        let id = note.id;
        if id == ROOT {
            return Ok(id);
        }
        self.ensure_note(&id)?;
        for clock in [&note.title_clock, &note.state_clock] {
            self.observe(clock);
        }
        let (title_clock, state_clock, meta, clocks, purged): (String, String, String, String, bool) = self
            .tx
            .prepare_cached("SELECT title_clock, state_clock, meta, meta_clocks, purged FROM notes WHERE id = ?")?
            .query_row([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        let mut changed = false;
        let mut same = title_clock == note.title_clock && state_clock == note.state_clock;
        if note.title_clock > title_clock {
            self.tx.execute(
                "UPDATE notes SET kind = ?, created_at = ?, title = ?, sealed_title = ?, title_clock = ?,
                   edited_at = MAX(edited_at, ?) WHERE id = ?",
                params![
                    note.kind,
                    note.created_at,
                    note.title,
                    note.sealed_title.as_deref(),
                    note.title_clock,
                    note.created_at,
                    id
                ],
            )?;
            changed = true;
        }
        if note.state_clock > state_clock {
            self.tx.execute(
                "UPDATE notes SET protected = ?, trashed_at = ?, trash_root = ?, trash_parent = ?, purged = ?, state_clock = ? WHERE id = ?",
                params![
                    note.protected,
                    note.trashed_at,
                    note.trash_root,
                    note.trash_parent,
                    note.purged,
                    note.state_clock,
                    id
                ],
            )?;
            out.check.insert(id.clone());
            changed = true;
            if note.purged && !purged {
                self.erase(&id)?;
            }
        }
        let gone: bool = self.tx.query_row("SELECT purged FROM notes WHERE id = ?", [&id], |r| r.get(0))?;
        if !gone {
            let (mine, theirs): (Map<String, Value>, Map<String, Value>) =
                (serde_json::from_str(&meta)?, serde_json::from_str(&note.meta)?);
            let (mut meta, mut meta_clocks) = (mine, serde_json::from_str::<Map<String, Value>>(&clocks)?);
            let their_clocks: Map<String, Value> = serde_json::from_str(&note.meta_clocks)?;
            same &= meta_clocks == their_clocks;
            let mut fresh = false;
            for (name, clock) in their_clocks {
                let stamp = clock.as_str().unwrap_or("");
                self.observe(stamp);
                if stamp > meta_clocks.get(&name).and_then(Value::as_str).unwrap_or("") {
                    match theirs.get(&name) {
                        Some(value) => meta.insert(name.clone(), value.clone()),
                        None => meta.remove(&name),
                    };
                    meta_clocks.insert(name, clock);
                    fresh = true;
                }
            }
            if fresh {
                self.put_meta(&id, &meta, &meta_clocks)?;
                changed = true;
            }
        }
        if changed {
            self.index(&id)?;
            self.changed_note(&id);
            self.mark(Entity::Note, &id)?;
        } else if same {
            self.unmark(Entity::Note, &id)?;
        }
        Ok(id)
    }

    fn apply_branch(&self, branch: BranchState, out: &mut Applied) -> Result<String> {
        let key = branch_key(&branch.parent, &branch.note);
        let sql = "SELECT clock FROM branches WHERE parent_id = ? AND note_id = ?";
        if self.newer(Entity::Branch, &key, sql, &[&branch.parent, &branch.note], &branch.clock)? {
            self.tx.prepare_cached("INSERT OR REPLACE INTO branches VALUES (?, ?, ?, ?, ?)")?.execute(params![
                branch.parent,
                branch.note,
                branch.pos,
                branch.deleted,
                branch.clock
            ])?;
            self.changed_children(&branch.parent);
            self.changed_note(&branch.note);
            out.check.insert(branch.note);
        }
        Ok(key)
    }

    fn apply_content(&self, content: ContentState, out: &mut Applied) -> Result<String> {
        let id = content.note.clone();
        self.observe(&content.clock);
        self.ensure_note(&id)?;
        let (kind, purged): (String, bool) =
            self.tx.query_row("SELECT kind, purged FROM notes WHERE id = ?", [&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if purged {
            return Ok(id);
        }
        let count = Count { words: content.words, chars: content.chars };
        let edited_at = content.edited_at;
        let theirs = Body {
            bytes: content.body.into_vec(),
            sealed: content.sealed,
            hash: content.hash,
            versions: content.versions,
            merged: content.merged,
            clock: content.clock,
        };
        let Some(mine) = body(&self.tx, &id)? else {
            self.accept(&id, &theirs, count, edited_at)?;
            self.mark(Entity::Content, &id)?;
            return Ok(id);
        };
        match mine.versions.compare(&theirs.versions) {
            Some(Ordering::Equal) => self.unmark(Entity::Content, &id)?,
            Some(Ordering::Greater) => {}
            Some(Ordering::Less) => {
                self.accept(&id, &theirs, count, edited_at)?;
                self.mark(Entity::Content, &id)?;
            }
            None => {
                out.check.insert(id.clone());
                self.reconcile(&id, &kind, mine, theirs, count, edited_at, out)?;
            }
        }
        Ok(id)
    }

    /// Replaces the content with a state from another device.
    fn accept(&self, id: &str, theirs: &Body, count: Count, edited_at: i64) -> Result<()> {
        self.store_body(id, theirs)?;
        self.put_count(id, count, edited_at)?;
        self.derive_from_content(id)?;
        self.changed_content(id, &theirs.hash);
        Ok(())
    }

    /// Two devices edited the note without knowing of each other.
    #[allow(clippy::too_many_arguments)]
    fn reconcile(
        &self,
        id: &str,
        kind: &str,
        mine: Body,
        theirs: Body,
        count: Count,
        edited_at: i64,
        out: &mut Applied,
    ) -> Result<()> {
        let mut versions = mine.versions.clone();
        versions.join(&theirs.versions);
        if mine.hash == theirs.hash {
            // Both arrived at the same text, usually by the same merge.
            let clock = mine.clock.clone().max(theirs.clock);
            self.store_body(id, &Body { versions, clock, merged: mine.merged && theirs.merged, ..mine })?;
            return self.mark(Entity::Content, id);
        }
        let i_am_newer = (&mine.clock, &mine.hash) > (&theirs.clock, &theirs.hash);
        // Two different merges of the same edits must not be merged again and
        // again. Between them the newer one simply wins.
        let mergeable = kind == "text" && !mine.sealed && !theirs.sealed && !(mine.merged && theirs.merged);
        if mergeable && let Some(base) = self.common_base(id, &mine.versions, &theirs.versions)? {
            let (my_doc, their_doc) = (decode(&mine.bytes)?, decode(&theirs.bytes)?);
            let (older, newer) = if i_am_newer { (&their_doc, &my_doc) } else { (&my_doc, &their_doc) };
            let result = merge(&base, older, newer);
            if result.conflicts > 0 {
                self.keep_loser(id, if i_am_newer { &theirs } else { &mine }, out)?;
            }
            // From here on the other device's version is what both sides share.
            self.tx.execute(
                "INSERT OR REPLACE INTO bases VALUES (?, ?, ?, ?)",
                params![id, theirs.bytes, theirs.versions.to_text(), now_ms()],
            )?;
            versions.bump(self.lib.device());
            let mine_at: i64 = self.tx.query_row("SELECT edited_at FROM notes WHERE id = ?", [id], |r| r.get(0))?;
            self.put_body(id, &result.doc, &versions, &self.stamp(), true, edited_at.max(mine_at))?;
            return self.mark_everywhere(Entity::Content, id);
        }
        self.keep_loser(id, if i_am_newer { &theirs } else { &mine }, out)?;
        if i_am_newer {
            self.store_body(id, &Body { versions, ..mine })?;
        } else {
            self.accept(id, &Body { versions, ..theirs }, count, edited_at)?;
        }
        self.mark(Entity::Content, id)
    }

    /// Saves the version that didn't win. Its id comes from what it is, so all
    /// devices that see the same clash save it once.
    fn keep_loser(&self, id: &str, loser: &Body, out: &mut Applied) -> Result<()> {
        out.conflicts.insert(id.to_owned());
        let versions = loser.versions.to_text();
        let name = &blake3::hash(format!("{id} {versions}").as_bytes()).to_hex()[..16];
        let words = if loser.sealed { 0 } else { huangnotes_doc::text::count_doc(&decode(&loser.bytes)?).words };
        self.tx.execute(
            "INSERT OR IGNORE INTO revisions (id, note_id, at, reason, title, words, body, sealed, versions, clock)
             SELECT ?1, id, ?2, ?3, title, ?4, ?5, ?6, ?7, ?8 FROM notes WHERE id = ?9",
            params![
                name,
                now_ms(),
                Reason::Conflict.name(),
                words,
                loser.bytes,
                loser.sealed,
                versions,
                loser.clock,
                id
            ],
        )?;
        self.changed_note(id);
        self.mark_everywhere(Entity::Revision, name)
    }

    fn apply_revision(&self, revision: RevisionState) -> Result<String> {
        let id = revision.id;
        let sql = "SELECT clock FROM revisions WHERE id = ?";
        if self.newer(Entity::Revision, &id, sql, &[&id], &revision.clock)? {
            let purged: Option<bool> = self
                .tx
                .prepare_cached("SELECT purged FROM notes WHERE id = ?")?
                .query_row([&revision.note], |r| r.get(0))
                .optional()?;
            if purged == Some(true) {
                return Ok(id);
            }
            self.tx
                .prepare_cached("INSERT OR REPLACE INTO revisions VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")?
                .execute(params![
                    id,
                    revision.note,
                    revision.at,
                    revision.reason,
                    revision.label,
                    revision.title,
                    revision.words,
                    &revision.body[..],
                    revision.sealed,
                    revision.versions,
                    revision.deleted,
                    revision.clock
                ])?;
            let owner = format!("revision {id}");
            self.tx.prepare_cached("DELETE FROM file_uses WHERE owner = ?")?.execute([&owner])?;
            if !revision.deleted && !revision.sealed {
                for hash in files("text", &decode(&revision.body)?) {
                    self.tx
                        .prepare_cached("INSERT OR IGNORE INTO file_uses VALUES (?, ?)")?
                        .execute([&hash, &owner])?;
                }
            }
        }
        Ok(id)
    }

    fn apply_relation(&self, relation: RelationState) -> Result<String> {
        let sql = "SELECT clock FROM relations WHERE id = ?";
        if self.newer(Entity::Relation, &relation.id, sql, &[&relation.id], &relation.clock)? {
            self.tx.execute(
                "INSERT OR REPLACE INTO relations VALUES (?, ?, ?, ?, ?, ?)",
                params![relation.id, relation.from, relation.to, relation.label, relation.deleted, relation.clock],
            )?;
            self.changed_note(&relation.from);
            self.changed_note(&relation.to);
        }
        Ok(relation.id)
    }

    fn apply_file(&self, file: FileState) -> Result<String> {
        if !crate::files::valid_hash(&file.hash) {
            return Err(Error::Damaged("A synced file has an invalid name.".into()));
        }
        let sql = "SELECT '' FROM files WHERE hash = ?";
        self.observe(&file.clock);
        if self.tx.prepare_cached(sql)?.exists([&file.hash])? {
            // Files never change, so any two records of one say the same.
            self.unmark(Entity::File, &file.hash)?;
        } else {
            self.tx.execute(
                "INSERT INTO files (hash, size, mime, name, width, height, animated, created_at, here, clock)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, ?)",
                params![
                    file.hash,
                    file.size,
                    file.mime,
                    file.name,
                    file.width,
                    file.height,
                    file.animated,
                    file.created_at,
                    file.clock
                ],
            )?;
            self.mark(Entity::File, &file.hash)?;
        }
        Ok(file.hash)
    }

    fn apply_writing(&self, day: WritingState) -> Result<String> {
        let key = format!("{}/{}/{}", day.day, day.device, day.book);
        let sql = "SELECT clock FROM writing WHERE day = ? AND device = ? AND book = ?";
        if self.newer(Entity::Writing, &key, sql, &[&day.day, &day.device, &day.book], &day.clock)? {
            self.tx.execute(
                "INSERT OR REPLACE INTO writing VALUES (?, ?, ?, ?, ?, ?)",
                params![day.day, day.device, day.book, day.added, day.removed, day.clock],
            )?;
        }
        Ok(key)
    }

    fn apply_setting(&self, setting: SettingState) -> Result<String> {
        let sql = "SELECT clock FROM settings WHERE key = ?";
        if setting.key == PROTECTION {
            self.keep_other_key(&setting)?;
        }
        if self.newer(Entity::Setting, &setting.key, sql, &[&setting.key], &setting.clock)? {
            self.put_setting(&setting.key, &setting.value, &setting.clock)?;
        }
        Ok(setting.key)
    }

    /// Two devices each chose a password before they met. Notes are encrypted
    /// with both keys, so the one that loses its setting moves to another.
    fn keep_other_key(&self, theirs: &SettingState) -> Result<()> {
        let mine: Option<(String, String)> = self
            .tx
            .query_row("SELECT value, clock FROM settings WHERE key = ?", [PROTECTION], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((mine, my_clock)) = mine else { return Ok(()) };
        let (a, b): (WrappedKey, WrappedKey) = (serde_json::from_str(&mine)?, serde_json::from_str(&theirs.value)?);
        if a.id != b.id {
            let (id, value, clock) =
                if my_clock > theirs.clock { (b.id, &theirs.value, &theirs.clock) } else { (a.id, &mine, &my_clock) };
            let name = spare_setting(&id);
            self.put_setting(&name, value, clock)?;
            self.mark_everywhere(Entity::Setting, &name)?;
        }
        Ok(())
    }
}
