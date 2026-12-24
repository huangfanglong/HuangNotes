//! Words written a day.

use rusqlite::params;
use serde::Serialize;

use crate::ROOT;
use crate::error::Result;
use crate::library::{Entity, Library, Write};
use crate::notes::first_parent;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Day {
    /// `2026-12-24`, in the writer's own time zone.
    pub day: String,
    /// The book the words went into, or empty.
    pub book: String,
    pub added: u32,
    pub removed: u32,
}

impl Library {
    /// Days in a range with anything written, over all devices.
    pub fn writing_days(&self, from: &str, to: &str) -> Result<Vec<Day>> {
        let db = self.read()?;
        let mut query = db.prepare_cached(
            "SELECT day, book, SUM(added), SUM(removed) FROM writing
             WHERE day BETWEEN ? AND ? GROUP BY day, book ORDER BY day, book",
        )?;
        let rows = query.query_map([from, to], |r| {
            Ok(Day { day: r.get(0)?, book: r.get(1)?, added: r.get(2)?, removed: r.get(3)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

impl Write<'_> {
    pub fn count_writing(&self, note: &str, day: &str, before: u32, after: u32) -> Result<()> {
        let valid = day.len() == 10 && day.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        if before == after || !valid {
            return Ok(());
        }
        let book = self.book_of(note)?.unwrap_or_default();
        self.tx
            .prepare_cached(
                "INSERT INTO writing VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT DO UPDATE SET
                   added = added + excluded.added, removed = removed + excluded.removed, clock = excluded.clock",
            )?
            .execute(params![
                day,
                self.lib.device(),
                book,
                after.saturating_sub(before),
                before.saturating_sub(after),
                self.stamp()
            ])?;
        self.mark(Entity::Writing, &format!("{day}/{}/{book}", self.lib.device()))
    }

    pub fn book_of(&self, note: &str) -> Result<Option<String>> {
        let mut at = Some(note.to_owned());
        for _ in 0..200 {
            let Some(id) = at.filter(|id| id != ROOT) else { break };
            let kind: String = self.tx.query_row("SELECT kind FROM notes WHERE id = ?", [&id], |r| r.get(0))?;
            if kind == "book" {
                return Ok(Some(id));
            }
            at = first_parent(&self.tx, &id)?;
        }
        Ok(None)
    }
}
