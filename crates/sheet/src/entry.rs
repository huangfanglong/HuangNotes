//! Typing into a cell, in the grid or in the bar above it.

use std::borrow::Cow;
use std::ops::Range;

use rune::TextEdit;

use crate::address::{Position, Range as Cells};
use crate::edits::{reach, type_text};
use crate::lexer::is_formula;
use crate::selection::{Direction, Selection, edge, step};
use crate::sheet::Sheet;
use crate::typing::{mentioned, name_of, takes_reference, toggle_fixed};

/// The two fields to type in: over the cell itself, and in the bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Cell,
    Bar,
}

/// The reference that pointing at cells put into the formula last.
#[derive(Clone, Copy, Debug)]
pub struct Pointed {
    pub target: Selection,
    start: usize,
    end: usize,
}

#[derive(Default)]
pub struct Entry {
    /// The cell that is written to, if one is.
    pub cell: Option<Position>,
    pub text: String,
    /// Begun by typing over a cell: arrow keys finish it instead of moving the caret.
    pub quick: bool,
    pub pointed: Option<Pointed>,
    /// The field that has the caret.
    pub place: Place,
    /// Always has the focus while the grid is used. It is empty until something is typed,
    /// so no key is lost, whether it comes from a keyboard or from an input method.
    pub over: TextEdit,
    pub bar: TextEdit,
    /// Where the caret belongs after the text was changed from here.
    caret: Option<usize>,
    /// Unfinished text may have been stored, so how it ends has to be stored too.
    reported: bool,
}

impl Entry {
    pub fn is_open(&self) -> bool {
        self.cell.is_some()
    }

    pub fn field(&self) -> &TextEdit {
        match self.place {
            Place::Cell => &self.over,
            Place::Bar => &self.bar,
        }
    }

    pub fn field_mut(&mut self) -> &mut TextEdit {
        match self.place {
            Place::Cell => &mut self.over,
            Place::Bar => &mut self.bar,
        }
    }

    /// The part of the text that is selected, which is where the caret is or its end.
    fn selected(&self) -> Range<usize> {
        let (start, end) = self.field().range();
        if self.text.get(start..end).is_some() { start..end } else { self.text.len()..self.text.len() }
    }

    /// The text with something else in place of a part, and where that ends.
    fn with(&self, part: Range<usize>, word: &str) -> (String, usize) {
        let mut text = self.text.clone();
        text.replace_range(part.clone(), word);
        (text, part.start + word.len())
    }

    /// The text with what an input method is still putting together.
    fn shown(&self) -> Cow<'_, str> {
        match self.field().preedit() {
            Some((word, _)) if !word.is_empty() => self.with(self.selected(), word).0.into(),
            _ => (&self.text).into(),
        }
    }

    /// Cells the formula mentions, for outlining them.
    pub fn mentioned(&self) -> Vec<Cells> {
        if self.is_open() { mentioned(&self.text) } else { Vec::new() }
    }

    /// Shows the text in both fields, or without an entry that of the cell in the bar.
    pub fn sync(&mut self, stored: &str) {
        let (over, bar) = if self.cell.is_some() { (&self.text[..], &self.text[..]) } else { ("", stored) };
        // Setting the same text again would end what an input method is composing.
        for (field, text) in [(&mut self.over, over), (&mut self.bar, bar)] {
            if field.text != text {
                field.replace_text(text);
            }
        }
        if let Some(caret) = self.caret.take() {
            self.field_mut().set_caret(caret);
        }
    }

    /// Whether something was reported before.
    fn close(&mut self) -> bool {
        self.cell = None;
        self.text.clear();
        self.pointed = None;
        self.caret = None;
        std::mem::take(&mut self.reported)
    }
}

impl Sheet {
    /// Half a formula isn't worth keeping, but half a sentence is.
    pub(crate) fn unsaved(&self) -> Option<(Position, Cow<'_, str>)> {
        let cell = self.entry.cell?;
        let text = self.entry.shown();
        (!is_formula(&text) && text != "=").then_some((cell, text))
    }

    /// Somebody changed the text in a field.
    pub(crate) fn typed(&mut self, place: Place) {
        self.entry.place = place;
        if place == Place::Cell {
            self.begin(Some(""), true);
        }
        if self.entry.is_open() {
            self.write(self.entry.field().text.clone());
        }
    }

    /// The caret was put into the bar.
    pub(crate) fn begin_in_bar(&mut self) {
        if self.begin(None, false) {
            // It stays where it was put.
            self.entry.caret = None;
        }
        self.entry.quick = false;
    }

    /// Starts writing, over the cell or with what it holds.
    pub(crate) fn begin(&mut self, text: Option<&str>, quick: bool) -> bool {
        if self.is_readonly() || self.entry.is_open() {
            return false;
        }
        let active = self.selection.active;
        let entry = &mut self.entry;
        entry.cell = Some(active);
        entry.text = text.unwrap_or_else(|| self.table.text(active)).to_owned();
        entry.quick = quick;
        entry.pointed = None;
        entry.caret = text.is_none().then_some(entry.text.len());
        self.reveal(active, None);
        true
    }

    /// The field holds this text now.
    pub(crate) fn write(&mut self, text: String) {
        self.entry.text = text;
        self.entry.pointed = None;
        if self.unsaved().is_some() || self.entry.reported {
            self.entry.reported = true;
            self.report();
        }
    }

    fn put(&mut self, text: String, caret: usize) {
        self.write(text);
        self.entry.caret = Some(caret);
    }

    /// Puts something where the caret is, like a line break.
    pub(crate) fn insert(&mut self, text: &str) {
        let (whole, caret) = self.entry.with(self.entry.selected(), text);
        self.put(whole, caret);
    }

    pub(crate) fn cancel(&mut self) {
        if self.entry.close() {
            self.report();
        }
    }

    /// Keeps what was typed, together with what an input method still holds. Call it before
    /// the sheet is read for the last time.
    pub fn finish(&mut self) {
        if self.entry.field_mut().finish_composition() {
            if !self.entry.is_open() {
                self.begin(Some(""), true);
            }
            self.write(self.entry.field().text.clone());
        }
        self.commit(false);
        self.sync();
    }

    /// Keeps what was typed, in all selected cells if `everywhere` is set.
    pub(crate) fn commit(&mut self, everywhere: bool) {
        let Some(cell) = self.entry.cell else { return };
        let text = std::mem::take(&mut self.entry.text);
        let reported = self.entry.close();
        let range = if everywhere { reach(&self.table, self.range(), self.selection.whole) } else { Cells::from(cell) };
        let is_same = range.is_cell() && text == self.table.text(cell);
        let changed = !is_same && self.change(self.selection, |draft| type_text(draft, range, &text, cell));
        if !changed && reported {
            self.report();
        }
    }

    /// Whether a click on a cell now means that cell and not the end of the entry.
    pub(crate) fn points(&self) -> bool {
        let entry = &self.entry;
        entry.is_open() && (entry.pointed.is_some() || takes_reference(&entry.text, entry.selected().start))
    }

    /// Puts the name of cells into the formula, in place of the one that was pointed at just
    /// before.
    pub(crate) fn point(&mut self, target: Selection) {
        let part = self.entry.pointed.map_or_else(|| self.entry.selected(), |last| last.start..last.end);
        let start = part.start;
        let (text, end) = self.entry.with(part, &name_of(&target));
        self.put(text, end);
        self.entry.pointed = Some(Pointed { target, start, end });
    }

    /// Arrow keys point as well, starting from the cell that is written to.
    pub(crate) fn point_with(&mut self, direction: Direction, extend: bool, jump: bool) {
        let last = self.entry.pointed.map(|last| last.target);
        let from = last.map_or_else(|| self.target(), |last| last.head);
        let head = if jump { edge(from, direction, self) } else { step(from, direction, self, 1) };
        let anchor = last.filter(|_| extend).map_or(head, |last| last.anchor);
        self.point(Selection { active: anchor, anchor, head, whole: None });
        self.reveal(head, None);
    }

    pub(crate) fn toggle_fixed(&mut self) {
        if let Some((text, caret)) = toggle_fixed(&self.entry.text, self.entry.selected().start) {
            self.put(text, caret);
        }
    }
}
