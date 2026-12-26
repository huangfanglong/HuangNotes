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
use crate::content::{Body, UNKNOWN, body, decode, files_of_any_kind};
use crate::crypto::WrappedKey;
use crate::error::{Error, Result};
use crate::history::Reason;
use crate::ids::{Versions, now_ms};
use crate::library::{Entity, Place, Write};
use crate::notes::{branch_key, is_live, knew_place};
use crate::protect::{SETTING as PROTECTION, spare_setting};

/// When another device deletes a note for good, it clears the remote itself.
/// Should it not get that far, this one does it a day later.
pub(super) const LATER: i64 = 86_400_000;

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
    /// Of a purged note: the edits that the device knew of which did it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seen: Option<String>,
    /// Of a note in the trash or a purged one: the places that the device knew of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    places: Option<String>,
}

/// The note that a record says was deleted for good.
pub(super) fn ended(record: &Record) -> Option<String> {
    #[derive(Deserialize)]
    struct State {
        id: String,
        purged: bool,
    }
    let state = (record.0 == Entity::Note.name()).then(|| unpack::<State>(&record.1).ok())??;
    state.purged.then_some(state.id)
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
    /// The files an encrypted body shows, for devices that can't open it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    files: Option<Vec<String>>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    files: Option<Vec<String>>,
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

/// The files something encrypted shows, unless this device doesn't know them.
fn shown(db: &Connection, sealed: bool, owner: &str) -> Result<Option<Vec<String>>> {
    if !sealed {
        return Ok(None);
    }
    let files: Vec<String> = db
        .prepare_cached("SELECT hash FROM file_uses WHERE owner = ?")?
        .query_map([owner], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(if files.iter().any(|f| f == UNKNOWN) { None } else { Some(files) })
}

/// Reads the present state of one thing. `None` if it no longer exists here.
pub(super) fn load(db: &Connection, entity: Entity, key: &str) -> Result<Option<Record>> {
    let bytes = match entity {
        Entity::Note => db
            .prepare_cached(
                "SELECT kind, created_at, title, sealed_title, title_clock, meta, meta_clocks, protected,
                   trashed_at, trash_root, trash_parent, purged, state_clock, seen, places FROM notes WHERE id = ?",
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
                    seen: r.get(13)?,
                    places: r.get(14)?,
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
                    files: shown(db, b.sealed, key)?,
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
                    files: None,
                })
            })
            .optional()?
            .map(|mut s| {
                s.files = shown(db, s.sealed && !s.deleted, &format!("revision {key}"))?;
                pack(&s)
            }),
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

/// What a record that was just read tells about the pack it stood in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Worth {
    /// It brought the state this device now has.
    New,
    /// This device had the very same state, and so had the remote.
    Same,
    /// This device has a newer state.
    Old,
    /// The state here is now made from this one and another. It goes to the
    /// remote as well, where it takes the place of both.
    Joined,
}

/// What applying records led to.
#[derive(Default)]
pub(super) struct Applied {
    /// Notes whose place in the tree has to be checked.
    pub check: BTreeSet<String>,
    /// Notes where two devices changed the same words.
    pub conflicts: BTreeSet<String>,
    /// New notes with what was written into notes that another device deleted.
    pub rescued: BTreeSet<String>,
    /// Texts that are to be brought together with the ones here at the end.
    pub rivals: Vec<Rival>,
}

/// A text that was changed apart from the one here.
pub(super) struct Rival {
    /// The pack it stands in.
    pub pack: i64,
    pub record: Record,
    /// The number of edits in it. One that contains another has more.
    pub edits: u64,
}

impl Write<'_> {
    /// The number of edits in a text, if it was changed apart from the one here.
    pub(super) fn edits_apart(&self, record: &Record) -> Result<Option<u64>> {
        #[derive(Deserialize)]
        struct State {
            note: String,
            versions: Versions,
        }
        if record.0 != Entity::Content.name() {
            return Ok(None);
        }
        let theirs: State = unpack(&record.1)?;
        let mine: Option<String> = self
            .tx
            .prepare_cached("SELECT versions FROM contents WHERE note_id = ?")?
            .query_row([&theirs.note], |r| r.get(0))
            .optional()?;
        let apart = mine.is_some_and(|mine| Versions::parse(&mine).compare(&theirs.versions).is_none());
        Ok(apart.then(|| theirs.versions.total()))
    }

    /// Sorts records of notes that were deleted for good, so that each comes before
    /// those inside it here. One that is kept takes along what is inside.
    pub(super) fn outermost_first<'r>(&self, ends: Vec<(String, &'r Record)>) -> Result<Vec<&'r Record>> {
        let mut depth = self.tx.prepare_cached(
            "WITH RECURSIVE up(id, depth) AS (
               SELECT ?, 0 UNION
               SELECT b.parent_id, depth + 1 FROM up JOIN branches b ON b.note_id = up.id
               WHERE b.deleted = 0 AND depth < 100)
             SELECT MAX(depth) FROM up",
        )?;
        let mut sorted: Vec<(i64, &Record)> = Vec::with_capacity(ends.len());
        for (id, record) in ends {
            sorted.push((depth.query_row([id], |r| r.get(0))?, record));
        }
        sorted.sort_by_key(|(depth, _)| *depth);
        Ok(sorted.into_iter().map(|(_, record)| record).collect())
    }

    /// Merges one record into the library. Returns its key and what it is worth.
    pub(super) fn apply(&self, record: &Record, out: &mut Applied) -> Result<Option<(Entity, String, Worth)>> {
        let Some(entity) = Entity::parse(&record.0) else { return Ok(None) };
        let bytes = &record.1;
        let (key, worth) = match entity {
            Entity::Note => self.apply_note(unpack(bytes)?, out)?,
            Entity::Branch => self.apply_branch(unpack(bytes)?, out)?,
            Entity::Content => self.apply_content(unpack(bytes)?, out)?,
            Entity::Revision => self.apply_revision(unpack(bytes)?)?,
            Entity::Relation => self.apply_relation(unpack(bytes)?)?,
            Entity::File => self.apply_file(unpack(bytes)?)?,
            Entity::Writing => self.apply_writing(unpack(bytes)?)?,
            Entity::Setting => self.apply_setting(unpack(bytes)?)?,
        };
        Ok(Some((entity, key, worth)))
    }

    fn observe(&self, clock: &str) {
        self.lib.0.clock.observe(clock);
    }

    /// The remote has just shown that it holds this very state.
    fn unmark(&self, entity: Entity, key: &str) -> Result<Worth> {
        let waiting = self
            .tx
            .prepare_cached("DELETE FROM dirty WHERE remote = ? AND entity = ? AND key = ?")?
            .execute(params![self.remote, entity.name(), key])?;
        // As long as it was waiting, no other pack there held it.
        Ok(if waiting > 0 { Worth::New } else { Worth::Same })
    }

    /// Whether a record with this clock has to be stored, and what it is worth.
    fn newer(&self, entity: Entity, key: &str, sql: &str, args: &[&str], clock: &str) -> Result<(bool, Worth)> {
        self.observe(clock);
        let known: Option<String> =
            self.tx.prepare_cached(sql)?.query_row(rusqlite::params_from_iter(args), |r| r.get(0)).optional()?;
        match known.as_deref().map(|k| clock.cmp(k)) {
            None | Some(Ordering::Greater) => {
                self.mark(entity, key)?;
                Ok((true, Worth::New))
            }
            Some(Ordering::Equal) => Ok((false, self.unmark(entity, key)?)),
            Some(Ordering::Less) => Ok((false, Worth::Old)),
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

    fn apply_note(&self, note: NoteState, out: &mut Applied) -> Result<(String, Worth)> {
        let id = note.id.clone();
        if id == ROOT {
            return Ok((id, Worth::Old));
        }
        self.ensure_note(&id)?;
        for clock in [&note.title_clock, &note.state_clock] {
            self.observe(clock);
        }
        let (title_clock, state_clock, meta, clocks, purged): (String, String, String, String, bool) = self
            .tx
            .prepare_cached("SELECT title_clock, state_clock, meta, meta_clocks, purged FROM notes WHERE id = ?")?
            .query_row([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        // Whatever else happened to it, a note that was deleted for good stays so,
        // and its stamp keeps telling what that was decided on.
        let (here, there) = ((purged, state_clock.as_str()), (note.purged, note.state_clock.as_str()));
        let gone = note.purged || purged;
        if note.purged && !purged {
            self.rescue(&id, &state_clock, &note, out)?;
        }
        let mut changed = false;
        let mut same = title_clock == note.title_clock && here == there;
        // Whether anything here is newer than in the record.
        let mut ahead = title_clock > note.title_clock || here > there;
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
        if there > here {
            self.tx.execute(
                "UPDATE notes SET protected = ?, trashed_at = ?, trash_root = ?, trash_parent = ?, places = ?, purged = ?,
                   seen = COALESCE(?, seen), state_clock = ? WHERE id = ?",
                params![
                    note.protected,
                    note.trashed_at,
                    note.trash_root,
                    note.trash_parent,
                    note.places,
                    note.purged,
                    note.seen,
                    note.state_clock,
                    id
                ],
            )?;
            out.check.insert(id.clone());
            changed = true;
        }
        if gone {
            if changed {
                // Notes inside it that are still here need another place.
                let inside: Vec<String> = self
                    .tx
                    .prepare_cached("SELECT note_id FROM branches WHERE parent_id = ? AND deleted = 0")?
                    .query_map([&id], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                out.check.extend(inside);
                // Again if it was gone before, for a late record may have
                // brought back its title.
                self.erase(&id, now_ms() + LATER)?;
            }
        } else {
            let (mine, theirs): (Map<String, Value>, Map<String, Value>) =
                (serde_json::from_str(&meta)?, serde_json::from_str(&note.meta)?);
            let (mut meta, mut meta_clocks) = (mine, serde_json::from_str::<Map<String, Value>>(&clocks)?);
            let their_clocks: Map<String, Value> = serde_json::from_str(&note.meta_clocks)?;
            same &= meta_clocks == their_clocks;
            ahead |= meta_clocks.iter().any(|(name, mine)| {
                mine.as_str().unwrap_or("") > their_clocks.get(name).and_then(Value::as_str).unwrap_or("")
            });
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
            if !gone {
                self.index(&id)?;
            }
            self.changed_note(&id);
        }
        let worth = match (changed, ahead) {
            (true, true) => {
                self.mark_everywhere(Entity::Note, &id)?;
                Worth::Joined
            }
            (true, false) => {
                self.mark(Entity::Note, &id)?;
                Worth::New
            }
            (false, _) if same => self.unmark(Entity::Note, &id)?,
            (false, _) => Worth::Old,
        };
        Ok((id, worth))
    }

    /// Another device deletes a note for good. If it never saw some of the text, or
    /// if the note was taken out of the trash or moved here without its knowing,
    /// the note lives on as a new one. Outside the trash that takes over its places
    /// and what is inside.
    fn rescue(&self, id: &str, clock: &str, end: &NoteState, out: &mut Applied) -> Result<()> {
        let Some(text) = body(&self.tx, id)? else { return Ok(()) };
        let unseen = match &end.seen {
            Some(seen) => !Versions::parse(seen).contains(&text.versions),
            None => text.clock > end.state_clock,
        };
        let (live, trash_parent): (bool, Option<String>) =
            self.tx.query_row("SELECT trashed_at IS NULL, trash_parent FROM notes WHERE id = ?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        // Another note, the position and the stamp.
        let branches = |sql: &str| -> Result<Vec<(String, String, String)>> {
            let mut query = self.tx.prepare_cached(sql)?;
            Ok(query.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?)
        };
        let mut places = branches("SELECT parent_id, pos, clock FROM branches WHERE note_id = ? AND deleted = 0")?;
        let mut inside = branches("SELECT note_id, pos, clock FROM branches WHERE parent_id = ? AND deleted = 0")?;
        // The same stamp comes from an older version that had merged both states.
        let taken_out = (live && clock >= end.state_clock.as_str()).then(|| clock.to_owned());
        let moved = places
            .iter()
            .filter(|(parent, _, clock)| !knew_place(end.places.as_deref(), parent, clock))
            .filter(|(parent, _, _)| is_live(&self.tx, parent).unwrap_or(false))
            .map(|(_, _, clock)| clock.clone())
            .max();
        if !live && moved.is_none() {
            (places, inside) = (Vec::new(), Vec::new());
        }
        let since = taken_out.or(moved);
        if !unseen && since.is_none() {
            return Ok(());
        }
        // The name comes from what it is and what was done with it, so that all
        // devices that know the same save it once.
        let what = format!("{id} {}{}", text.versions.to_text(), since.unwrap_or_default());
        let copy = &blake3::hash(what.as_bytes()).to_hex()[..16];
        if self.tx.prepare_cached("SELECT 1 FROM notes WHERE id = ?")?.exists([copy])? {
            return Ok(());
        }
        self.copy(id, copy).map_err(|e| match e {
            // It is encrypted under its name. To change that takes the password.
            Error::Locked => Error::invalid(
                "Another device deleted a protected note for good that you still use here. Unlock your protected notes, so that it can be kept.",
            ),
            other => other,
        })?;
        self.mark_everywhere(Entity::Note, copy)?;
        self.mark_everywhere(Entity::Content, copy)?;
        let put = |parent: &str, note: &str, pos: &str| -> Result<()> {
            self.put_branch(parent, note, pos)?;
            self.mark_everywhere(Entity::Branch, &branch_key(parent, note))
        };
        for (parent, pos, _) in &places {
            put(parent, copy, pos)?;
        }
        for (child, pos, _) in &inside {
            put(copy, child, pos)?;
        }
        if places.is_empty() {
            let home = trash_parent.filter(|parent| is_live(&self.tx, parent).unwrap_or(false));
            let home = home.unwrap_or_else(|| ROOT.into());
            self.place(copy, &home, &Place::Last)?;
            self.mark_everywhere(Entity::Branch, &branch_key(&home, copy))?;
        }
        out.check.insert(copy.to_owned());
        out.rescued.insert(copy.to_owned());
        Ok(())
    }

    fn is_purged(&self, id: &str) -> Result<bool> {
        Ok(self.tx.prepare_cached("SELECT 1 FROM notes WHERE id = ? AND purged = 1")?.exists([id])?)
    }

    fn apply_branch(&self, branch: BranchState, out: &mut Applied) -> Result<(String, Worth)> {
        let key = branch_key(&branch.parent, &branch.note);
        if self.is_purged(&branch.note)? {
            self.observe(&branch.clock);
            return Ok((key, Worth::Old));
        }
        let sql = "SELECT clock FROM branches WHERE parent_id = ? AND note_id = ?";
        let (store, worth) = self.newer(Entity::Branch, &key, sql, &[&branch.parent, &branch.note], &branch.clock)?;
        if store {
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
        Ok((key, worth))
    }

    fn apply_content(&self, content: ContentState, out: &mut Applied) -> Result<(String, Worth)> {
        let id = content.note.clone();
        self.observe(&content.clock);
        self.ensure_note(&id)?;
        let (kind, purged): (String, bool) =
            self.tx.query_row("SELECT kind, purged FROM notes WHERE id = ?", [&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if purged {
            return Ok((id, Worth::Old));
        }
        let files = content.files;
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
            self.learn_uses(&id, files)?;
            self.mark(Entity::Content, &id)?;
            return Ok((id, Worth::New));
        };
        let order = match mine.versions.compare(&theirs.versions) {
            // Two devices brought the same edits together in different ways. All
            // choose the same: what was merged rather than one of the sides, and
            // where more was kept.
            Some(Ordering::Equal) if mine.hash != theirs.hash => {
                let chars = self.tx.query_row("SELECT chars FROM notes WHERE id = ?", [&id], |r| r.get(0))?;
                Some((mine.merged, chars, &mine.hash).cmp(&(theirs.merged, count.chars, &theirs.hash)))
            }
            order => order,
        };
        let worth = match order {
            Some(Ordering::Equal) => self.unmark(Entity::Content, &id)?,
            Some(Ordering::Greater) => Worth::Old,
            Some(Ordering::Less) => {
                self.accept(&id, &theirs, count, edited_at)?;
                self.mark(Entity::Content, &id)?;
                Worth::New
            }
            None => {
                out.check.insert(id.clone());
                self.reconcile(&id, &kind, mine, theirs, count, edited_at, out)?;
                self.mark_everywhere(Entity::Content, &id)?;
                Worth::Joined
            }
        };
        if matches!(worth, Worth::New | Worth::Joined) {
            self.learn_uses(&id, files)?;
        }
        Ok((id, worth))
    }

    /// What a body from another device shows, if it can't be opened here now.
    fn learn_uses(&self, owner: &str, files: Option<Vec<String>>) -> Result<()> {
        let unknown: bool = self
            .tx
            .prepare_cached("SELECT EXISTS(SELECT 1 FROM file_uses WHERE owner = ? AND hash = ?)")?
            .query_row([owner, UNKNOWN], |r| r.get(0))?;
        if let (true, Some(files)) = (unknown, files) {
            self.put_file_uses(owner, &files)?;
            self.derive_file_uses(owner)?;
        }
        Ok(())
    }

    /// Replaces the content with a state from another device.
    fn accept(&self, id: &str, theirs: &Body, count: Count, edited_at: i64) -> Result<()> {
        self.store_body(id, theirs)?;
        self.put_count(id, count, edited_at)?;
        self.derive_from_content(id)?;
        self.changed_content(id, &theirs.hash);
        Ok(())
    }

    /// Two devices edited the note without knowing of each other. Bringing that
    /// together is no edit of its own. So the result only counts the edits of both
    /// and has the stamp of the last one. Made from old versions, it is contained in
    /// what others have made of them since, and gives way.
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
        let clock = mine.clock.clone().max(theirs.clock.clone());
        if mine.hash == theirs.hash {
            return self.store_body(id, &Body { versions, clock, merged: mine.merged && theirs.merged, ..mine });
        }
        let i_am_newer = (&mine.clock, &mine.hash) > (&theirs.clock, &theirs.hash);
        let mergeable = kind == "text" && !mine.sealed && !theirs.sealed;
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
            let mine_at: i64 = self.tx.query_row("SELECT edited_at FROM notes WHERE id = ?", [id], |r| r.get(0))?;
            return self.put_body(id, &result.doc, &versions, &clock, true, edited_at.max(mine_at));
        }
        self.keep_loser(id, if i_am_newer { &theirs } else { &mine }, out)?;
        if i_am_newer {
            self.store_body(id, &Body { versions, merged: false, ..mine })
        } else {
            self.accept(id, &Body { versions, merged: false, ..theirs }, count, edited_at)
        }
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

    fn apply_revision(&self, revision: RevisionState) -> Result<(String, Worth)> {
        let id = revision.id;
        if self.is_purged(&revision.note)? {
            self.observe(&revision.clock);
            return Ok((id, Worth::Old));
        }
        let sql = "SELECT clock FROM revisions WHERE id = ?";
        let (store, worth) = self.newer(Entity::Revision, &id, sql, &[&id], &revision.clock)?;
        if store {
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
            let shown = match (revision.deleted, revision.sealed) {
                (true, _) => Vec::new(),
                (false, true) => revision.files.unwrap_or_else(|| vec![UNKNOWN.into()]),
                // The note it belongs to, and with it the kind, may not be here yet.
                (false, false) => files_of_any_kind(&decode(&revision.body)?),
            };
            self.put_file_uses(&format!("revision {id}"), &shown)?;
        }
        Ok((id, worth))
    }

    fn apply_relation(&self, relation: RelationState) -> Result<(String, Worth)> {
        if self.is_purged(&relation.from)? || self.is_purged(&relation.to)? {
            self.observe(&relation.clock);
            return Ok((relation.id, Worth::Old));
        }
        let sql = "SELECT clock FROM relations WHERE id = ?";
        let (store, worth) = self.newer(Entity::Relation, &relation.id, sql, &[&relation.id], &relation.clock)?;
        if store {
            self.tx.execute(
                "INSERT OR REPLACE INTO relations VALUES (?, ?, ?, ?, ?, ?)",
                params![relation.id, relation.from, relation.to, relation.label, relation.deleted, relation.clock],
            )?;
            self.changed_note(&relation.from);
            self.changed_note(&relation.to);
        }
        Ok((relation.id, worth))
    }

    fn apply_file(&self, file: FileState) -> Result<(String, Worth)> {
        if !crate::files::valid_hash(&file.hash) {
            return Err(Error::Damaged("A synced file has an invalid name.".into()));
        }
        let sql = "SELECT '' FROM files WHERE hash = ?";
        self.observe(&file.clock);
        if self.tx.prepare_cached(sql)?.exists([&file.hash])? {
            // Files never change, so any two records of one say the same.
            let worth = self.unmark(Entity::File, &file.hash)?;
            Ok((file.hash, worth))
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
            Ok((file.hash, Worth::New))
        }
    }

    fn apply_writing(&self, day: WritingState) -> Result<(String, Worth)> {
        let key = format!("{}/{}/{}", day.day, day.device, day.book);
        let sql = "SELECT clock FROM writing WHERE day = ? AND device = ? AND book = ?";
        let (store, worth) = self.newer(Entity::Writing, &key, sql, &[&day.day, &day.device, &day.book], &day.clock)?;
        if store {
            self.tx.execute(
                "INSERT OR REPLACE INTO writing VALUES (?, ?, ?, ?, ?, ?)",
                params![day.day, day.device, day.book, day.added, day.removed, day.clock],
            )?;
        }
        Ok((key, worth))
    }

    fn apply_setting(&self, setting: SettingState) -> Result<(String, Worth)> {
        let sql = "SELECT clock FROM settings WHERE key = ?";
        if setting.key == PROTECTION {
            self.keep_other_key(&setting)?;
        }
        let (store, worth) = self.newer(Entity::Setting, &setting.key, sql, &[&setting.key], &setting.clock)?;
        if store {
            self.put_setting(&setting.key, &setting.value, &setting.clock)?;
        }
        Ok((setting.key, worth))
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

/// The title, properties and words in a record.
#[cfg(test)]
pub(super) fn words(record: &Record) -> String {
    let text = |sealed: bool, body: &[u8]| {
        if sealed || body.is_empty() { String::new() } else { huangnotes_doc::text::plain(&decode(body).unwrap()) }
    };
    match Entity::parse(&record.0) {
        Some(Entity::Note) => {
            let note: NoteState = unpack(&record.1).unwrap();
            format!("{} {}", note.title, note.meta)
        }
        Some(Entity::Content) => {
            let content: ContentState = unpack(&record.1).unwrap();
            text(content.sealed, &content.body)
        }
        Some(Entity::Revision) => {
            let revision: RevisionState = unpack(&record.1).unwrap();
            format!("{} {}", revision.title, text(revision.sealed, &revision.body))
        }
        _ => String::new(),
    }
}
