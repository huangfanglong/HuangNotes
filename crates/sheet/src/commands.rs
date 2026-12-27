//! What the bar, the menus and the keys do with the selected cells.

use std::rc::Rc;

use crate::address::{Axis, Position, Range};
use crate::content::{Align, Cell, Format, Look, MOST_DECIMALS, NARROWEST, WIDEST};
use crate::dates;
use crate::edits::{
    clear_look, clear_text, fill_cells, format_cells, insert_lines, reach, remove_lines, sort_rows, type_text,
};
use crate::fill::Mode;
use crate::format::{Kind, decimals_of};
use crate::line::fit_width;
use crate::measure;
use crate::selection::{Ground, Selection, region};
use crate::sheet::Sheet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

/// A column that is fitted to its text gets no wider than this.
const WIDEST_FIT: i32 = 480;

impl Sheet {
    /// The selected cells, as far as it makes sense to change each of them.
    fn within_reach(&self) -> Range {
        reach(&self.table, self.range(), self.selection.whole)
    }

    fn apply(&mut self, change: impl Fn(Look) -> Look) {
        let range = self.within_reach();
        self.change(self.selection, |draft| format_cells(draft, range, change));
    }

    pub(crate) fn active_cell(&self) -> Option<&Rc<Cell>> {
        self.table.cell(self.selection.active)
    }

    fn active_look(&self) -> Look {
        self.active_cell().map(|cell| cell.look()).unwrap_or_default()
    }

    pub(crate) fn toggle_bold(&mut self) {
        let bold = !self.active_look().bold;
        self.apply(|look| Look { bold, ..look });
    }

    /// Choosing the same alignment again gives it back to the value: numbers right, text left.
    pub(crate) fn set_align(&mut self, align: Align) {
        let align = (self.active_look().align != Some(align)).then_some(align);
        self.apply(|look| Look { align, ..look });
    }

    pub(crate) fn set_fill(&mut self, fill: u8) {
        let fill = (self.active_look().fill != Some(fill)).then_some(fill);
        self.apply(|look| Look { fill, ..look });
    }

    /// Without one, a cell shows its value as it was typed.
    pub(crate) fn set_format(&mut self, format: Option<Format>) {
        self.apply(|look| Look { format, decimals: None, ..look });
    }

    pub(crate) fn change_decimals(&mut self, more: bool) {
        let shown = self.table.shown(self.selection.active);
        let now = if shown.kind == Kind::Number {
            decimals_of(&shown.text).min(usize::from(MOST_DECIMALS)) as u8
        } else {
            self.active_look().decimals.unwrap_or(0)
        };
        let decimals = Some(if more { (now + 1).min(MOST_DECIMALS) } else { now.saturating_sub(1) });
        self.apply(|look| Look { decimals, ..look });
    }

    pub(crate) fn clear(&mut self) {
        let range = self.range();
        self.change(self.selection, |draft| clear_text(draft, range));
    }

    pub(crate) fn clear_format(&mut self) {
        let range = self.within_reach();
        self.change(self.selection, |draft| clear_look(draft, range));
    }

    pub(crate) fn type_today(&mut self) {
        let active = self.selection.active;
        let today = dates::show(dates::today());
        self.change(self.selection, |draft| type_text(draft, active.into(), &today, active));
    }

    /// Adds as many rows or columns as are selected.
    pub(crate) fn insert_lines(&mut self, axis: Axis, side: Side) {
        let (from, to) = self.range().lines(axis);
        let (at, like) = if side == Side::Before { (from, from) } else { (to + 1, to) };
        let after = Selection::lines(axis, at, at + to - from);
        if self.change(after, |draft| {
            insert_lines(draft, axis, at, to - from + 1, like);
        }) {
            self.mark(after);
        }
    }

    pub(crate) fn remove_lines(&mut self, axis: Axis) {
        let (from, to) = self.range().lines(axis);
        let after = Selection::lines(axis, from, from);
        if self.change(after, |draft| remove_lines(draft, axis, from, to - from + 1)) {
            self.mark(after.fitted(self.size()));
        }
    }

    /// Copies the first row or column of the selection over the rest. A single cell takes
    /// what is before it.
    pub(crate) fn fill_from(&mut self, axis: Axis) {
        let mut range = self.within_reach();
        let (from, to) = range.lines(axis);
        if from == to {
            if from == 0 {
                return;
            }
            range = range.with_lines(axis, from - 1, to);
        }
        let first = range.lines(axis).0;
        let source = range.with_lines(axis, first, first);
        self.change(self.selection, |draft| fill_cells(draft, source, range, Mode::Copy));
    }

    pub(crate) fn fill_to(&mut self, target: Range, mode: Mode) {
        let source = self.range();
        let after = Selection::over(target);
        if self.change(after, |draft| fill_cells(draft, source, target, mode)) {
            self.mark(after);
        }
    }

    /// Fills down as far as a column beside it is filled, like a double click on the handle
    /// in Excel.
    pub(crate) fn fill_along(&mut self) {
        let range = self.range();
        for beside in [range.left - 1, range.right + 1] {
            let filled = |row: &i32| self.is_filled(Position::new(*row, beside));
            let end = range.bottom + (range.bottom + 1..).take_while(filled).count() as i32;
            if end > range.bottom {
                return self.fill_to(Range { bottom: end, ..range }, Mode::Auto);
            }
        }
    }

    /// Continues the filled start of the selection over its empty rest, down or to the right.
    pub(crate) fn continue_series(&mut self) {
        let range = self.within_reach();
        let axis = if range.height() >= range.width() { Axis::Row } else { Axis::Col };
        let (start, end) = range.lines(axis);
        let is_empty = |line: i32| self.table.filled(range.with_lines(axis, line, line)).next().is_none();
        let last = (start + 1..=end).rev().find(|line| !is_empty(*line)).unwrap_or(start);
        let source = range.with_lines(axis, start, last);
        self.change(self.selection, |draft| fill_cells(draft, source, range, Mode::Series));
    }

    /// Whether the first row of a block names its columns: texts above numbers or dates, or
    /// bold above plain.
    fn has_heading(&self, block: Range) -> bool {
        let at = |row: i32| (block.left..=block.right).map(move |col| Position::new(row, col));
        let kinds = |row: i32| at(row).map(|at| self.table.shown(at).kind);
        let is_bold =
            |row: i32| at(row).all(|at| !self.is_filled(at) || self.table.cell(at).is_some_and(|cell| cell.bold));
        if !kinds(block.top).any(|kind| kind == Kind::Text)
            || kinds(block.top).any(|kind| !matches!(kind, Kind::Text | Kind::Empty))
        {
            return false;
        }
        let mut pairs = kinds(block.top).zip(kinds(block.top + 1));
        pairs.any(|(kind, below)| kind == Kind::Text && matches!(below, Kind::Number | Kind::Date))
            || (is_bold(block.top) && !is_bold(block.top + 1))
    }

    /// What a sort moves. From a single cell or a whole column it takes the rows around, and
    /// leaves out frozen rows and a heading.
    fn sorted(&self) -> Range {
        let range = self.range();
        let is_whole = self.selection.whole.is_some();
        if !is_whole && !range.is_cell() {
            return range;
        }
        let block = if is_whole { self.table.used().unwrap_or(range) } else { region(self.selection.active, self) };
        let mut top = block.top.max(self.shape().frozen_rows).min(block.bottom);
        if top == block.top && top < block.bottom && self.has_heading(block) {
            top += 1;
        }
        Range { top, ..block }
    }

    pub(crate) fn sort(&mut self, descending: bool) {
        let range = self.sorted();
        let by = self.selection.active.col;
        self.change(self.selection, |draft| sort_rows(draft, range, by, descending));
    }

    pub(crate) fn freeze(&mut self, axis: Axis, count: i32) {
        self.change(self.selection, |draft| {
            draft.shape(|shape| match axis {
                Axis::Row => shape.frozen_rows = count,
                Axis::Col => shape.frozen_columns = count,
            });
        });
    }

    /// The columns a change of width at `col` applies to.
    pub(crate) fn alike(&self, col: i32) -> Vec<i32> {
        let range = self.range();
        let all = self.selection.has_whole(Axis::Col) && (range.left..=range.right).contains(&col);
        if all { (range.left..=range.right).collect() } else { vec![col] }
    }

    pub(crate) fn set_widths(&mut self, sizes: &[(i32, i32)]) {
        let mut widths = (*self.shape().widths).clone();
        widths.extend(sizes.iter().map(|(col, size)| (*col, (*size).clamp(NARROWEST, WIDEST))));
        let last = sizes.iter().map(|(col, _)| *col).max().unwrap_or(0);
        self.change(self.selection, |draft| {
            draft.shape(|shape| {
                shape.columns = shape.columns.max(last + 1);
                shape.widths = Rc::new(widths);
            });
        });
    }

    pub(crate) fn fit_columns(&mut self, cols: &[i32]) {
        let fitted = |col: &i32| (*col, fit_width(&self.table, *col, &measure::width, WIDEST_FIT));
        let sizes: Vec<(i32, i32)> = cols.iter().map(fitted).collect();
        self.set_widths(&sizes);
    }
}
