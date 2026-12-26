//! What is thrown away stays in the trash for 15 days. Then it is deleted for
//! good without anyone looking, so a device first makes sure that the time is
//! really up and that the note isn't needed after all.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::error::Result;
use crate::ids::{now_ms, time_of};
use crate::library::{Library, Write};
use crate::notes::{knew_place, trash_group};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// How long a note stays in the trash.
const KEEP: i64 = 15 * DAY;
/// A device deletes nothing before it has known for this long that the time is
/// nearly up. By then a wrong date has been noticed, and whoever put back a
/// backup had time to look into its trash. A little less than a day, so that
/// nothing stays longer for someone who writes at the same hour every evening.
const NOTICE: i64 = 20 * HOUR;
/// Notes that are deleted in one go. Whoever is writing waits that long to save.
const STEP: usize = 100;
/// The local setting that remembers since when a device has known.
pub(crate) const NOTICED: &str = "trashNoticed";

/// Since when a note has been in the trash. The stamp from that moment never
/// runs back, so it tells better if the computer had a date in the past. If it
/// lies ahead, some device had a date in the future.
pub(crate) fn since(trashed_at: i64, stamp: &str, now: i64) -> i64 {
    time_of(stamp).filter(|at| *at <= now).map_or(trashed_at, |at| at.max(trashed_at))
}

/// When a note leaves the trash by itself.
pub(crate) fn goes_at(trashed_at: i64, stamp: &str) -> i64 {
    since(trashed_at, stamp, now_ms()) + KEEP
}

impl Library {
    /// Deletes for good what has been in the trash for 15 days. To be called now
    /// and then, while nothing that other devices did is still unknown here.
    /// Returns how many notes went.
    pub fn clear_trash(&self) -> Result<usize> {
        self.clear_trash_at(now_ms())
    }

    pub(crate) fn clear_trash_at(&self, now: i64) -> Result<usize> {
        let before: BTreeMap<String, i64> =
            self.local(NOTICED)?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let mut noticed = BTreeMap::new();
        let mut gone = 0;
        for (root, end) in self.trash_ends(now)? {
            if now < end - DAY {
                continue;
            }
            // One from the future was made while the date was wrong.
            let first = before.get(&root).copied().filter(|at| *at <= now).unwrap_or(now);
            if now >= end && now - first >= NOTICE {
                gone += self.expire(&root)?;
            } else {
                noticed.insert(root, first);
            }
        }
        if noticed != before {
            let value = if noticed.is_empty() { Value::Null } else { serde_json::to_value(noticed)? };
            self.set_local(NOTICED, &value)?;
        }
        Ok(gone)
    }

    /// When the time is up for each thing that was thrown away, with all that
    /// went along.
    fn trash_ends(&self, now: i64) -> Result<HashMap<String, i64>> {
        let db = self.read()?;
        let mut query = db.prepare_cached(
            "SELECT trash_root, trashed_at, state_clock FROM notes
             WHERE trash_root IS NOT NULL AND trashed_at IS NOT NULL AND purged = 0",
        )?;
        let mut ends = HashMap::new();
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let stamp: String = row.get(2)?;
            let end = since(row.get(1)?, &stamp, now) + KEEP;
            ends.entry(row.get(0)?).and_modify(|last: &mut i64| *last = end.max(*last)).or_insert(end);
        }
        Ok(ends)
    }

    fn expire(&self, root: &str) -> Result<usize> {
        let mut gone = 0;
        loop {
            let step = self.write(|w| {
                w.put_back(root)?;
                let mut group = trash_group(&w.tx, root)?;
                // Before anything is erased, for that takes places of the others along.
                if group.iter().any(|id| id == root) {
                    w.note_places(&group)?;
                }
                // Once the first is gone, nobody can take out half of the rest.
                group.sort_by_key(|id| id != root);
                group.truncate(STEP);
                for id in &group {
                    w.expire(id)?;
                }
                Ok(group.len())
            })?;
            gone += step;
            if step < STEP {
                return Ok(gone);
            }
        }
    }
}

impl Write<'_> {
    /// Whether a note in the trash has a place that the device which threw it away
    /// didn't know, because another one moved it there meanwhile. For a note that
    /// only went along, a folder counts as well that is back since then.
    pub fn is_placed(&self, id: &str) -> Result<bool> {
        let mut query = self.tx.prepare_cached(
            "SELECT b.parent_id, b.clock, n.places, n.trash_root <> n.id AND p.state_clock > n.state_clock
             FROM notes n JOIN branches b ON b.note_id = n.id JOIN notes p ON p.id = b.parent_id
             WHERE n.id = ? AND b.deleted = 0 AND p.trashed_at IS NULL AND p.purged = 0",
        )?;
        let mut rows = query.query([id])?;
        while let Some(row) = rows.next()? {
            let (parent, clock, places): (String, String, Option<String>) = (row.get(0)?, row.get(1)?, row.get(2)?);
            if row.get(3)? || !knew_place(places.as_deref(), &parent, &clock) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Takes out of the trash what has its place in notes that aren't there, or no
    /// longer. What was thrown away by itself stays there, unless another device has
    /// put it in one of them. Returns what is back.
    pub fn bring_back(&self, mut folders: Vec<String>) -> Result<Vec<String>> {
        let mut inside = self.tx.prepare_cached(
            "SELECT b.note_id FROM branches b JOIN notes n ON n.id = b.note_id JOIN notes p ON p.id = b.parent_id
             WHERE b.parent_id = ? AND b.deleted = 0 AND n.trashed_at IS NOT NULL AND n.purged = 0
               AND p.trashed_at IS NULL AND p.purged = 0",
        )?;
        let mut back = Vec::new();
        while let Some(folder) = folders.pop() {
            let notes: Vec<String> = inside.query_map([&folder], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for note in notes {
                if self.is_placed(&note)? {
                    self.untrash(&note, &self.stamp())?;
                    folders.push(note.clone());
                    back.push(note);
                }
            }
        }
        Ok(back)
    }

    /// Takes notes that still have a place out of a trashed group. Another device
    /// moved them there without knowing that they went to the trash.
    fn put_back(&self, root: &str) -> Result<()> {
        loop {
            // Where a note was thrown away doesn't count, for sorting the folder on
            // another device is no reason to keep it. Neither does a folder that was in
            // the trash itself then, except for what only went along.
            let placed: Vec<String> = self
                .tx
                .prepare_cached(
                    "SELECT DISTINCT n.id FROM notes n JOIN branches b ON b.note_id = n.id JOIN notes p ON p.id = b.parent_id
                     WHERE n.trash_root = ? AND n.trashed_at IS NOT NULL AND n.purged = 0
                       AND b.deleted = 0 AND p.trashed_at IS NULL AND p.purged = 0 AND p.id IS NOT n.trash_parent
                       AND (n.id <> n.trash_root OR b.clock > n.state_clock OR p.state_clock < n.state_clock)",
                )?
                .query_map([root], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            if placed.is_empty() {
                return Ok(());
            }
            for id in &placed {
                self.untrash(id, &self.stamp())?;
            }
            self.bring_back(placed)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::*;
    use crate::{Options, Place, ROOT};

    #[test]
    fn the_trash_empties_itself_after_15_days() {
        let lib = library();
        let folder = lib.add(ROOT, "Folder");
        lib.add(&folder, "Inside");
        let later = lib.add(ROOT, "Later");
        lib.remove(&folder, ROOT).unwrap();
        let start = now_ms();
        let goes_at = lib.trash().unwrap()[0].goes_at;
        assert!((goes_at - start - KEEP).abs() < HOUR);
        assert_eq!(lib.note(&folder).unwrap().goes_at, Some(goes_at));
        assert_eq!(lib.note(&later).unwrap().goes_at, None);
        // As if three days had gone by in between.
        lib.remove(&later, ROOT).unwrap();
        lib.maintain(|db| {
            Ok(db.execute("UPDATE notes SET trashed_at = trashed_at + ? WHERE id = ?", (3 * DAY, &later))?)
        })
        .unwrap();

        for hours in (0..15 * 24).step_by(6) {
            assert_eq!(lib.clear_trash_at(start + hours * HOUR).unwrap(), 0, "after {hours} hours");
        }
        assert_eq!(lib.clear_trash_at(start + 15 * DAY + HOUR).unwrap(), 2);
        let left: Vec<String> = lib.trash().unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(left, ["Later"]);
        assert!(lib.note(&folder).is_err());
    }

    #[test]
    fn nothing_goes_before_a_day_of_notice() {
        let lib = library();
        let id = lib.add(ROOT, "One");
        lib.remove(&id, ROOT).unwrap();
        let start = now_ms();
        // The computer has a wrong date for an hour.
        for look in [400 * DAY, 400 * DAY + HOUR, DAY, 2 * DAY] {
            assert_eq!(lib.clear_trash_at(start + look).unwrap(), 0);
        }
        // It was off when the time ran out.
        for look in [30 * DAY, 30 * DAY + HOUR, 30 * DAY + 10 * HOUR] {
            assert_eq!(lib.clear_trash_at(start + look).unwrap(), 0);
        }
        // Whoever puts back a backup gets another day too.
        let copy = lib.dir.path().join("copy");
        lib.backup(&copy.join("library.db")).unwrap();
        let old = Library::open(&Options { dir: copy, device_file: lib.dir.path().join("other.json") }).unwrap();
        for library in [&old, &lib.lib] {
            let gone = library.clear_trash_at(start + 31 * DAY).unwrap();
            assert_eq!(gone, usize::from(library.device() == lib.device()));
        }
        assert_eq!(old.clear_trash_at(start + 32 * DAY).unwrap(), 1);
    }

    #[test]
    fn a_date_in_the_past_costs_no_time() {
        let lib = library();
        let id = lib.add(ROOT, "One");
        lib.remove(&id, ROOT).unwrap();
        // As if the clock of the computer had stood at 2019.
        lib.maintain(|db| Ok(db.execute("UPDATE notes SET trashed_at = 1546300800000 WHERE id = ?", [&id])?)).unwrap();
        let start = now_ms();
        assert!(lib.trash().unwrap()[0].goes_at > start + 14 * DAY);
        for day in [0, 1, 2, 14] {
            assert_eq!(lib.clear_trash_at(start + day * DAY).unwrap(), 0);
        }
        assert_eq!(lib.clear_trash_at(start + 15 * DAY + HOUR).unwrap(), 1);
    }

    #[test]
    fn a_large_folder_goes_step_by_step() {
        let lib = library();
        let folder = lib.add(ROOT, "Folder");
        let count = STEP * 2 + 10;
        for i in 0..count {
            lib.add(&folder, &format!("Note {i}"));
        }
        lib.remove(&folder, ROOT).unwrap();
        let start = now_ms();
        lib.clear_trash_at(start + 15 * DAY).unwrap();
        assert_eq!(lib.clear_trash_at(start + 16 * DAY).unwrap(), count + 1);
        assert!(lib.trash().unwrap().is_empty());
    }

    #[test]
    fn a_note_thrown_away_itself_doesnt_come_back_with_a_folder() {
        let lib = library();
        let (one, two) = (lib.add(ROOT, "One"), lib.add(ROOT, "Two"));
        let note = lib.add(&one, "Note");
        lib.place(&note, &two, &Place::Last).unwrap();
        lib.remove(&one, ROOT).unwrap();
        lib.remove(&note, &two).unwrap();
        lib.restore(&one).unwrap();
        assert!(lib.titles(&one).is_empty());
        let start = now_ms();
        lib.clear_trash_at(start + 15 * DAY).unwrap();
        assert_eq!(lib.clear_trash_at(start + 16 * DAY).unwrap(), 1);
        assert!(lib.titles(&one).is_empty());
    }
}
