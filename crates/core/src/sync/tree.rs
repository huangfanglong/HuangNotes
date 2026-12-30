//! Repairs to the tree after changes from several devices came together.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension};

use crate::ROOT;
use crate::db::set_kv;
use crate::error::Result;
use crate::library::{Place, Write};
use crate::notes::{first_parent, is_live};

/// Where notes are remembered whose place has to be checked once everything has arrived.
fn unsettled(remote: i64) -> (String, String) {
    (format!("unsettled:{remote}:"), format!("unsettled:{remote};"))
}

/// Whether nothing of what arrived from a remote is left to be checked.
pub(super) fn is_settled(db: &Connection, remote: i64) -> Result<bool> {
    let (begin, end) = unsettled(remote);
    Ok(!db.prepare_cached("SELECT 1 FROM kv WHERE key > ? AND key < ?")?.exists([begin, end])?)
}

impl Write<'_> {
    /// Remembers notes that arrived from a remote, for `settle`. They are written down together
    /// with what arrived: the connection can break before the rest is there, somebody can pause
    /// the sync, or the app is closed.
    pub(super) fn settle_later(&self, remote: i64, notes: &BTreeSet<String>) -> Result<()> {
        let (begin, _) = unsettled(remote);
        notes.iter().try_for_each(|note| set_kv(&self.tx, &format!("{begin}{note}"), ""))
    }

    /// Checks the places of all notes that arrived from a remote since the last time. Before
    /// everything has arrived it would see notes without a place whose place is still to come.
    pub(super) fn settle(&self, remote: i64) -> Result<Vec<String>> {
        let (begin, end) = unsettled(remote);
        let notes = self
            .tx
            .prepare_cached("DELETE FROM kv WHERE key > ?1 AND key < ?2 RETURNING substr(key, length(?1) + 1)")?
            .query_map([begin, end], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        self.settle_tree(&notes)
    }

    /// Makes sure that every live note among those given, and every live note
    /// inside a trashed one, can be reached from the top. Notes are visited in
    /// a fixed order, so devices with the same state repair it the same way.
    fn settle_tree(&self, check: &BTreeSet<String>) -> Result<Vec<String>> {
        let mut todo = check.clone();
        for id in check {
            let row: Option<(bool, bool, Option<String>)> = self
                .tx
                .prepare_cached(
                    "SELECT n.trashed_at IS NOT NULL AND n.purged = 0, COALESCE(c.clock > n.state_clock, 0), n.trash_root
                     FROM notes n LEFT JOIN contents c ON c.note_id = n.id WHERE n.id = ?",
                )?
                .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?;
            let Some((true, edited_later, root)) = row else {
                todo.extend(self.live_children(id)?);
                todo.extend(self.bring_back(vec![id.clone()])?);
                continue;
            };
            let placed = self.is_placed(id)?;
            if !placed && !edited_later {
                todo.extend(self.live_children(id)?);
            } else if !placed && root.as_deref() == Some(id) {
                // Written in after another device threw it away: writing wins.
                self.restore(id)?;
            } else {
                self.untrash(id, &self.stamp())?;
                todo.extend(self.bring_back(vec![id.clone()])?);
            }
        }
        for id in &todo {
            self.cut_loops(id)?;
        }
        let mut recovered = Vec::new();
        for id in todo {
            let arrived: bool =
                self.tx.prepare_cached("SELECT 1 FROM notes WHERE id = ? AND title_clock <> ''")?.exists([&id])?;
            if id == ROOT || !arrived || !is_live(&self.tx, &id)? || self.reaches_root(&id)? {
                continue;
            }
            let top = self.top_of(&id)?;
            self.place(&top, ROOT, &Place::Last)?;
            recovered.push(top);
        }
        Ok(recovered)
    }

    fn live_children(&self, id: &str) -> Result<Vec<String>> {
        let live = is_live(&self.tx, id)?;
        if live {
            return Ok(Vec::new());
        }
        Ok(self
            .tx
            .prepare_cached(
                "SELECT b.note_id FROM branches b JOIN notes n ON n.id = b.note_id
                 WHERE b.parent_id = ? AND b.deleted = 0 AND n.trashed_at IS NULL AND n.purged = 0",
            )?
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    fn reaches_root(&self, id: &str) -> Result<bool> {
        Ok(self
            .tx
            .prepare_cached(
                "WITH RECURSIVE up(id) AS (
                   SELECT ?1 UNION
                   SELECT b.parent_id FROM branches b JOIN up ON b.note_id = up.id JOIN notes n ON n.id = b.parent_id
                   WHERE b.deleted = 0 AND n.trashed_at IS NULL AND n.purged = 0)
                 SELECT 1 FROM up WHERE id = ?2",
            )?
            .exists([id, ROOT])?)
    }

    /// The highest note above one that can't be reached.
    fn top_of(&self, id: &str) -> Result<String> {
        let (mut at, mut passed) = (id.to_owned(), HashSet::new());
        while let Some(parent) = first_parent(&self.tx, &at)? {
            if passed.insert(parent.clone()) {
                at = parent;
            } else {
                // Notes above are inside each other, though none of them is to be checked: an
                // older version left them so. Without this it would go round for ever.
                self.cut_loops(&parent)?;
                passed.clear();
            }
        }
        Ok(at)
    }

    /// Two devices may each have put one note inside the other. Of the places
    /// that close such a loop, the one made last goes.
    fn cut_loops(&self, id: &str) -> Result<()> {
        while let Some(places) = self.find_loop(id)? {
            let Some((_, parent, note)) = places.into_iter().max() else { break };
            self.unplace(&note, &parent)?;
        }
        Ok(())
    }

    /// The places on a way up from a note back to itself, as (clock, parent, note).
    fn find_loop(&self, id: &str) -> Result<Option<Vec<(String, String, String)>>> {
        let mut parents =
            self.tx.prepare_cached("SELECT parent_id, clock FROM branches WHERE note_id = ? AND deleted = 0")?;
        // For each note seen, the place below it on the way there.
        let mut below: HashMap<String, (String, String)> = HashMap::new();
        let mut stack = vec![id.to_owned()];
        while let Some(note) = stack.pop() {
            let above: Vec<(String, String)> =
                parents.query_map([&note], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            for (parent, clock) in above {
                if parent == id {
                    let mut places = vec![(clock, parent, note.clone())];
                    let mut at = note;
                    while at != id {
                        let (child, clock) = below[&at].clone();
                        places.push((clock, at, child.clone()));
                        at = child;
                    }
                    return Ok(Some(places));
                }
                if !below.contains_key(&parent) {
                    below.insert(parent.clone(), (note.clone(), clock));
                    stack.push(parent);
                }
            }
        }
        Ok(None)
    }
}
