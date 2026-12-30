//! Notes and the tree they form. A note can have several places in the tree;
//! each place is a branch.

use std::collections::{HashMap, HashSet, VecDeque};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ROOT;
use crate::crypto::Keyring;
use crate::error::{Error, Result};
use crate::ids::{new_id, now_ms};
use crate::library::{Entity, Library, Place, Write, exists};
use crate::{order, trash};

/// A line in the tree.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub parent: String,
    pub title: String,
    pub kind: String,
    pub has_children: bool,
    /// How many places the note has.
    pub places: u32,
    pub protected: bool,
    /// Protected, and the title can't be shown now.
    pub locked: bool,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub status: Option<String>,
    /// Kept out of the manuscript, together with everything inside.
    pub outside: bool,
    pub words: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crumb {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub has_children: bool,
    pub icon: Option<String>,
    pub color: Option<String>,
    /// Kept out of the manuscript, which goes for everything below it.
    pub outside: bool,
    /// How texts inside this note are set, if it decides that for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Value>,
    /// The language that a book is written in, if it says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub meta: Value,
    pub created_at: i64,
    pub edited_at: i64,
    pub words: u32,
    pub chars: u32,
    pub protected: bool,
    pub locked: bool,
    pub trashed: bool,
    /// When it leaves the trash by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goes_at: Option<i64>,
    /// For each place, the notes above it from the top down.
    pub places: Vec<Vec<Crumb>>,
    pub content: Option<Value>,
    /// Names this version of the content when saving.
    pub hash: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewNote {
    pub parent: String,
    pub place: Place,
    pub kind: String,
    pub title: String,
    pub meta: Map<String, Value>,
    pub content: Option<Value>,
    /// Encrypted from the start, so that nothing of it is ever stored readable.
    pub protected: bool,
}

/// What `remove` did.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    /// The note had no other place, so it went to the trash.
    pub trashed: bool,
    /// Notes that went with it.
    pub inside: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trashed {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub locked: bool,
    pub trashed_at: i64,
    /// When it is deleted for good.
    pub goes_at: i64,
    pub inside: u32,
    pub words: u32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RowMeta {
    icon: Option<String>,
    color: Option<String>,
    status: Option<String>,
    include: Option<bool>,
    look: Option<Value>,
    language: Option<String>,
}

const LIVE: &str = "n.trashed_at IS NULL AND n.purged = 0";
const HAS_CHILDREN: &str = "EXISTS(SELECT 1 FROM branches c JOIN notes k ON k.id = c.note_id
     WHERE c.parent_id = n.id AND c.deleted = 0 AND k.trashed_at IS NULL AND k.purged = 0)";

/// The title to show, and whether it is hidden.
pub(crate) fn open_title(key: Option<&Keyring>, id: &str, title: String, sealed: Option<Vec<u8>>) -> (String, bool) {
    let Some(sealed) = sealed else { return (title, false) };
    match key.and_then(|k| k.open(&format!("title {id}"), &sealed)) {
        Some(plain) => (String::from_utf8_lossy(&plain).into_owned(), false),
        None => (String::new(), true),
    }
}

pub(crate) fn children(db: &Connection, key: Option<&Keyring>, parent: &str) -> Result<Vec<Row>> {
    let mut query = db.prepare_cached(&format!(
        "SELECT n.id, n.title, n.kind, n.meta, n.words, n.protected, n.sealed_title, {HAS_CHILDREN},
           (SELECT COUNT(*) FROM branches p JOIN notes q ON q.id = p.parent_id
            WHERE p.note_id = n.id AND p.deleted = 0 AND q.trashed_at IS NULL)
         FROM branches b JOIN notes n ON n.id = b.note_id
         WHERE b.parent_id = ? AND b.deleted = 0 AND {LIVE}
         ORDER BY b.pos, b.note_id"
    ))?;
    let rows = query.query_map([parent], |r| {
        let id: String = r.get(0)?;
        let (title, locked) = open_title(key, &id, r.get(1)?, r.get(6)?);
        let meta: RowMeta = serde_json::from_str(r.get_ref(3)?.as_str()?).unwrap_or_default();
        Ok(Row {
            parent: parent.to_owned(),
            title,
            kind: r.get(2)?,
            words: r.get(4)?,
            protected: r.get(5)?,
            has_children: r.get(7)?,
            places: r.get(8)?,
            locked,
            icon: meta.icon,
            color: meta.color,
            status: meta.status,
            outside: meta.include == Some(false),
            id,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The first live parent, which is the one breadcrumbs show.
pub(crate) fn first_parent(db: &Connection, id: &str) -> Result<Option<String>> {
    Ok(db
        .prepare_cached(&format!(
            "SELECT b.parent_id FROM branches b JOIN notes n ON n.id = b.parent_id
             WHERE b.note_id = ? AND b.deleted = 0 AND {LIVE} ORDER BY b.clock LIMIT 1"
        ))?
        .query_row([id], |r| r.get(0))
        .optional()?)
}

fn crumb(db: &Connection, key: Option<&Keyring>, id: &str) -> Result<Crumb> {
    let mut query = db.prepare_cached(&format!(
        "SELECT n.title, n.sealed_title, n.kind, n.meta, {HAS_CHILDREN} FROM notes n WHERE n.id = ?"
    ))?;
    Ok(query.query_row([id], |r| {
        let meta: RowMeta = serde_json::from_str(r.get_ref(3)?.as_str()?).unwrap_or_default();
        let (title, _) = open_title(key, id, r.get(0)?, r.get(1)?);
        let kind: String = r.get(2)?;
        Ok(Crumb {
            id: id.to_owned(),
            title,
            has_children: r.get(4)?,
            icon: meta.icon,
            color: meta.color,
            outside: meta.include == Some(false),
            look: meta.look.filter(|look| goes_inside(&kind, look)),
            language: meta.language,
            kind,
        })
    })?)
}

/// Whether the text settings of a note are for the notes inside it as well. A
/// book has no text but theirs; any other note says so.
pub(crate) fn goes_inside(kind: &str, look: &Value) -> bool {
    kind == "book" || look.get("inside") == Some(&Value::Bool(true))
}

/// From just below the root down to `id` itself. Empty for the root.
pub(crate) fn path(db: &Connection, key: Option<&Keyring>, id: &str) -> Result<Vec<Crumb>> {
    let mut out = VecDeque::new();
    let mut at = id.to_owned();
    while at != ROOT && out.len() < 200 {
        out.push_front(crumb(db, key, &at)?);
        match first_parent(db, &at)? {
            Some(parent) => at = parent,
            None => break,
        }
    }
    Ok(out.into())
}

/// Whether `id` is `above` or somewhere inside it.
pub(crate) fn is_within(db: &Connection, id: &str, above: &str) -> Result<bool> {
    Ok(db
        .prepare_cached(
            "WITH RECURSIVE up(id) AS (
               SELECT ?1 UNION
               SELECT b.parent_id FROM branches b JOIN up ON b.note_id = up.id WHERE b.deleted = 0)
             SELECT 1 FROM up WHERE id = ?2",
        )?
        .exists([id, above])?)
}

/// `id` and every live note inside it. Each note comes once.
pub(crate) fn subtree(db: &Connection, id: &str) -> Result<Vec<String>> {
    let mut query = db.prepare_cached(&format!(
        "WITH RECURSIVE down(id) AS (
           SELECT ?1 UNION
           SELECT b.note_id FROM branches b JOIN down ON b.parent_id = down.id
             JOIN notes n ON n.id = b.note_id WHERE b.deleted = 0 AND {LIVE})
         SELECT id FROM down"
    ))?;
    Ok(query.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?)
}

impl Library {
    pub(crate) fn key(&self) -> Option<Keyring> {
        self.0.protection.read().clone()
    }

    pub fn children(&self, parent: &str) -> Result<Vec<Row>> {
        children(&*self.read()?, self.key().as_ref(), parent)
    }

    /// The children of several notes at once, for showing a tree that is
    /// already unfolded.
    pub fn children_of(&self, parents: &[String]) -> Result<HashMap<String, Vec<Row>>> {
        let (db, key) = (self.read()?, self.key());
        parents.iter().map(|p| Ok((p.clone(), children(&db, key.as_ref(), p)?))).collect()
    }

    pub fn note(&self, id: &str) -> Result<Note> {
        let (db, key) = (self.read()?, self.key());
        let key = key.as_ref();
        let mut note = db
            .prepare_cached(
                "SELECT kind, title, sealed_title, meta, created_at, edited_at, words, chars, protected, trashed_at,
                   state_clock FROM notes WHERE id = ? AND purged = 0",
            )?
            .query_row([id], |r| {
                let (title, locked) = open_title(key, id, r.get(1)?, r.get(2)?);
                let (trashed_at, stamp): (Option<i64>, String) = (r.get(9)?, r.get(10)?);
                Ok(Note {
                    id: id.to_owned(),
                    kind: r.get(0)?,
                    title,
                    meta: serde_json::from_str(r.get_ref(3)?.as_str()?).unwrap_or_default(),
                    created_at: r.get(4)?,
                    edited_at: r.get(5)?,
                    words: r.get(6)?,
                    chars: r.get(7)?,
                    protected: r.get(8)?,
                    locked,
                    trashed: trashed_at.is_some(),
                    goes_at: trashed_at.map(|at| trash::goes_at(at, &stamp)),
                    places: Vec::new(),
                    content: None,
                    hash: None,
                })
            })
            .optional()?
            .ok_or(Error::NoSuchNote)?;
        let parents: Vec<String> = db
            .prepare_cached(&format!(
                "SELECT b.parent_id FROM branches b JOIN notes n ON n.id = b.parent_id
                 WHERE b.note_id = ? AND b.deleted = 0 AND {LIVE} ORDER BY b.clock"
            ))?
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for parent in parents {
            note.places.push(path(&db, key, &parent)?);
        }
        match self.load(&db, id) {
            Ok(Some((content, hash))) => {
                note.content = Some((*content).clone());
                note.hash = Some(hash);
            }
            Ok(None) => {}
            Err(Error::Locked) => note.locked = true,
            Err(e) => return Err(e),
        }
        Ok(note)
    }

    pub fn create(&self, new: NewNote) -> Result<String> {
        self.write(|w| w.create(new))
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        self.write(|w| {
            exists(&w.tx, id)?;
            w.set_title(id, title)
        })
    }

    /// Sets properties. A null removes one.
    pub fn set_meta(&self, id: &str, changes: &Map<String, Value>) -> Result<()> {
        self.write(|w| {
            exists(&w.tx, id)?;
            w.set_meta(id, changes)
        })
    }

    /// Gives a note another place.
    pub fn place(&self, id: &str, parent: &str, place: &Place) -> Result<()> {
        self.write(|w| {
            exists(&w.tx, id)?;
            w.place(id, parent, place)
        })
    }

    /// Moves a note from one place to another, or within its place.
    pub fn move_note(&self, id: &str, from: &str, to: &str, place: &Place) -> Result<()> {
        self.write(|w| {
            exists(&w.tx, id)?;
            w.place(id, to, place)?;
            if from != to { w.unplace(id, from) } else { Ok(()) }
        })
    }

    /// Takes a note out of one place. Its last place gone, it goes to the trash
    /// together with everything that has no place elsewhere.
    pub fn remove(&self, id: &str, parent: &str) -> Result<Removed> {
        self.write(|w| {
            exists(&w.tx, id)?;
            if id == ROOT {
                return Err(Error::invalid("The library itself can't be removed."));
            }
            w.unplace(id, parent)?;
            if first_parent(&w.tx, id)?.is_some() {
                return Ok(Removed { trashed: false, inside: 0 });
            }
            Ok(Removed { trashed: true, inside: w.trash(id, parent)? })
        })
    }

    pub fn trash(&self) -> Result<Vec<Trashed>> {
        let (db, key) = (self.read()?, self.key());
        let mut query = db.prepare_cached(
            "SELECT n.id, n.title, n.sealed_title, n.kind, n.trashed_at, n.state_clock,
               (SELECT COUNT(*) FROM notes i WHERE i.trash_root = n.id AND i.trashed_at IS NOT NULL AND i.purged = 0) - 1,
               (SELECT SUM(words) FROM notes i WHERE i.trash_root = n.id AND i.trashed_at IS NOT NULL AND i.purged = 0)
             FROM notes n WHERE n.trashed_at IS NOT NULL AND n.purged = 0 AND n.trash_root = n.id
             ORDER BY n.trashed_at DESC",
        )?;
        let rows = query.query_map([], |r| {
            let id: String = r.get(0)?;
            let (title, locked) = open_title(key.as_ref(), &id, r.get(1)?, r.get(2)?);
            let (trashed_at, stamp): (i64, String) = (r.get(4)?, r.get(5)?);
            Ok(Trashed {
                title,
                locked,
                kind: r.get(3)?,
                trashed_at: trash::since(trashed_at, &stamp, now_ms()),
                goes_at: trash::goes_at(trashed_at, &stamp),
                inside: r.get(6)?,
                words: r.get(7)?,
                id,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Takes a note back out of the trash, with what went there along with it and
    /// everything inside it.
    pub fn restore(&self, id: &str) -> Result<()> {
        self.write(|w| w.restore(id))
    }

    /// Deletes a note in the trash for good, on every device.
    pub fn purge(&self, id: &str) -> Result<()> {
        self.write(|w| w.purge(&trash_group(&w.tx, id)?))
    }

    pub fn empty_trash(&self) -> Result<()> {
        self.write(|w| {
            let all: Vec<String> =
                w.tx.prepare("SELECT id FROM notes WHERE trashed_at IS NOT NULL AND purged = 0")?
                    .query_map([], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
            w.purge(&all)
        })
    }

    /// Copies a note and everything inside it.
    pub fn duplicate(&self, id: &str, parent: &str) -> Result<String> {
        self.write(|w| {
            exists(&w.tx, id)?;
            let all = subtree(&w.tx, id)?;
            let fresh: HashMap<&str, String> = all.iter().map(|n| (n.as_str(), new_id())).collect();
            for old in &all {
                w.copy(old, &fresh[old.as_str()])?;
            }
            let mut branches = w.tx.prepare("SELECT note_id, pos FROM branches WHERE parent_id = ? AND deleted = 0")?;
            for old in &all {
                let inside: Vec<(String, String)> =
                    branches.query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
                for (child, pos) in inside {
                    if let Some(copy) = fresh.get(child.as_str()) {
                        w.put_branch(&fresh[old.as_str()], copy, &pos)?;
                    }
                }
            }
            let copy = fresh[id].clone();
            w.place(&copy, parent, &Place::After(id.into()))?;
            Ok(copy)
        })
    }
}

pub(crate) fn trash_group(db: &Connection, root: &str) -> Result<Vec<String>> {
    Ok(db
        .prepare_cached("SELECT id FROM notes WHERE trash_root = ? AND trashed_at IS NOT NULL AND purged = 0")?
        .query_map([root], |r| r.get(0))?
        .collect::<Result<_, _>>()?)
}

impl Write<'_> {
    pub fn create(&self, new: NewNote) -> Result<String> {
        let parent = if new.parent.is_empty() { ROOT } else { &new.parent };
        exists(&self.tx, parent)?;
        let id = new_id();
        let kind = if new.kind.is_empty() { "text" } else { &new.kind };
        if new.protected {
            self.insert_note(&id, kind, "", now_ms())?;
            self.protect(&id, true)?;
            self.set_title(&id, &new.title)?;
        } else {
            self.insert_note(&id, kind, new.title.trim(), now_ms())?;
        }
        if !new.meta.is_empty() {
            self.set_meta(&id, &new.meta)?;
        }
        let content = match new.content {
            Some(content) => content,
            None if kind == "text" => huangnotes_doc::empty(),
            None => Value::Object(Map::new()),
        };
        self.put_content(&id, &content)?;
        self.place(&id, parent, &new.place)?;
        Ok(id)
    }

    fn insert_note(&self, id: &str, kind: &str, title: &str, at: i64) -> Result<()> {
        let clock = self.stamp();
        self.tx
            .prepare_cached(
                "INSERT INTO notes (id, kind, title, title_clock, meta, meta_clocks, state_clock, created_at, edited_at)
                 VALUES (?1, ?2, ?3, ?4, '{}', '{}', ?4, ?5, ?5)",
            )?
            .execute(params![id, kind, title, clock, at])?;
        self.changed_note(id);
        self.mark(Entity::Note, id)
    }

    /// Copies a note's own data to a new id, without its place in the tree.
    pub fn copy(&self, from: &str, to: &str) -> Result<()> {
        let key = self.lib.key();
        let (kind, title, sealed, meta): (String, String, Option<Vec<u8>>, String) =
            self.tx.query_row("SELECT kind, title, sealed_title, meta FROM notes WHERE id = ?", [from], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
        let protected = sealed.is_some();
        let (title, locked) = open_title(key.as_ref(), from, title, sealed);
        if locked {
            return Err(Error::Locked);
        }
        self.insert_note(to, &kind, &title, now_ms())?;
        if let Value::Object(meta) = serde_json::from_str(&meta)? {
            self.set_meta(to, &meta)?;
        }
        if let Some((content, _)) = self.lib.load(&self.tx, from)? {
            self.put_content(to, &content)?;
        }
        if protected { self.protect(to, true) } else { Ok(()) }
    }

    pub fn set_title(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        let protected: bool = self.tx.query_row("SELECT protected FROM notes WHERE id = ?", [id], |r| r.get(0))?;
        let clock = self.stamp();
        if protected {
            let key = self.lib.key().ok_or(Error::Locked)?;
            let sealed = key.seal(&format!("title {id}"), title.as_bytes());
            self.tx.execute(
                "UPDATE notes SET title = '', sealed_title = ?, title_clock = ? WHERE id = ?",
                params![sealed, clock, id],
            )?;
        } else {
            self.tx.execute("UPDATE notes SET title = ?, title_clock = ? WHERE id = ?", params![title, clock, id])?;
        }
        self.index(id)?;
        self.changed_note(id);
        self.mark(Entity::Note, id)
    }

    pub fn set_meta(&self, id: &str, changes: &Map<String, Value>) -> Result<()> {
        let (meta, clocks): (String, String) =
            self.tx
                .query_row("SELECT meta, meta_clocks FROM notes WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut meta: Map<String, Value> = serde_json::from_str(&meta)?;
        let mut clocks: Map<String, Value> = serde_json::from_str(&clocks)?;
        let clock = self.stamp();
        for (name, value) in changes {
            if value.is_null() {
                meta.remove(name);
            } else {
                meta.insert(name.clone(), value.clone());
            }
            clocks.insert(name.clone(), clock.clone().into());
        }
        self.put_meta(id, &meta, &clocks)?;
        self.changed_note(id);
        self.mark(Entity::Note, id)
    }

    /// Stores properties and what is derived from them.
    pub fn put_meta(&self, id: &str, meta: &Map<String, Value>, clocks: &Map<String, Value>) -> Result<()> {
        self.tx.execute(
            "UPDATE notes SET meta = ?, meta_clocks = ? WHERE id = ?",
            params![serde_json::to_string(meta)?, serde_json::to_string(clocks)?, id],
        )?;
        self.tx.prepare_cached("DELETE FROM tags WHERE note_id = ?")?.execute([id])?;
        for tag in meta.get("tags").and_then(Value::as_array).into_iter().flatten() {
            if let Some(tag) = tag.as_str().map(str::trim).filter(|t| !t.is_empty()) {
                self.tx
                    .prepare_cached("INSERT OR IGNORE INTO tags VALUES (?, ?)")?
                    .execute([&tag.to_lowercase(), id])?;
            }
        }
        self.derive_file_uses(id)?;
        self.index(id)
    }

    pub fn place(&self, id: &str, parent: &str, place: &Place) -> Result<()> {
        exists(&self.tx, parent)?;
        if id == ROOT || is_within(&self.tx, parent, id)? {
            return Err(Error::invalid("A note can't go inside itself."));
        }
        let kind: String = self.tx.query_row("SELECT kind FROM notes WHERE id = ?", [id], |r| r.get(0))?;
        if kind == "book" && parent != ROOT {
            let above = path(&self.tx, None, parent)?;
            if above.iter().any(|c| c.kind == "book") {
                return Err(Error::invalid("A book can't go inside another book."));
            }
        }
        let pos = self.position(id, parent, place)?;
        self.put_branch(parent, id, &pos)
    }

    pub fn put_branch(&self, parent: &str, id: &str, pos: &str) -> Result<()> {
        self.tx
            .prepare_cached(
                "INSERT INTO branches VALUES (?, ?, ?, 0, ?)
                 ON CONFLICT DO UPDATE SET pos = excluded.pos, deleted = 0, clock = excluded.clock",
            )?
            .execute(params![parent, id, pos, self.stamp()])?;
        self.changed_children(parent);
        self.changed_note(id);
        self.mark(Entity::Branch, &branch_key(parent, id))
    }

    pub fn unplace(&self, id: &str, parent: &str) -> Result<()> {
        let done = self.tx.execute(
            "UPDATE branches SET deleted = 1, clock = ? WHERE parent_id = ? AND note_id = ? AND deleted = 0",
            params![self.stamp(), parent, id],
        )?;
        if done == 0 {
            return Err(Error::invalid("The note is no longer in that place."));
        }
        self.changed_children(parent);
        self.changed_note(id);
        self.mark(Entity::Branch, &branch_key(parent, id))
    }

    fn position(&self, id: &str, parent: &str, place: &Place) -> Result<String> {
        for _ in 0..2 {
            let (before, after) = self.neighbours(id, parent, place)?;
            if let Some(pos) = order::between(before.as_deref(), after.as_deref()) {
                return Ok(pos);
            }
            // Two devices numbered different notes alike. Number them afresh.
            let siblings: Vec<String> = self
                .tx
                .prepare("SELECT note_id FROM branches WHERE parent_id = ? AND deleted = 0 ORDER BY pos, note_id")?
                .query_map([parent], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            for (sibling, pos) in siblings.iter().zip(order::sequence(siblings.len())) {
                self.put_branch(parent, sibling, &pos)?;
            }
        }
        Err(Error::Damaged("The order of these notes can't be changed.".into()))
    }

    fn neighbours(&self, id: &str, parent: &str, place: &Place) -> Result<(Option<String>, Option<String>)> {
        let near = |sql: &str, args: &[&str]| -> Result<Option<String>> {
            Ok(self.tx.prepare_cached(sql)?.query_row(rusqlite::params_from_iter(args), |r| r.get(0)).optional()?)
        };
        const FIRST: &str = "SELECT pos FROM branches WHERE parent_id = ? AND deleted = 0 AND note_id <> ? ORDER BY pos, note_id LIMIT 1";
        const LAST: &str = "SELECT pos FROM branches WHERE parent_id = ? AND deleted = 0 AND note_id <> ? ORDER BY pos DESC, note_id DESC LIMIT 1";
        const NEXT: &str = "SELECT pos FROM branches WHERE parent_id = ? AND deleted = 0 AND note_id <> ? AND (pos, note_id) > (?, ?) ORDER BY pos, note_id LIMIT 1";
        const PREVIOUS: &str = "SELECT pos FROM branches WHERE parent_id = ? AND deleted = 0 AND note_id <> ? AND (pos, note_id) < (?, ?) ORDER BY pos DESC, note_id DESC LIMIT 1";
        const AT: &str = "SELECT pos FROM branches WHERE parent_id = ? AND deleted = 0 AND note_id = ?";
        match place {
            Place::First => Ok((None, near(FIRST, &[parent, id])?)),
            Place::After(other) if other != id => match near(AT, &[parent, other])? {
                Some(pos) => Ok((Some(pos.clone()), near(NEXT, &[parent, id, &pos, other])?)),
                None => Ok((near(LAST, &[parent, id])?, None)),
            },
            Place::Before(other) if other != id => match near(AT, &[parent, other])? {
                Some(pos) => Ok((near(PREVIOUS, &[parent, id, &pos, other])?, Some(pos))),
                None => Ok((near(LAST, &[parent, id])?, None)),
            },
            _ => Ok((near(LAST, &[parent, id])?, None)),
        }
    }

    /// Puts a note that has no place left into the trash. Returns how many
    /// other notes went along.
    pub fn trash(&self, id: &str, parent: &str) -> Result<usize> {
        let mut gone: HashSet<String> = HashSet::from([id.to_owned()]);
        let mut order = vec![id.to_owned()];
        let mut children = self.tx.prepare(&format!(
            "SELECT b.note_id FROM branches b JOIN notes n ON n.id = b.note_id
             WHERE b.parent_id = ? AND b.deleted = 0 AND {LIVE}"
        ))?;
        let mut parents = self.tx.prepare(&format!(
            "SELECT b.parent_id FROM branches b JOIN notes n ON n.id = b.parent_id
             WHERE b.note_id = ? AND b.deleted = 0 AND {LIVE}"
        ))?;
        let mut at = 0;
        while at < order.len() {
            let inside: Vec<String> = children.query_map([&order[at]], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for child in inside {
                // A note seen once for each of its parents goes when the last
                // of them has gone.
                let above: Vec<String> = parents.query_map([&child], |r| r.get(0))?.collect::<Result<_, _>>()?;
                if !gone.contains(&child) && above.iter().all(|p| gone.contains(p)) {
                    gone.insert(child.clone());
                    order.push(child);
                }
            }
            at += 1;
        }
        let (now, clock) = (now_ms(), self.stamp());
        for note in &order {
            self.tx
                .prepare_cached(
                    "UPDATE notes SET trashed_at = ?, trash_root = ?, trash_parent = ?, state_clock = ? WHERE id = ?",
                )?
                .execute(params![now, id, (note == id).then_some(parent), clock, note])?;
            self.index(note)?;
            self.changed_note(note);
            self.mark(Entity::Note, note)?;
        }
        self.note_places(&order)?;
        Ok(order.len() - 1)
    }

    pub fn restore(&self, id: &str) -> Result<()> {
        // One that only went along goes to where all of it was.
        let parent: Option<String> = self
            .tx
            .query_row(
                "SELECT COALESCE(n.trash_parent, r.trash_parent) FROM notes n LEFT JOIN notes r ON r.id = n.trash_root
                 WHERE n.id = ? AND n.trashed_at IS NOT NULL AND n.purged = 0",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::NoSuchNote)?;
        let clock = self.stamp();
        let mut back = trash_group(&self.tx, id)?;
        if !back.iter().any(|note| note == id) {
            back.push(id.to_owned());
        }
        for note in &back {
            self.untrash(note, &clock)?;
        }
        self.bring_back(back)?;
        let home = parent.filter(|p| is_live(&self.tx, p).unwrap_or(false));
        if let Some(home) = &home {
            let pos: Option<String> = self
                .tx
                .query_row("SELECT pos FROM branches WHERE parent_id = ? AND note_id = ?", [home.as_str(), id], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(pos) = pos {
                return self.put_branch(home, id, &pos);
            }
        }
        self.place(id, home.as_deref().unwrap_or(ROOT), &Place::Last)
    }

    /// Takes a single note out of the trash. Its places are as they were.
    pub fn untrash(&self, id: &str, clock: &str) -> Result<()> {
        self.tx
            .prepare_cached(
                "UPDATE notes SET trashed_at = NULL, trash_root = NULL, trash_parent = NULL, places = NULL, state_clock = ?
                 WHERE id = ?",
            )?
            .execute(params![clock, id])?;
        self.index(id)?;
        self.changed_note(id);
        let mut places = self.tx.prepare_cached("SELECT parent_id FROM branches WHERE note_id = ? AND deleted = 0")?;
        for parent in places.query_map([id], |r| r.get::<_, String>(0))? {
            self.changed_children(&parent?);
        }
        self.mark(Entity::Note, id)
    }

    /// Erases notes, their history and their links. That is final, on every
    /// device. Empty rows stay behind to tell the others.
    pub fn purge(&self, notes: &[String]) -> Result<()> {
        self.note_places(notes)?;
        let clock = self.stamp();
        for id in notes {
            self.tx.prepare_cached("UPDATE notes SET state_clock = ? WHERE id = ?")?.execute(params![clock, id])?;
            self.expire(id)?;
        }
        Ok(())
    }

    /// The same for a note whose time in the trash is up. Nobody decided that now,
    /// so it keeps the stamp of when it was thrown away, and a device where it was
    /// taken out since then can tell.
    pub fn expire(&self, id: &str) -> Result<()> {
        self.tx
            .prepare_cached(
                "UPDATE notes SET purged = 1, seen = COALESCE((SELECT versions FROM contents WHERE note_id = ?1), '{}')
                 WHERE id = ?1",
            )?
            .execute([id])?;
        self.erase(id, now_ms())?;
        self.changed_note(id);
        self.mark(Entity::Note, id)
    }

    /// Writes down which places notes in the trash have, as far as this device
    /// knows. If another one has moved them elsewhere, they are still needed. Where
    /// a note was thrown away it isn't, whatever is done there: `~` is later than
    /// any stamp.
    pub fn note_places(&self, notes: &[String]) -> Result<()> {
        let mut note = self.tx.prepare_cached(
            "UPDATE notes SET places = '/' || (
               SELECT COALESCE(group_concat(parent_id || ' ' || IIF(parent_id IS notes.trash_parent, '~', clock), '/'), '')
               FROM branches WHERE note_id = ?1)
             WHERE id = ?1",
        )?;
        for id in notes {
            note.execute([id])?;
        }
        Ok(())
    }

    /// Removes everything a purged note owned on this device. What remotes hold
    /// of its text is written anew without it from `due` on.
    pub fn erase(&self, id: &str, due: i64) -> Result<()> {
        self.tx.execute(
            "UPDATE objects SET due = MIN(COALESCE(due, ?1), ?1) WHERE done = 1 AND id IN (
               SELECT pack FROM pack_items WHERE entity IN ('note', 'content') AND key = ?2
               UNION SELECT i.pack FROM revisions r JOIN pack_items i ON i.entity = 'revision' AND i.key = r.id
                 WHERE r.note_id = ?2)",
            params![due, id],
        )?;
        for sql in [
            "UPDATE notes SET title = '', sealed_title = NULL, meta = '{}', meta_clocks = '{}', words = 0, chars = 0
               WHERE id = ?",
            "DELETE FROM contents WHERE note_id = ?",
            "DELETE FROM bases WHERE note_id = ?",
            "DELETE FROM file_uses WHERE owner IN (SELECT 'revision ' || id FROM revisions WHERE note_id = ?)",
            "DELETE FROM revisions WHERE note_id = ?",
            "DELETE FROM file_uses WHERE owner = ?",
            "DELETE FROM links WHERE from_id = ?",
            "DELETE FROM tags WHERE note_id = ?",
            "DELETE FROM search WHERE rowid = (SELECT seq FROM notes WHERE id = ?)",
            "DELETE FROM relations WHERE ?1 IN (from_id, to_id)",
            "DELETE FROM branches WHERE ?1 IN (note_id, parent_id)",
        ] {
            self.tx.prepare_cached(sql)?.execute([id])?;
        }
        Ok(())
    }
}

pub(crate) fn is_live(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.prepare_cached(&format!("SELECT 1 FROM notes n WHERE n.id = ? AND {LIVE}"))?.exists([id])?)
}

/// Whether a place, or a later state of it, is among those written down when a
/// note was thrown away. Older versions wrote down none.
pub(crate) fn knew_place(places: Option<&str>, parent: &str, clock: &str) -> bool {
    places.is_none_or(|all| {
        all.split('/').filter_map(|place| place.split_once(' ')).any(|(id, known)| id == parent && known >= clock)
    })
}

/// How a branch is named in the sync history.
pub(crate) fn branch_key(parent: &str, id: &str) -> String {
    format!("{parent}/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::*;
    use serde_json::json;

    #[test]
    fn orders_and_moves_siblings() {
        let lib = library();
        let (a, b, c) = (lib.add(ROOT, "a"), lib.add(ROOT, "b"), lib.add(ROOT, "c"));
        assert_eq!(lib.titles(ROOT), ["a", "b", "c"]);
        lib.move_note(&c, ROOT, ROOT, &Place::First).unwrap();
        lib.move_note(&a, ROOT, ROOT, &Place::After(b.clone())).unwrap();
        assert_eq!(lib.titles(ROOT), ["c", "b", "a"]);
        lib.move_note(&a, ROOT, ROOT, &Place::Before(b.clone())).unwrap();
        assert_eq!(lib.titles(ROOT), ["c", "a", "b"]);
        lib.move_note(&c, ROOT, &b, &Place::Last).unwrap();
        assert_eq!(lib.titles(ROOT), ["a", "b"]);
        assert_eq!(lib.titles(&b), ["c"]);
        assert!(lib.children(ROOT).unwrap()[1].has_children);
    }

    #[test]
    fn equal_positions_are_numbered_afresh() {
        let lib = library();
        let ids: Vec<_> = ["a", "b", "c"].map(|t| lib.add(ROOT, t)).into();
        lib.maintain(|db| Ok(db.execute("UPDATE branches SET pos = 'a1'", [])?)).unwrap();
        let first = lib.children(ROOT).unwrap()[0].id.clone();
        let moved = ids.iter().find(|i| **i != first).unwrap();
        let other = ids.iter().find(|i| **i != first && *i != moved).unwrap();
        lib.move_note(moved, ROOT, ROOT, &Place::After(first.clone())).unwrap();
        let order: Vec<_> = lib.children(ROOT).unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(order, [first, moved.clone(), other.clone()]);
    }

    #[test]
    fn a_note_lives_in_several_places() {
        let lib = library();
        let (book, people) = (lib.add(ROOT, "Book"), lib.add(ROOT, "People"));
        let mai = lib.add(&people, "Mai");
        lib.place(&mai, &book, &Place::Last).unwrap();
        assert_eq!(lib.children(&book).unwrap()[0].places, 2);
        lib.rename(&mai, "Mai Trần").unwrap();
        assert_eq!(lib.titles(&book), lib.titles(&people));
        assert_eq!(lib.note(&mai).unwrap().places.len(), 2);

        assert!(!lib.remove(&mai, &people).unwrap().trashed);
        assert_eq!(lib.titles(&book), ["Mai Trần"]);
        assert!(lib.remove(&mai, &book).unwrap().trashed);
        assert_eq!(lib.trash().unwrap().len(), 1);
    }

    #[test]
    fn a_note_cannot_contain_itself() {
        let lib = library();
        let a = lib.add(ROOT, "a");
        let b = lib.add(&a, "b");
        let c = lib.add(&b, "c");
        assert!(lib.place(&a, &c, &Place::Last).is_err());
        assert!(lib.move_note(&a, ROOT, &a, &Place::Last).is_err());
        assert_eq!(lib.titles(ROOT), ["a"]);
    }

    #[test]
    fn trash_takes_what_has_no_other_place() {
        let lib = library();
        let book = lib.add(ROOT, "Book");
        let part = lib.add(&book, "Part");
        let scene = lib.add(&part, "Scene");
        let shared = lib.add(&part, "Shared");
        lib.place(&shared, ROOT, &Place::Last).unwrap();
        // Also under a second folder inside the book, so it has two parents that both go.
        let twice = lib.add(&part, "Twice");
        lib.place(&twice, &book, &Place::Last).unwrap();

        let removed = lib.remove(&book, ROOT).unwrap();
        assert!(removed.trashed);
        assert_eq!(removed.inside, 3);
        assert_eq!(lib.titles(ROOT), ["Shared"]);
        let trash = lib.trash().unwrap();
        assert_eq!((trash.len(), trash[0].inside), (1, 3));

        lib.restore(&book).unwrap();
        assert_eq!(lib.titles(ROOT), ["Book", "Shared"]);
        assert_eq!(lib.titles(&part), ["Scene", "Shared", "Twice"]);
        assert!(!lib.note(&scene).unwrap().trashed);
        assert!(lib.trash().unwrap().is_empty());
    }

    #[test]
    fn restore_brings_back_everything_inside() {
        let lib = library();
        let shelf = lib.add(ROOT, "Shelf");
        let (one, two) = (lib.add(&shelf, "One"), lib.add(ROOT, "Two"));
        let shared = lib.add(&one, "Shared");
        let below = lib.add(&shared, "Below");
        lib.place(&shared, &two, &Place::Last).unwrap();
        // It stays when the first folder goes, and goes along with the second.
        lib.remove(&two, ROOT).unwrap();
        lib.remove(&one, &shelf).unwrap();
        lib.restore(&two).unwrap();
        assert_eq!(lib.titles(&two), ["Shared"]);
        assert_eq!(lib.titles(&shared), ["Below"]);
        assert_eq!(lib.trash().unwrap()[0].inside, 0);

        // Taken out by itself, a note goes to where its folder was.
        lib.remove(&two, ROOT).unwrap();
        lib.restore(&below).unwrap();
        assert_eq!(lib.titles(ROOT), ["Shelf", "Below"]);
        assert!(!lib.note(&below).unwrap().trashed && lib.note(&shared).unwrap().trashed);
        lib.restore(&one).unwrap();
        assert_eq!(lib.titles(&shelf), ["One"]);
        assert_eq!(lib.titles(&one), ["Shared"]);
    }

    #[test]
    fn restore_falls_back_to_the_top_level() {
        let lib = library();
        let folder = lib.add(ROOT, "Folder");
        let note = lib.add(&folder, "Note");
        lib.remove(&note, &folder).unwrap();
        lib.remove(&folder, ROOT).unwrap();
        lib.purge(&folder).unwrap();
        lib.restore(&note).unwrap();
        assert_eq!(lib.titles(ROOT), ["Note"]);
        assert!(matches!(lib.note(&folder), Err(Error::NoSuchNote)));
    }

    #[test]
    fn duplicates_a_whole_branch() {
        let lib = library();
        let book = lib.add(ROOT, "Book");
        let one = lib.add_text(&book, "One", &["It began."]);
        lib.add(&book, "Two");
        lib.set_meta(&one, json!({"status": "draft"}).as_object().unwrap()).unwrap();
        let copy = lib.duplicate(&book, ROOT).unwrap();
        assert_eq!(lib.titles(ROOT), ["Book", "Book"]);
        let inside = lib.children(&copy).unwrap();
        assert_eq!(inside[0].status.as_deref(), Some("draft"));
        assert_ne!(inside[0].id, one);
        assert_eq!(lib.text(&inside[0].id), "It began.");
    }

    #[test]
    fn text_settings_reach_the_notes_inside() {
        let lib = library();
        let new = |parent: &str, kind: &str, look: Value| {
            let meta = json!({ "look": look }).as_object().unwrap().clone();
            lib.create(NewNote { parent: parent.into(), kind: kind.into(), meta, ..NewNote::default() }).unwrap()
        };
        let book = new(ROOT, "book", json!({ "size": 21 }));
        let part = new(&book, "text", json!({ "size": 30 }));
        let chapter = new(&part, "text", json!({ "size": 16, "inside": true }));
        let scene = lib.add(&chapter, "Scene");
        let looks: Vec<_> = lib.note(&scene).unwrap().places.remove(0).into_iter().map(|c| c.look).collect();
        // The part keeps its size to itself.
        assert_eq!(looks, [Some(json!({ "size": 21 })), None, Some(json!({ "size": 16, "inside": true }))]);
        lib.set_meta(&book, json!({ "language": "de" }).as_object().unwrap()).unwrap();
        assert_eq!(lib.note(&scene).unwrap().places[0][0].language.as_deref(), Some("de"));
    }

    #[test]
    fn tree_queries_use_indexes() {
        // With 100,000 notes a table scan here is what makes a tree feel slow.
        let lib = library();
        let db = lib.read().unwrap();
        for sql in [
            "SELECT n.id FROM branches b JOIN notes n ON n.id = b.note_id WHERE b.parent_id = ? AND b.deleted = 0 ORDER BY b.pos, b.note_id",
            "SELECT b.parent_id FROM branches b JOIN notes n ON n.id = b.parent_id WHERE b.note_id = ? AND b.deleted = 0",
            "SELECT id FROM notes WHERE trashed_at IS NULL AND purged = 0 ORDER BY edited_at DESC LIMIT 20",
        ] {
            let plan: Vec<String> = db
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .unwrap()
                .query_map(rusqlite::params_from_iter(sql.contains('?').then_some("x")), |r| r.get(3))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            let slow = plan
                .iter()
                .any(|step| step.contains("TEMP B-TREE") || (step.starts_with("SCAN") && !step.contains("INDEX")));
            assert!(!slow, "{sql}\n{plan:?}");
        }
    }

    /// Builds the kind of library the app is made for and uses it. Too slow for
    /// every run: `cargo test -p huangnotes-core large_library -- --ignored`.
    /// With HUANGNOTES_LARGE set to a folder, the library stays there to be
    /// opened in the app.
    #[test]
    #[ignore]
    fn large_library() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::env::var_os("HUANGNOTES_LARGE").map_or(dir.path().to_owned(), Into::into);
        let lib = Library::open(&options(&root)).unwrap();
        let words = ["salt", "harbour", "ledger", "lamp", "snow", "letter", "tide", "pine", "coin", "rope"];
        let word = |n: usize| words[n % words.len()];
        let mut shelf = String::new();
        lib.write(|w| {
            for folder in 0..400 {
                let parent = w.create(NewNote { title: format!("Shelf {folder}"), ..NewNote::default() })?;
                for i in 0..250 {
                    let n = folder * 250 + i;
                    let line =
                        format!("The {} of the {} number{n}. {}", word(n), word(n / 7), "It was late. ".repeat(12));
                    let title = format!("{} {n}", word(n / 3));
                    w.create(NewNote {
                        parent: parent.clone(),
                        title,
                        content: Some(doc(&[&line])),
                        ..NewNote::default()
                    })?;
                }
                shelf = parent;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(lib.totals().unwrap().notes, 100_400);
        assert_eq!(lib.children(ROOT).unwrap().len(), 400);
        assert_eq!(lib.children(&shelf).unwrap().len(), 250);
        let found = lib.search("number77123", &crate::SearchOptions::default()).unwrap();
        assert_eq!((found.len(), found[0].path[0].title.as_str()), (1, "Shelf 308"));
        assert_eq!(lib.search("harbour ledger", &crate::SearchOptions::default()).unwrap().len(), 50);
        assert_eq!(lib.quick("snow 13", 20).unwrap().len(), 20);
    }
}
