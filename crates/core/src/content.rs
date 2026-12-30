//! What a note says. Every save keeps the note's words, links, files and
//! search entry in step, all in one transaction.

use std::sync::Arc;

use huangnotes_doc::{canonical, merge, text};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::fonts;
use crate::history::Reason;
use crate::ids::{Versions, now_ms, random_name};
use crate::library::{Entity, Library, Write, exists};

/// The answer to a save.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub hash: String,
    pub words: u32,
    pub chars: u32,
    pub edited_at: i64,
    /// Set when the note had changed meanwhile: the text to show instead.
    pub merged: Option<Value>,
    /// Names what was sent in that case. An editor in which somebody has gone on writing holds
    /// more than that, but nothing of the other changes, so it saves on top of this.
    pub sent: Option<String>,
    /// Both sides changed the same words. The other version is in the history.
    pub conflict: bool,
}

/// A row of `contents`.
pub(crate) struct Body {
    pub bytes: Vec<u8>,
    pub sealed: bool,
    pub hash: String,
    pub versions: Versions,
    /// Made of what two devices wrote, not written like this by anyone.
    pub merged: bool,
    pub clock: String,
}

pub(crate) fn encode(content: &str) -> Result<Vec<u8>> {
    Ok(zstd::bulk::compress(content.as_bytes(), 3)?)
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Value> {
    // Synced data comes from outside, so a tiny body must not unpack into
    // gigabytes.
    const LIMIT: u64 = 256 << 20;
    let mut text = String::new();
    zstd::stream::read::Decoder::new(bytes)
        .and_then(|unpacked| std::io::Read::read_to_string(&mut std::io::Read::take(unpacked, LIMIT), &mut text))
        .map_err(|e| Error::Damaged(e.to_string()))?;
    Ok(serde_json::from_str(&text)?)
}

pub(crate) fn body(db: &Connection, id: &str) -> Result<Option<Body>> {
    Ok(db
        .prepare_cached("SELECT body, sealed, hash, versions, merged, clock FROM contents WHERE note_id = ?")?
        .query_row([id], |r| {
            Ok(Body {
                bytes: r.get(0)?,
                sealed: r.get(1)?,
                hash: r.get(2)?,
                versions: Versions::parse(r.get_ref(3)?.as_str()?),
                merged: r.get(4)?,
                clock: r.get(5)?,
            })
        })
        .optional()?)
}

pub(crate) fn seal_name(id: &str) -> String {
    format!("content {id}")
}

impl Library {
    pub(crate) fn open_body(&self, id: &str, bytes: &[u8], sealed: bool) -> Result<Value> {
        if !sealed {
            return decode(bytes);
        }
        let key = self.key().ok_or(Error::Locked)?;
        // Another device may have used a password that isn't open here.
        decode(&key.open(&seal_name(id), bytes).ok_or(Error::Locked)?)
    }

    /// The content of a note and the hash that names this version.
    pub(crate) fn load(&self, db: &Connection, id: &str) -> Result<Option<(Arc<Value>, String)>> {
        let Some(body) = body(db, id)? else { return Ok(None) };
        let known = self.0.recent.lock().find(id, &body.hash);
        let content = match known {
            Some(content) if !body.sealed || self.key().is_some() => content,
            _ => Arc::new(self.open_body(id, &body.bytes, body.sealed)?),
        };
        self.0.recent.lock().remember(id, &body.hash, content.clone());
        Ok(Some((content, body.hash)))
    }

    /// Saves what the editor holds. `base` is the hash the editor started from
    /// and `day` the writer's local date, for the daily word count.
    pub fn save(&self, id: &str, content: Value, base: Option<&str>, day: Option<&str>) -> Result<Saved> {
        self.write(|w| w.save(id, content, base, day))
    }
}

impl Write<'_> {
    fn save(&self, id: &str, mine: Value, base: Option<&str>, day: Option<&str>) -> Result<Saved> {
        exists(&self.tx, id)?;
        let (kind, words): (String, u32) =
            self.tx.query_row("SELECT kind, words FROM notes WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut next = mine;
        let (mut sent, mut conflict) = (None, false);
        if let Some((now, hash)) = self.lib.load(&self.tx, id)? {
            if canonical(&now) == canonical(&next) {
                return self.saved(id, None, None, false);
            }
            if base != Some(hash.as_str()) {
                // Another device's edit arrived while this one was typing.
                let start = base.and_then(|b| self.lib.0.recent.lock().find(id, b));
                match start {
                    Some(start) if kind == "text" => {
                        let result = merge::merge(&start, &now, &next);
                        conflict = result.conflicts > 0;
                        let mine = Arc::new(std::mem::replace(&mut next, result.doc));
                        let name = sent.insert(random_name(16));
                        self.lib.0.recent.lock().remember(id, name, mine);
                    }
                    _ => conflict = true,
                }
                if conflict {
                    self.keep_version(id, Reason::Conflict, "")?;
                }
            }
        }
        let count = if kind == "text" { text::count_doc(&next).words } else { 0 };
        if !conflict {
            self.keep_version_if_due(id, words, count)?;
        }
        self.put_content(id, &next)?;
        if let Some(day) = day {
            self.count_writing(id, day, words, count)?;
        }
        let merged = sent.is_some().then_some(next);
        self.saved(id, merged, sent, conflict)
    }

    fn saved(&self, id: &str, merged: Option<Value>, sent: Option<String>, conflict: bool) -> Result<Saved> {
        Ok(self.tx.query_row(
            "SELECT c.hash, n.words, n.chars, n.edited_at FROM notes n JOIN contents c ON c.note_id = n.id WHERE n.id = ?",
            [id],
            |r| {
                Ok(Saved {
                    hash: r.get(0)?,
                    words: r.get(1)?,
                    chars: r.get(2)?,
                    edited_at: r.get(3)?,
                    merged,
                    sent,
                    conflict,
                })
            },
        )?)
    }

    /// Replaces the content as an edit made on this device.
    pub fn put_content(&self, id: &str, content: &Value) -> Result<()> {
        let before = body(&self.tx, id)?;
        self.keep_base(id, before.as_ref())?;
        let mut versions = before.map(|b| b.versions).unwrap_or_default();
        versions.bump(self.lib.device());
        self.put_body(id, content, &versions, &self.stamp(), false, now_ms())?;
        self.mark(Entity::Content, id)
    }

    /// Remembers the last state other devices know, for a later merge.
    fn keep_base(&self, id: &str, before: Option<&Body>) -> Result<()> {
        let Some(before) = before.filter(|b| !b.sealed) else { return Ok(()) };
        let first_edit = self
            .tx
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM remotes)
                   AND NOT EXISTS(SELECT 1 FROM dirty WHERE entity = 'content' AND key = ?)",
            )?
            .query_row([id], |r| r.get::<_, bool>(0))?;
        if first_edit {
            self.tx.execute(
                "INSERT OR REPLACE INTO bases VALUES (?, ?, ?, ?)",
                params![id, before.bytes, before.versions.to_text(), now_ms()],
            )?;
        }
        Ok(())
    }

    /// Stores content, encrypting it when the note is protected, and updates
    /// everything derived from it.
    pub fn put_body(
        &self,
        id: &str,
        content: &Value,
        versions: &Versions,
        clock: &str,
        merged: bool,
        edited_at: i64,
    ) -> Result<()> {
        let (kind, protected): (String, bool) =
            self.tx
                .query_row("SELECT kind, protected FROM notes WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let plain = canonical(content);
        let mut bytes = encode(&plain)?;
        let mut hash = blake3::hash(plain.as_bytes()).to_hex()[..32].to_owned();
        if protected {
            let key = self.lib.key().ok_or(Error::Locked)?;
            bytes = key.seal(&seal_name(id), &bytes);
            // A hash of the plain text would let anyone test guesses.
            hash = blake3::hash(&bytes).to_hex()[..32].to_owned();
        }
        let body = Body { bytes, sealed: protected, hash, versions: versions.clone(), merged, clock: clock.into() };
        self.store_body(id, &body)?;
        self.lib.0.recent.lock().remember(id, &body.hash, Arc::new(content.clone()));

        let count = if kind == "text" { text::count_doc(content) } else { text::Count::default() };
        self.put_count(id, count, edited_at)?;
        self.derive_from_content(id)?;
        self.changed_content(id, &body.hash);
        Ok(())
    }

    /// Updates links, file uses and the search entry. Content that is locked
    /// keeps the ones it had.
    pub fn derive_from_content(&self, id: &str) -> Result<()> {
        let kind: String = self.tx.query_row("SELECT kind FROM notes WHERE id = ?", [id], |r| r.get(0))?;
        match self.lib.load(&self.tx, id) {
            Ok(Some((content, _))) => {
                self.tx.prepare_cached("DELETE FROM links WHERE from_id = ?")?.execute([id])?;
                for target in links(&kind, &content) {
                    self.tx.prepare_cached("INSERT OR IGNORE INTO links VALUES (?, ?)")?.execute([id, &target])?;
                }
            }
            Ok(None) => {}
            // What it shows is not known until it is unlocked or another device tells.
            Err(Error::Locked) => self.add_file_uses(id, &[UNKNOWN.into()])?,
            Err(e) => return Err(e),
        }
        self.derive_file_uses(id)?;
        self.index(id)
    }

    pub fn store_body(&self, id: &str, body: &Body) -> Result<()> {
        self.tx.prepare_cached("INSERT OR REPLACE INTO contents VALUES (?, ?, ?, ?, ?, ?, ?)")?.execute(params![
            id,
            body.bytes,
            body.sealed,
            body.hash,
            body.versions.to_text(),
            body.merged,
            body.clock
        ])?;
        Ok(())
    }

    pub fn put_count(&self, id: &str, count: text::Count, edited_at: i64) -> Result<()> {
        self.tx
            .prepare_cached("UPDATE notes SET words = ?, chars = ?, edited_at = ? WHERE id = ?")?
            .execute(params![count.words, count.chars, edited_at, id])?;
        Ok(())
    }

    /// Records which files the note shows: those in its content, its cover and
    /// the font its text is set in.
    pub fn derive_file_uses(&self, id: &str) -> Result<()> {
        let (kind, meta): (String, String) =
            self.tx.query_row("SELECT kind, meta FROM notes WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let meta: Value = serde_json::from_str(&meta)?;
        let mut hashes: Vec<String> =
            meta.get("cover").and_then(Value::as_str).map(str::to_owned).into_iter().collect();
        hashes.extend(meta.pointer("/look/face").map(fonts::files).unwrap_or_default());
        match self.lib.load(&self.tx, id) {
            Ok(content) => {
                hashes.extend(content.map(|(c, _)| files(&kind, &c)).unwrap_or_default());
                self.put_file_uses(id, &hashes)
            }
            // What its content showed before still holds.
            Err(Error::Locked) => self.add_file_uses(id, &hashes),
            Err(e) => Err(e),
        }
    }

    pub fn put_file_uses(&self, owner: &str, hashes: &[String]) -> Result<()> {
        self.tx.prepare_cached("DELETE FROM file_uses WHERE owner = ?")?.execute([owner])?;
        self.add_file_uses(owner, hashes)
    }

    fn add_file_uses(&self, owner: &str, hashes: &[String]) -> Result<()> {
        for hash in hashes {
            self.tx.prepare_cached("INSERT OR IGNORE INTO file_uses VALUES (?, ?)")?.execute([hash.as_str(), owner])?;
        }
        Ok(())
    }
}

/// Stands among the files of a note that is locked, for those not known.
pub(crate) const UNKNOWN: &str = "?";

/// The same without knowing the kind. No note has both.
pub(crate) fn files_of_any_kind(content: &Value) -> Vec<String> {
    let mut found = files("text", content);
    found.extend(files("", content));
    found
}

/// Text notes say what they use in their nodes. Every other kind keeps two
/// lists at the top of its content: `files` with hashes and `notes` with ids.
pub(crate) fn files(kind: &str, content: &Value) -> Vec<String> {
    if kind == "text" { text::files(content) } else { strings(content, "files") }
}

fn links(kind: &str, content: &Value) -> Vec<String> {
    if kind == "text" { text::note_links(content) } else { strings(content, "notes") }
}

fn strings(content: &Value, name: &str) -> Vec<String> {
    let list = content.get(name).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// The words of a note that search should find.
pub(crate) fn searchable(kind: &str, content: &Value) -> String {
    if kind == "text" {
        return text::plain(content);
    }
    // Cells, mind map topics and labels in drawings all sit under these names.
    fn collect(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                for (name, value) in map {
                    match value {
                        Value::String(text) if matches!(name.as_str(), "text" | "v" | "label") => {
                            out.push_str(text);
                            out.push('\n');
                        }
                        other => collect(other, out),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
            _ => {}
        }
    }
    let mut out = String::new();
    collect(content, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ROOT;
    use crate::library::testing::*;
    use serde_json::json;

    #[test]
    fn saves_and_counts() {
        let lib = library();
        let id = lib.add(ROOT, "One");
        let note = lib.note(&id).unwrap();
        let saved = lib.save(&id, doc(&["The rain fell."]), note.hash.as_deref(), Some("2026-12-24")).unwrap();
        assert_eq!((saved.words, saved.chars, saved.conflict), (3, 12, false));
        assert!(saved.merged.is_none());
        assert_ne!(Some(&saved.hash), note.hash.as_ref());
        // Saving the same text again changes nothing.
        let again = lib.save(&id, doc(&["The rain fell."]), Some(&saved.hash), None).unwrap();
        assert_eq!(again.edited_at, saved.edited_at);
        let days = lib.writing_days("2026-12-01", "2026-12-31").unwrap();
        assert_eq!((days.len(), days[0].added), (1, 3));
    }

    #[test]
    fn a_save_on_top_of_another_edit_merges() {
        let lib = library();
        let id = lib.add_text(ROOT, "One", &["First.", "Second."]);
        let base = lib.note(&id).unwrap().hash.unwrap();
        lib.save(&id, doc(&["First, changed.", "Second."]), Some(&base), None).unwrap();
        let saved = lib.save(&id, doc(&["First.", "Second.", "Third."]), Some(&base), None).unwrap();
        assert!(!saved.conflict);
        assert_eq!(text::plain(&saved.merged.unwrap()), "First, changed.\nSecond.\nThird.");
        assert_eq!(lib.text(&id), "First, changed.\nSecond.\nThird.");
    }

    #[test]
    fn what_is_written_during_a_merge_goes_on_top_of_it() {
        let lib = library();
        let id = lib.add_text(ROOT, "One", &["First.", "Second.", "Third."]);
        let base = lib.note(&id).unwrap().hash;
        lib.save(&id, doc(&["First.", "Second, changed.", "Third."]), base.as_deref(), None).unwrap();
        let mut last = lib.save(&id, doc(&["First. And", "Second.", "Third."]), base.as_deref(), None).unwrap();
        // The page is never shown what came of it, because somebody writes on all the time.
        for words in ["First. And more", "First. And more words"] {
            assert!(last.merged.is_some() && !last.conflict);
            last = lib.save(&id, doc(&[words, "Second.", "Third."]), last.sent.as_deref(), None).unwrap();
        }
        assert_eq!(lib.text(&id), "First. And more words\nSecond, changed.\nThird.");
        assert_eq!(text::plain(&last.merged.unwrap()), lib.text(&id));
        assert!(!last.conflict && lib.revisions(&id).unwrap().iter().all(|version| version.reason != "conflict"));
        // Without a merge there is nothing to name.
        assert!(lib.save(&id, doc(&["New."]), Some(&last.hash), None).unwrap().sent.is_none());
    }

    #[test]
    fn a_clash_keeps_the_other_version_in_the_history() {
        let lib = library();
        let id = lib.add_text(ROOT, "One", &["He ran."]);
        let base = lib.note(&id).unwrap().hash.unwrap();
        lib.save(&id, doc(&["He walked."]), Some(&base), None).unwrap();
        let saved = lib.save(&id, doc(&["He crawled."]), Some(&base), None).unwrap();
        assert!(saved.conflict);
        assert_eq!(lib.text(&id), "He crawled.");
        let versions = lib.revisions(&id).unwrap();
        let old = lib.revision(&versions[0].id).unwrap();
        assert_eq!((versions[0].reason.as_str(), text::plain(&old).as_str()), ("conflict", "He walked."));

        // An editor whose starting point is unknown never overwrites silently.
        lib.save(&id, doc(&["He flew."]), Some("unknown"), None).unwrap();
        assert_eq!(text::plain(&lib.revision(&lib.revisions(&id).unwrap()[0].id).unwrap()), "He crawled.");
    }

    #[test]
    fn follows_links_and_files() {
        let lib = library();
        let mai = lib.add(ROOT, "Mai");
        let content = json!({"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"text","text":"Mai","marks":[{"type":"link","attrs":{"href":format!("note:{mai}")}}]}]},
            {"type":"figure","attrs":{"file":"abc"}}]});
        let id = lib.add(ROOT, "One");
        lib.save(&id, content, lib.note(&id).unwrap().hash.as_deref(), None).unwrap();
        let db = lib.read().unwrap();
        let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count("SELECT COUNT(*) FROM links"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM file_uses"), 1);
    }
}
