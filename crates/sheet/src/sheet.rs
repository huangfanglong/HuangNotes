//! A sheet as it is on screen: what is selected, what is in view, and every change made
//! to it.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ops::Range as Lines;
use std::rc::Rc;

use huangnotes_base::spelling::Spelling;
use rune::TextEdit;
use serde_json::Value;

use crate::address::{Axis, MAX_COLUMNS, MAX_ROWS, Position, Range};
use crate::content::Shape;
use crate::dates::today;
use crate::entry::{Entry, Place};
use crate::geometry::{self, Edges, HEAD, ROW};
use crate::lexer::is_formula;
use crate::line::{Line, Tracks, draw_line};
use crate::measure;
use crate::pointer::Pull;
use crate::selection::{Direction, Ground, Selection, Whole, edge, region, step, within};
use crate::table::{Draft, Table};
use crate::typing::label_of;
use crate::view::{Bars, Shifts};

/// Lines drawn beyond the window, so that scrolling doesn't show gaps.
const AHEAD: (i32, i32) = (8, 2);
/// Rows come and go in groups, so that most steps of scrolling need no new view.
const GROUP: i32 = 4;
/// How many rows above and below a cell are asked for the language of its text.
const ROWS_NEAR: i32 = 12;
/// The sheet grows by this much when its end comes near.
const GROWTH: (i32, i32) = (100, 13);

thread_local! {
    /// How large the grid of the last sheet was. The next one is drawn as large before it has
    /// a place in the window.
    static SIZE: Cell<(f32, f32)> = const { Cell::new((1000.0, 700.0)) };
}

/// The window onto the grid: how far it is scrolled, and its size without the scroll bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Cells that move once they are pasted, and the mark they have on the clipboard.
pub struct Cut {
    pub range: Range,
    pub id: String,
}

/// How a key moves the selection.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub extend: bool,
    pub jump: bool,
    pub count: i32,
}

/// One spreadsheet that is open.
pub struct Sheet {
    pub(crate) table: Table,
    pub(crate) selection: Selection,
    pub(crate) entry: Entry,
    /// The box that says which cells are selected, and goes to others.
    pub(crate) name: TextEdit,
    /// Somebody is writing in it.
    pub(crate) naming: bool,
    /// The keys go to the cells.
    pub(crate) focused: bool,
    /// Escape was pressed, so the next Tab leaves the sheet.
    pub(crate) released: bool,
    pub(crate) port: Port,
    /// How far the grid is scrolled, as far as Rune knows.
    pub(crate) told: (f32, f32),
    /// The grid is on screen and has said how large it is.
    pub(crate) mounted: bool,
    pub(crate) bars: Bars,
    pub(crate) shifts: Shifts,
    pub(crate) cut: Option<Cut>,
    /// How far the fill handle was pulled.
    pub(crate) filling: Option<Range>,
    /// What the pointer is doing.
    pub(crate) pull: Pull,
    /// The field that is to get the keys.
    pub(crate) hand: Option<Place>,
    /// The day is watched by a task.
    pub(crate) watched: bool,
    pub(crate) spelling: Spelling,
    readonly: bool,
    edits: u64,
    revision: u64,
    grown: (i32, i32),
    /// Widths that are still being dragged.
    resizing: Option<Rc<BTreeMap<i32, i32>>>,
    edges: Edges,
    /// Where Enter goes back to after moving on with Tab.
    home: Option<i32>,
}

impl Ground for Sheet {
    fn size(&self) -> (i32, i32) {
        let shape = self.table.shape();
        (shape.rows.max(self.grown.0), shape.columns.max(self.grown.1))
    }

    fn is_filled(&self, at: Position) -> bool {
        !self.table.text(at).is_empty()
    }
}

impl Sheet {
    pub fn new(content: &Value, readonly: bool) -> Self {
        let table = Table::new(content, today());
        let (width, height) = SIZE.get();
        let mut sheet = Self {
            edges: Edges::new(table.shape().columns, &table.shape().widths),
            table,
            selection: Selection::default(),
            entry: Entry::default(),
            name: TextEdit::default(),
            naming: false,
            focused: false,
            released: false,
            port: Port { x: 0.0, y: 0.0, width, height },
            told: (0.0, 0.0),
            mounted: false,
            bars: Bars::default(),
            shifts: Shifts::default(),
            cut: None,
            filling: None,
            pull: Pull::default(),
            hand: None,
            watched: false,
            spelling: Spelling::default(),
            readonly,
            edits: 0,
            revision: 0,
            grown: (0, 0),
            resizing: None,
            home: None,
        };
        sheet.sync();
        sheet
    }

    /// Takes in what another device wrote. The place in the sheet stays, and so does what
    /// is being typed.
    pub fn replace(&mut self, content: &Value) {
        self.table = Table::new(content, today());
        self.revision += 1;
        self.cut = None;
        self.lay();
        self.selection = self.selection.fitted(self.size());
        self.sync();
    }

    /// What is to be stored, a text that is still being typed included.
    pub fn read(&self) -> Value {
        let unsaved = self.unsaved();
        self.table.write(unsaved.as_ref().map(|(cell, text)| (*cell, &text[..])))
    }

    /// Rises with every change that has to be saved.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    pub fn is_readonly(&self) -> bool {
        self.readonly
    }

    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    pub fn set_spelling(&mut self, spelling: Spelling) {
        self.spelling = spelling;
    }

    /// The texts in the rows around the selected cell, the nearest rows first.
    pub(crate) fn near(&self) -> impl Iterator<Item = &str> {
        let Position { row, .. } = self.selection.active;
        let rows = std::iter::once(row).chain((1..=ROWS_NEAR).flat_map(move |far| [row - far, row + far]));
        let right = self.table.shape().columns - 1;
        let cells = rows.flat_map(move |row| self.table.filled(Range { top: row, left: 0, bottom: row, right }));
        cells.map(|(_, cell)| cell.text()).filter(|text| !is_formula(text))
    }

    /// Dates in formulas move on when the day does.
    pub fn new_day(&mut self) -> bool {
        let is_new = self.table.set_today(today());
        self.revision += u64::from(is_new);
        is_new
    }

    /// Rises whenever cells are to be drawn in another way.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn shape(&self) -> &Shape {
        self.table.shape()
    }

    pub(crate) fn edges(&self) -> &Edges {
        &self.edges
    }

    /// Works out anew where the columns are.
    fn lay(&mut self) {
        let widths = self.resizing.clone().unwrap_or_else(|| self.shape().widths.clone());
        self.edges = Edges::new(self.size().1, &widths);
    }

    /// Shows other widths while they are being dragged.
    pub(crate) fn try_widths(&mut self, widths: Option<BTreeMap<i32, i32>>) {
        self.resizing = widths.map(Rc::new);
        self.revision += 1;
        self.lay();
    }

    /// Width of the row numbers.
    pub(crate) fn head(&self) -> f32 {
        geometry::head_width(self.size().0)
    }

    pub(crate) fn pinned_rows(&self) -> i32 {
        geometry::pinned(self.shape().frozen_rows, self.port.height - HEAD, |count| count as f32 * ROW)
    }

    pub(crate) fn pinned_columns(&self) -> i32 {
        geometry::pinned(self.shape().frozen_columns, self.port.width - self.head(), |count| self.edges.left(count))
    }

    pub(crate) fn pinned_height(&self) -> f32 {
        self.pinned_rows() as f32 * ROW
    }

    pub(crate) fn pinned_width(&self) -> f32 {
        self.edges.left(self.pinned_columns())
    }

    /// The first and the last row in view, without those that are frozen.
    fn rows_in_view(&self) -> (i32, i32) {
        let Port { y, height, .. } = self.port;
        let last = ((y + height - HEAD) / ROW).floor() as i32;
        (self.pinned_rows() + (y / ROW).floor() as i32, last.min(self.size().0 - 1))
    }

    fn columns_in_view(&self) -> (i32, i32) {
        let Port { x, width, .. } = self.port;
        let first = self.edges.column_at(x + self.pinned_width()).max(self.pinned_columns());
        (first, self.edges.column_at(x + width - self.head()))
    }

    /// What is drawn of the part that scrolls.
    pub(crate) fn drawn_rows(&self) -> Lines<i32> {
        let (first, last) = self.rows_in_view();
        let start = (first - AHEAD.0).div_euclid(GROUP) * GROUP;
        let end = ((last + AHEAD.0).div_euclid(GROUP) + 1) * GROUP;
        start.max(self.pinned_rows())..end.min(self.size().0)
    }

    pub(crate) fn drawn_columns(&self) -> Lines<i32> {
        let (first, last) = self.columns_in_view();
        (first - AHEAD.1).max(self.pinned_columns())..(last + AHEAD.1 + 1).min(self.size().1)
    }

    /// All that the view shows of how the grid is scrolled.
    pub(crate) fn drawn(&self) -> (Lines<i32>, Lines<i32>, [i32; 4], [f32; 2]) {
        let (rows, columns) = self.size();
        let sizes = [rows, columns, self.pinned_rows(), self.pinned_columns()];
        (self.drawn_rows(), self.drawn_columns(), sizes, [self.port.width, self.port.height])
    }

    /// Size of the whole grid with its names.
    pub(crate) fn full_size(&self) -> (f32, f32) {
        let (rows, columns) = self.size();
        (self.head() + self.edges.left(columns), HEAD + rows as f32 * ROW)
    }

    pub(crate) fn range(&self) -> Range {
        self.selection.range(self.size())
    }

    /// What the cells of a row look like.
    pub(crate) fn line(&self, row: i32, cols: Lines<i32>) -> Line {
        if cols.is_empty() {
            return Line::default();
        }
        let start = if cols.start == 0 { 0 } else { self.pinned_columns() };
        draw_line(&self.table, row, cols, start, &Tracks { edges: &self.edges, measure: &measure::width })
    }

    /// Runs an edit. What it selects is part of it, for undoing and doing it again.
    pub(crate) fn change(&mut self, after: Selection, work: impl FnOnce(&mut Draft)) -> bool {
        if self.readonly {
            return false;
        }
        let changed = self.table.edit(work, self.selection, after);
        if changed {
            self.changed();
        }
        changed
    }

    fn changed(&mut self) {
        self.new_day();
        self.revision += 1;
        self.cut = None;
        self.lay();
        self.report();
    }

    /// Says that there is something to save.
    pub(crate) fn report(&mut self) {
        self.edits += u64::from(!self.readonly);
    }

    pub(crate) fn undo(&mut self) {
        let selection = self.table.undo();
        self.restore(selection);
    }

    pub(crate) fn redo(&mut self) {
        let selection = self.table.redo();
        self.restore(selection);
    }

    fn restore(&mut self, selection: Option<Selection>) {
        if let Some(selection) = selection {
            self.changed();
            self.select(selection.fitted(self.size()));
        }
    }

    pub(crate) fn select(&mut self, selection: Selection) {
        self.select_and_show(selection, selection.head);
    }

    pub(crate) fn select_and_show(&mut self, selection: Selection, show: Position) {
        self.mark(selection);
        self.reveal(show, selection.whole);
    }

    /// Selects without scrolling there.
    pub(crate) fn mark(&mut self, selection: Selection) {
        self.selection = selection;
        self.released = false;
        self.home = None;
    }

    pub(crate) fn go(&mut self, direction: Direction, Way { extend, jump, count }: Way) {
        let Selection { active, anchor, head, whole } = self.selection;
        let moved = active != anchor;
        let from = if extend && !moved { head } else { active };
        self.grow(from, count);
        let to = if jump { edge(from, direction, self) } else { step(from, direction, self, count) };
        self.select(match (extend, moved) {
            (false, _) => Selection::at(to),
            (true, false) => Selection { active, anchor, head: to, whole },
            (true, true) => Selection { active, anchor: active, head: to, whole: None },
        });
    }

    fn go_to(&mut self, to: Position, extend: bool) {
        self.select(if extend { Selection { head: to, whole: None, ..self.selection } } else { Selection::at(to) });
    }

    /// Goes to cells that were named. Says no if there are none or they lie outside every sheet.
    pub(crate) fn go_to_name(&mut self, range: Option<Range>) -> bool {
        let Some(range) = range.filter(|range| range.top < MAX_ROWS && range.left < MAX_COLUMNS) else { return false };
        let whole = match range {
            Range { bottom, .. } if bottom == MAX_ROWS - 1 => Some(Whole::Columns),
            Range { right, .. } if right == MAX_COLUMNS - 1 => Some(Whole::Rows),
            _ => None,
        };
        self.grow(if whole.is_some() { range.start() } else { range.end() }, 1);
        let selection = Selection { whole, ..Selection::over(range) };
        self.select_and_show(selection.fitted(self.size()), range.start());
        true
    }

    /// Home and End: the ends of the row, or of everything with Ctrl.
    pub(crate) fn go_to_end(&mut self, end: bool, all: bool, extend: bool) {
        let row = if extend { self.selection.head.row } else { self.selection.active.row };
        let used = self.table.used();
        let (bottom, right) = used.map_or((0, 0), |used| (used.bottom, used.right));
        let to = match (end, all) {
            (false, _) => Position::new(if all { 0 } else { row }, 0),
            (true, true) => Position::new(bottom, right),
            (true, false) => {
                let col = (1..=right).rev().find(|col| self.is_filled(Position::new(row, *col)));
                Position::new(row, col.unwrap_or(0))
            }
        };
        self.go_to(to, extend);
    }

    pub(crate) fn page(&mut self, direction: Direction, extend: bool) {
        let count = if matches!(direction, Direction::Up | Direction::Down) {
            ((self.port.height - HEAD - self.pinned_height()) / ROW).floor() as i32 - 1
        } else {
            let (first, last) = self.columns_in_view();
            last - first - 1
        };
        self.go(direction, Way { extend, jump: false, count: count.max(1) });
    }

    /// Enter and Tab: on to the next cell, around inside a selection of several.
    pub(crate) fn advance(&mut self, by: Axis, back: bool) {
        let range = self.range();
        if !range.is_cell() {
            self.selection = within(self.selection, range, by, back);
            return self.reveal(self.selection.active, None);
        }
        let active = self.selection.active;
        let home = self.home.unwrap_or(active.col);
        self.grow(active, 1);
        let way = match (by, back) {
            (Axis::Col, false) => Direction::Right,
            (Axis::Col, true) => Direction::Left,
            (Axis::Row, false) => Direction::Down,
            (Axis::Row, true) => Direction::Up,
        };
        let next = step(active, way, self, 1);
        if by == Axis::Col {
            self.select(Selection::at(next));
            self.home = Some(home);
        } else {
            self.select(Selection::at(Position { col: home, ..next }));
        }
    }

    /// The block of data around the cell first, and everything the second time.
    pub(crate) fn select_all(&mut self) {
        let active = self.selection.active;
        let around = region(active, self);
        let now = self.range();
        let is_larger =
            around.top < now.top || around.left < now.left || around.bottom > now.bottom || around.right > now.right;
        if is_larger {
            self.selection = Selection { active, ..Selection::over(around) };
        } else {
            self.select_whole(Whole::All);
        }
    }

    /// Widens the selection to whole rows, whole columns or the sheet.
    pub(crate) fn select_whole(&mut self, whole: Whole) {
        self.selection.whole = Some(whole);
    }

    /// The cell under a point of the window, or the nearest one.
    pub(crate) fn cell_at(&self, x: f32, y: f32) -> Position {
        let (across, down) = (x - self.head(), y - HEAD);
        let left = if (0.0..self.pinned_width()).contains(&across) { across } else { across + self.port.x };
        let top = if (0.0..self.pinned_height()).contains(&down) { down } else { down + self.port.y };
        let row = (top / ROW).floor() as i32;
        Position::new(row.min(self.size().0 - 1).max(0), self.edges.column_at(left.max(0.0)))
    }

    /// Tells where the grid has been scrolled to and how much of it is in view.
    pub(crate) fn scrolled(&mut self, port: Port) {
        self.port = port;
        SIZE.set((port.width, port.height));
        // A short sheet in a large window has to grow more than once to fill it.
        loop {
            let before = self.size();
            self.grow(Position::new(self.rows_in_view().1, self.columns_in_view().1), 1);
            if self.size() == before {
                break;
            }
        }
    }

    /// Scrolls there. The grid follows once it is drawn.
    pub(crate) fn scroll_to(&mut self, x: f32, y: f32) {
        let (width, height) = self.full_size();
        self.port.x = x.min(width - self.port.width).max(0.0);
        self.port.y = y.min(height - self.port.height).max(0.0);
    }

    /// Makes more of the sheet once a place comes near its end. The note itself grows when
    /// something is written there.
    fn grow(&mut self, at: Position, ahead: i32) {
        let before = self.size();
        let (mut rows, mut columns) = before;
        while at.row + ahead > rows - 20 && rows < MAX_ROWS {
            rows = (rows + GROWTH.0).min(MAX_ROWS);
        }
        while at.col + 3 > columns && columns < MAX_COLUMNS {
            columns = (columns + GROWTH.1).min(MAX_COLUMNS);
        }
        if (rows, columns) != before {
            self.grown = (rows, columns);
            self.lay();
        }
    }

    /// Scrolls just far enough to show a cell. Whole rows are in view wherever the columns
    /// are, and the other way round.
    pub(crate) fn reveal(&mut self, at: Position, whole: Option<Whole>) {
        let Port { mut x, mut y, width, height } = self.port;
        if at.row >= self.pinned_rows() && whole.is_none_or(|whole| whole == Whole::Rows) {
            let start = at.row as f32 * ROW - self.pinned_height();
            let end = (at.row + 1) as f32 * ROW + HEAD - height;
            y = y.max(end).min(start);
        }
        if at.col >= self.pinned_columns() && whole.is_none_or(|whole| whole == Whole::Columns) {
            let start = self.edges.left(at.col) - self.pinned_width();
            let end = self.edges.right(at.col) + self.head() - width;
            x = x.max(end).min(start);
        }
        if (x, y) != (self.port.x, self.port.y) {
            self.scroll_to(x, y);
        }
    }

    /// Scrolls down as far as the lines need that are typed over a cell, but not past the
    /// first of them. Says whether it did.
    pub(crate) fn reveal_lines(&mut self, height: f32) -> bool {
        let Port { x, y, height: room, .. } = self.port;
        let row = self.target().row;
        let top = row as f32 * ROW;
        let to = (HEAD + top + height - room).min(top - self.pinned_height());
        if !self.entry.is_open() || row < self.pinned_rows() || to <= y {
            return false;
        }
        self.scroll_to(x, to);
        true
    }

    /// The cell that is typed into, or would be.
    pub(crate) fn target(&self) -> Position {
        self.entry.cell.unwrap_or(self.selection.active)
    }

    /// Brings the text fields in line with the sheet.
    pub(crate) fn sync(&mut self) {
        let label = self.entry.cell.map_or_else(|| label_of(&self.selection), Position::name);
        if !self.naming && self.name.text != label {
            self.name.replace_text(label);
        }
        self.entry.sync(self.table.text(self.selection.active));
    }
}

#[cfg(test)]
mod tests;
