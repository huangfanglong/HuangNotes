//! Copying, cutting and pasting, between sheets and with other programs.

use std::cell::{Cell as Count, RefCell};

use huangnotes_base::time;

use crate::address::{Position, Range};
use crate::clipboard::{Copied, Parcel, read_foreign, unify, write_html, write_text};
use crate::edits::{Block, landing, move_cells, paste_cells, reach};
use crate::selection::{Selection, Whole};
use crate::sheet::{Cut, Sheet};

/// Copied cells in the forms that the clipboard gets.
pub struct Offer {
    pub text: String,
    pub html: String,
    /// For this app.
    pub parcel: String,
}

thread_local! {
    /// The text and the parcel of what was copied last, for when a clipboard gives only text
    /// and HTML back.
    static LAST: RefCell<Option<(String, Parcel)>> = const { RefCell::new(None) };
    static COUNT: Count<u64> = const { Count::new(0) };
}

/// A name that no other parcel has.
fn new_id() -> String {
    let count = COUNT.get() + 1;
    COUNT.set(count);
    format!("{} {count}", time::now())
}

impl Sheet {
    /// Whole rows and columns end with the last cell that is in use.
    fn copied(&self) -> Range {
        let range = self.range();
        let whole = self.selection.whole;
        if whole.is_none() {
            return range;
        }
        let Some(used) = self.table.used() else { return Range::from(range.start()) };
        let bottom = range.bottom.min(used.bottom).max(range.top);
        let right = range.right.min(used.right).max(range.left);
        Range {
            bottom: if whole == Some(Whole::Rows) { range.bottom } else { bottom },
            right: if whole == Some(Whole::Columns) { range.right } else { right },
            ..range
        }
    }

    pub(crate) fn copy(&mut self, cut: bool) -> Offer {
        let range = self.copied();
        let copied = |row: i32| {
            let at = (range.left..=range.right).map(|col| Position::new(row, col));
            at.map(|at| Copied { cell: self.table.cell(at).cloned(), shown: self.table.shown(at) }).collect()
        };
        let rows: Vec<Vec<Copied>> = (range.top..=range.bottom).map(copied).collect();
        let (text, html) = (write_text(&rows), write_html(&rows));
        let rows = rows.into_iter().map(|row| row.into_iter().map(|copied| copied.cell).collect()).collect();
        let parcel = Parcel { id: new_id(), block: Block { rows, from: Some(range.start()) } };
        self.cut = (cut && !self.is_readonly()).then(|| Cut { range, id: parcel.id.clone() });
        let offer = Offer { html, parcel: parcel.write(), text };
        LAST.set(Some((unify(&offer.text), parcel)));
        offer
    }

    /// Pastes what other programs understand as well. If that is what was copied here last,
    /// formulas come along.
    pub(crate) fn paste_foreign(&mut self, html: &str, text: &str) {
        let last = LAST.with_borrow(|last| {
            let (copied, parcel) = last.as_ref()?;
            (!html.is_empty() && unify(text) == *copied).then(|| parcel.clone())
        });
        if let Some(parcel) = last {
            self.paste_parcel(parcel);
        } else if let Some(block) = read_foreign(html, text) {
            self.paste(&block);
        }
    }

    pub(crate) fn paste_parcel(&mut self, parcel: Parcel) {
        let Some(Cut { range, .. }) = self.cut.take_if(|cut| cut.id == parcel.id) else {
            return self.paste(&parcel.block);
        };
        let to = self.range().start();
        let end = Position::new(to.row + range.height() - 1, to.col + range.width() - 1);
        let after = Selection::over(Range::span(to, end));
        if self.change(after, |draft| move_cells(draft, range, to)) {
            self.select_and_show(after, after.active);
        }
    }

    fn paste(&mut self, block: &Block) {
        let whole = self.selection.whole;
        let mut target = reach(&self.table, self.range(), whole);
        // Several rows go into a whole column once. Only a single one repeats.
        if whole.is_some_and(|whole| whole != Whole::Rows) && block.rows.len() > 1 {
            target.bottom = target.top;
        }
        if whole.is_some_and(|whole| whole != Whole::Columns) && block.rows.iter().any(|cells| cells.len() > 1) {
            target.right = target.left;
        }
        let range = landing(block, target);
        let after = Selection::over(range);
        self.change(after, |draft| paste_cells(draft, block, range));
        self.select_and_show(after, after.active);
    }
}
