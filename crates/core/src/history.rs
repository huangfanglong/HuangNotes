//! Earlier versions of a note.

use huangnotes_doc::diff::{DiffBlock, diff};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

use crate::content::{body, files_of_any_kind, seal_name};
use crate::error::{Error, Result};
use crate::ids::{Versions, new_id, now_ms};
use crate::library::{Entity, Library, Write, exists};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub id: String,
    pub at: i64,
    pub reason: String,
    pub label: String,
    pub title: String,
    pub words: u32,
}

/// Why a version was kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    /// Taken while writing.
    Auto,
    /// Saved by the writer.
    Saved,
    /// Before a large part of the text went away.
    Cut,
    /// Before an older version was brought back.
    Restore,
    /// Before a replacement across the book.
    Replace,
    /// The version that lost when two devices changed the same words.
    Conflict,
}

impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Reason::Auto => "auto",
            Reason::Saved => "saved",
            Reason::Cut => "cut",
            Reason::Restore => "restore",
            Reason::Replace => "replace",
            Reason::Conflict => "conflict",
        }
    }
}

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

impl Library {
    pub fn revisions(&self, note: &str) -> Result<Vec<Revision>> {
        let db = self.read()?;
        let mut query = db.prepare_cached(
            "SELECT id, at, reason, label, title, words FROM revisions
             WHERE note_id = ? AND deleted = 0 ORDER BY at DESC, clock DESC",
        )?;
        let rows = query.query_map([note], |r| {
            Ok(Revision {
                id: r.get(0)?,
                at: r.get(1)?,
                reason: r.get(2)?,
                label: r.get(3)?,
                title: r.get(4)?,
                words: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The content of one version.
    pub fn revision(&self, id: &str) -> Result<Value> {
        Ok(self.load_revision(&*self.read()?, id)?.1)
    }

    pub(crate) fn load_revision(&self, db: &rusqlite::Connection, id: &str) -> Result<(String, Value)> {
        let (note, bytes, sealed): (String, Vec<u8>, bool) = db
            .query_row("SELECT note_id, body, sealed FROM revisions WHERE id = ? AND deleted = 0", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or_else(|| Error::invalid("That version is no longer in the history."))?;
        let content = self.open_body(&note, &bytes, sealed)?;
        Ok((note, content))
    }

    /// What changed from a version to the note as it is now.
    pub fn compare(&self, id: &str) -> Result<Vec<DiffBlock>> {
        let db = self.read()?;
        let (note, old) = self.load_revision(&db, id)?;
        let now = self.load(&db, &note)?.ok_or(Error::NoSuchNote)?.0;
        Ok(diff(&old, &now))
    }

    /// Keeps the note as it is now, under a name if there is one.
    pub fn keep(&self, note: &str, label: &str) -> Result<()> {
        self.write(|w| {
            exists(&w.tx, note)?;
            w.keep_version(note, Reason::Saved, label.trim())?;
            Ok(())
        })
    }

    pub fn label_revision(&self, id: &str, label: &str) -> Result<()> {
        self.write(|w| {
            w.tx.execute(
                "UPDATE revisions SET label = ?, clock = ? WHERE id = ? AND deleted = 0",
                params![label.trim(), w.stamp(), id],
            )?;
            w.mark(Entity::Revision, id)
        })
    }

    pub fn delete_revision(&self, id: &str) -> Result<()> {
        self.write(|w| w.drop_version(id))
    }

    /// Brings a version back. The present text joins the history first.
    pub fn restore_revision(&self, id: &str) -> Result<()> {
        self.write(|w| {
            let (note, content) = self.load_revision(&w.tx, id)?;
            exists(&w.tx, &note)?;
            w.keep_version(&note, Reason::Restore, "")?;
            w.put_content(&note, &content)
        })
    }
}

impl Write<'_> {
    /// Copies the present content into the history, unless its newest version
    /// is the same.
    pub fn keep_version(&self, note: &str, reason: Reason, label: &str) -> Result<()> {
        let Some(now) = body(&self.tx, note)? else { return Ok(()) };
        let versions = now.versions.to_text();
        let newest: Option<(String, String)> = self
            .tx
            .prepare_cached(
                "SELECT id, versions FROM revisions WHERE note_id = ? AND deleted = 0 ORDER BY at DESC, clock DESC LIMIT 1",
            )?
            .query_row([note], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let clock = self.stamp();
        if let Some((id, _)) = newest.filter(|(_, v)| *v == versions) {
            // Already there. Saving by hand only makes it stay.
            if reason == Reason::Saved {
                self.tx.execute(
                    "UPDATE revisions SET reason = 'saved', label = CASE WHEN ?1 = '' THEN label ELSE ?1 END, clock = ?2 WHERE id = ?3",
                    params![label, clock, id],
                )?;
                self.mark(Entity::Revision, &id)?;
            }
            return Ok(());
        }
        let id = new_id();
        self.tx
            .prepare_cached(
                "INSERT INTO revisions (id, note_id, at, reason, label, title, words, body, sealed, versions, clock)
                 SELECT ?1, id, ?2, ?3, ?4, title, words, ?5, ?6, ?7, ?8 FROM notes WHERE id = ?9",
            )?
            .execute(params![id, now_ms(), reason.name(), label, now.bytes, now.sealed, versions, clock, note])?;
        // It shows what its content shows, which is what every other device finds in it. The cover
        // and how a text is set have nothing to do with versions.
        let owner = format!("revision {id}");
        match self.lib.load(&self.tx, note) {
            Ok(content) => {
                let shown = content.map(|(content, _)| files_of_any_kind(&content)).unwrap_or_default();
                self.put_file_uses(&owner, &shown)?;
            }
            // Then it is at least one of those that the note shows.
            Err(Error::Locked) => {
                self.tx
                    .prepare_cached("INSERT OR IGNORE INTO file_uses SELECT hash, ? FROM file_uses WHERE owner = ?")?
                    .execute([&owner, note])?;
            }
            Err(e) => return Err(e),
        }
        self.mark(Entity::Revision, &id)?;
        if reason == Reason::Auto {
            self.thin_out(note)?;
        }
        Ok(())
    }

    /// Called before a save replaces the content: keeps a version every ten
    /// minutes of writing, and always before much of the text disappears.
    pub fn keep_version_if_due(&self, note: &str, words: u32, next: u32) -> Result<()> {
        let lost = words.saturating_sub(next);
        if lost >= 100 && lost * 10 >= words * 3 {
            return self.keep_version(note, Reason::Cut, "");
        }
        let (latest, created): (Option<i64>, i64) = self
            .tx
            .prepare_cached(
                "SELECT (SELECT MAX(at) FROM revisions WHERE note_id = n.id AND deleted = 0), created_at FROM notes n WHERE id = ?",
            )?
            .query_row([note], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if now_ms() - latest.unwrap_or(created) >= 10 * MINUTE && words > 0 {
            self.keep_version(note, Reason::Auto, "")?;
        }
        Ok(())
    }

    /// Automatic versions grow sparser with age: all for two days, one an hour
    /// for a month, then one a day. Named and special ones all stay.
    fn thin_out(&self, note: &str) -> Result<()> {
        let auto: Vec<(String, i64)> = self
            .tx
            .prepare_cached(
                "SELECT id, at FROM revisions WHERE note_id = ? AND deleted = 0 AND reason = 'auto' AND label = '' ORDER BY at DESC",
            )?
            .query_map([note], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for id in surplus(&auto, now_ms()) {
            self.drop_version(&id)?;
        }
        Ok(())
    }

    fn drop_version(&self, id: &str) -> Result<()> {
        self.tx.execute(
            "UPDATE revisions SET deleted = 1, body = x'', title = '', label = '', clock = ? WHERE id = ?",
            params![self.stamp(), id],
        )?;
        self.tx.execute("DELETE FROM file_uses WHERE owner = ?", [format!("revision {id}")])?;
        self.mark(Entity::Revision, id)
    }

    /// Encrypts or decrypts the whole history of a note.
    pub fn protect_versions(&self, note: &str, on: bool) -> Result<()> {
        let key = self.lib.key().ok_or(Error::Locked)?;
        let all: Vec<(String, Vec<u8>)> = self
            .tx
            .prepare("SELECT id, body FROM revisions WHERE note_id = ? AND deleted = 0 AND sealed <> ?")?
            .query_map(params![note, on], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, bytes) in all {
            let bytes = if on {
                key.seal(&seal_name(note), &bytes)
            } else {
                key.open(&seal_name(note), &bytes).ok_or(Error::Locked)?
            };
            self.tx.execute(
                "UPDATE revisions SET body = ?, sealed = ?, title = '', clock = ? WHERE id = ?",
                params![bytes, on, self.stamp(), id],
            )?;
            self.mark(Entity::Revision, &id)?;
        }
        Ok(())
    }

    /// The best known text that both sides grew out of.
    pub fn common_base(&self, note: &str, a: &Versions, b: &Versions) -> Result<Option<Value>> {
        let mut query = self.tx.prepare_cached(
            "SELECT versions, body FROM bases WHERE note_id = ?1
             UNION ALL
             SELECT versions, body FROM revisions WHERE note_id = ?1 AND deleted = 0 AND sealed = 0",
        )?;
        let mut rows = query.query([note])?;
        let mut best: Option<(u64, Vec<u8>)> = None;
        while let Some(row) = rows.next()? {
            let versions = Versions::parse(&row.get::<_, String>(0)?);
            let age = versions.total();
            if a.contains(&versions) && b.contains(&versions) && best.as_ref().is_none_or(|(known, _)| age > *known) {
                best = Some((age, row.get(1)?));
            }
        }
        best.map(|(_, bytes)| crate::content::decode(&bytes)).transpose()
    }
}

/// Which of the automatic versions, newest first, are no longer needed.
fn surplus(versions: &[(String, i64)], now: i64) -> Vec<String> {
    let mut last_slot = None;
    versions
        .iter()
        .filter(|(_, at)| {
            let age = now - at;
            let slot = match age {
                _ if age < 2 * DAY => return false,
                _ if age < 30 * DAY => (0, at / HOUR),
                _ => (1, at / DAY),
            };
            last_slot.replace(slot) == Some(slot)
        })
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ROOT;
    use crate::library::testing::*;
    use huangnotes_doc::text::plain;

    #[test]
    fn restores_a_version_and_keeps_the_present_one() {
        let lib = library();
        let id = lib.add_text(ROOT, "One", &["Old."]);
        lib.keep(&id, "First draft").unwrap();
        lib.save(&id, doc(&["New."]), lib.note(&id).unwrap().hash.as_deref(), None).unwrap();
        let versions = lib.revisions(&id).unwrap();
        assert_eq!((versions.len(), versions[0].label.as_str()), (1, "First draft"));
        lib.restore_revision(&versions[0].id).unwrap();
        assert_eq!(lib.text(&id), "Old.");
        let versions = lib.revisions(&id).unwrap();
        assert_eq!(plain(&lib.revision(&versions[0].id).unwrap()), "New.");
    }

    #[test]
    fn keeps_a_version_before_a_large_cut() {
        let lib = library();
        let long = "word ".repeat(400);
        let id = lib.add_text(ROOT, "One", &[&long, "End."]);
        lib.save(&id, doc(&["End."]), lib.note(&id).unwrap().hash.as_deref(), None).unwrap();
        let versions = lib.revisions(&id).unwrap();
        assert_eq!((versions[0].reason.as_str(), versions[0].words), ("cut", 401));
    }

    #[test]
    fn the_same_text_is_kept_once() {
        let lib = library();
        let id = lib.add_text(ROOT, "One", &["Text."]);
        lib.keep(&id, "").unwrap();
        lib.keep(&id, "Named later").unwrap();
        let versions = lib.revisions(&id).unwrap();
        assert_eq!((versions.len(), versions[0].label.as_str()), (1, "Named later"));
    }

    #[test]
    fn old_automatic_versions_thin_out() {
        let now = 1_000 * DAY;
        let at = |ago: i64| (format!("{ago}"), now - ago);
        let versions = [
            at(HOUR),
            at(HOUR + 10 * MINUTE),
            at(3 * DAY),
            at(3 * DAY + 10 * MINUTE),
            at(3 * DAY + 2 * HOUR),
            at(40 * DAY),
            at(40 * DAY + 5 * HOUR),
            at(41 * DAY),
        ];
        let gone = surplus(&versions, now);
        // Two of an hour and two of a day: the older of each pair goes.
        assert_eq!(gone.len(), 1 + usize::from(((now - 40 * DAY) / DAY) == (now - 40 * DAY - 5 * HOUR) / DAY));
        assert!(!gone.contains(&format!("{HOUR}")));
    }
}
