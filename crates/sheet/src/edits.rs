//! Edits that reach over several cells. Each runs inside `Table::edit`, so it is undone in one go.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::address::{Axis, EVERYTHING, MAX_COLUMNS, MAX_ROWS, Position, Range};
use crate::collate::{Alphabet, natural};
use crate::content::{COLUMNS, Cell, Format, Look, ROWS};
use crate::fill::{Line, Mode};
use crate::lexer::is_formula;
use crate::numbers::{is_space, parse, trim};
use crate::references::{after_insert, after_move, after_remove, shifted};
use crate::selection::Whole;
use crate::table::{Draft, Table};
use crate::values::{Plain, Value};

/// Cells on their way from one place to another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub rows: Vec<Vec<Option<Rc<Cell>>>>,
    /// Where they stood in a sheet. Formulas shift by the way they went.
    pub from: Option<Position>,
}

/// In a percent cell a bare 50 means 50 %, unless plain fractions were typed there before.
fn as_typed(cell: &Cell, text: &str) -> Rc<str> {
    let is_bare = text.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | ',') || is_space(c));
    if cell.format != Some(Format::Percent) || !is_bare || parse(text).is_none() {
        return text.into();
    }
    let before = cell.text();
    let had_fraction = !before.is_empty() && !is_formula(before) && !before.contains('%');
    if had_fraction { text.into() } else { format!("{}%", trim(text)).into() }
}

fn with_text(cell: Cell, text: Rc<str>) -> Cell {
    Cell { typed: Some(text).filter(|text| !text.is_empty()), ..cell }
}

/// Puts a typed text into every cell of a range. A formula shifts as if it were copied from `from`.
pub fn type_text(draft: &mut Draft, range: Range, text: &str, from: Position) {
    for row in range.top..=range.bottom {
        for col in range.left..=range.right {
            draft.patch(Position::new(row, col), |cell| {
                let own = if is_formula(text) && !cell.is_text() {
                    shifted(text, row - from.row, col - from.col).into()
                } else {
                    as_typed(&cell, text)
                };
                with_text(cell, own)
            });
        }
    }
}

fn filled(table: &Table, range: Range) -> Vec<(Position, Rc<Cell>)> {
    table.filled(range).map(|(at, cell)| (at, cell.clone())).collect()
}

pub fn clear_text(draft: &mut Draft, range: Range) {
    for (at, _) in filled(draft.table, range) {
        draft.patch(at, |cell| Cell { typed: None, ..cell });
    }
}

/// Whole rows and columns are formatted as far as the sheet is in use, and a first screenful beyond.
pub fn reach(table: &Table, range: Range, whole: Option<Whole>) -> Range {
    let used = table.used().unwrap_or_default();
    let bottom = range.bottom.min(used.bottom.max(ROWS - 1));
    let right = range.right.min(used.right.max(COLUMNS - 1));
    match whole {
        None => range,
        Some(Whole::Rows) => Range { right, ..range },
        Some(Whole::Columns) => Range { bottom, ..range },
        Some(Whole::All) => Range { bottom, right, ..range },
    }
}

/// Gives cells another look, which can depend on the one they have.
pub fn format_cells(draft: &mut Draft, range: Range, change: impl Fn(Look) -> Look) {
    for col in range.left..=range.right {
        for row in range.top..=range.bottom {
            draft.patch(Position::new(row, col), |cell| {
                let look = change(cell.look());
                cell.with_look(look)
            });
        }
    }
}

pub fn clear_look(draft: &mut Draft, range: Range) {
    let cells: Vec<Position> = draft.table.cells(range).map(|(at, _)| at).collect();
    cells.into_iter().for_each(|at| draft.patch(at, Cell::plain));
}

fn rewrite_formulas(draft: &mut Draft, change: impl Fn(&str) -> String) {
    for (at, cell) in filled(draft.table, EVERYTHING) {
        if cell.is_text() || !is_formula(cell.text()) {
            continue;
        }
        let text = change(cell.text());
        if text != cell.text() {
            draft.set(at, Some(Rc::new(with_text((*cell).clone(), text.into()))));
        }
    }
}

/// The widths of columns once some were added at a place, or taken away if there are fewer than none.
fn moved_widths(widths: &BTreeMap<i32, i32>, at: i32, count: i32) -> BTreeMap<i32, i32> {
    let moved = |(col, size): (&i32, &i32)| match *col {
        col if col < at => Some((col, *size)),
        col if count > 0 || col >= at - count => Some((col + count, *size)),
        _ => None,
    };
    widths.iter().filter_map(moved).collect()
}

/// Makes room before line `at`. The new lines look like line `like`. Says no if cells would
/// fall off the sheet.
pub fn insert_lines(draft: &mut Draft, axis: Axis, at: i32, count: i32, like: i32) -> bool {
    let last = draft.table.used().map_or(-1, |used| used.lines(axis).1);
    let most = axis.most();
    if at.max(last + 1) + count > most {
        return false;
    }
    let looks: Vec<(Position, Rc<Cell>)> = draft
        .table
        .cells(EVERYTHING.with_lines(axis, like, like))
        .map(|(at, cell)| (at, Rc::new(Cell { typed: None, ..(**cell).clone() })))
        .collect();
    rewrite_formulas(draft, |text| after_insert(text, axis, at, count));
    draft.gap(axis, at, count, true);
    draft.shape(|shape| {
        // Past the end there is nothing to push aside. The view shows more rows than are stored.
        let size = |before: i32| if at < before { most.min(before + count) } else { before };
        let frozen = |before: i32| before + if at < before { count } else { 0 };
        if axis == Axis::Row {
            (shape.rows, shape.frozen_rows) = (size(shape.rows), frozen(shape.frozen_rows));
            return;
        }
        let mut widths = moved_widths(&shape.widths, at, count);
        if let Some(own) = shape.widths.get(&like) {
            widths.extend((at..at + count).map(|col| (col, *own)));
        }
        (shape.columns, shape.frozen_columns) = (size(shape.columns), frozen(shape.frozen_columns));
        shape.widths = Rc::new(widths);
    });
    for (place, cell) in looks {
        for line in at..at + count {
            let at = if axis == Axis::Row { Position { row: line, ..place } } else { Position { col: line, ..place } };
            draft.set(at, Some(cell.clone()));
        }
    }
    true
}

pub fn remove_lines(draft: &mut Draft, axis: Axis, at: i32, count: i32) {
    let lines = EVERYTHING.with_lines(axis, at, at + count - 1);
    let gone: Vec<Position> = draft.table.cells(lines).map(|(at, _)| at).collect();
    gone.into_iter().for_each(|at| draft.set(at, None));
    rewrite_formulas(draft, |text| after_remove(text, axis, at, count));
    draft.gap(axis, at, count, false);
    draft.shape(|shape| {
        // What is left of the first so many lines.
        let left = |lines: i32| lines - (lines.min(at + count) - at).max(0);
        if axis == Axis::Row {
            (shape.rows, shape.frozen_rows) = (left(shape.rows).max(1), left(shape.frozen_rows));
        } else {
            (shape.columns, shape.frozen_columns) = (left(shape.columns).max(1), left(shape.frozen_columns));
            shape.widths = Rc::new(moved_widths(&shape.widths, at, -count));
        }
    });
}

/// Moves cells. Formulas anywhere that point at them follow.
pub fn move_cells(draft: &mut Draft, from: Range, to: Position) {
    let (rows, cols) = (to.row - from.top, to.col - from.left);
    rewrite_formulas(draft, |text| after_move(text, from, rows, cols));
    let cells: Vec<(Position, Rc<Cell>)> = draft.table.cells(from).map(|(at, cell)| (at, cell.clone())).collect();
    for (at, _) in &cells {
        draft.set(*at, None);
    }
    let target = Range { top: to.row, left: to.col, bottom: from.bottom + rows, right: from.right + cols };
    let covered: Vec<Position> = draft.table.cells(target).map(|(at, _)| at).collect();
    covered.into_iter().for_each(|at| draft.set(at, None));
    for (at, cell) in cells {
        let to = Position::new(at.row + rows, at.col + cols);
        if to.row < MAX_ROWS && to.col < MAX_COLUMNS {
            draft.set(to, Some(cell));
        }
    }
}

fn widest(block: &Block) -> i32 {
    block.rows.iter().map(Vec::len).max().unwrap_or(0).max(1) as i32
}

/// Where a block lands. It repeats downwards or sideways if that fills the target exactly.
pub fn landing(block: &Block, target: Range) -> Range {
    let (rows, cols) = (block.rows.len().max(1) as i32, widest(block));
    let down = if target.height() % rows == 0 { target.height() } else { rows };
    let across = if target.width() % cols == 0 { target.width() } else { cols };
    Range { bottom: MAX_ROWS.min(target.top + down) - 1, right: MAX_COLUMNS.min(target.left + across) - 1, ..target }
}

pub fn paste_cells(draft: &mut Draft, block: &Block, range: Range) {
    let (rows, cols) = (block.rows.len().max(1) as i32, widest(block));
    for row in range.top..=range.bottom {
        for col in range.left..=range.right {
            let at = Position::new(row, col);
            let (r, c) = ((row - range.top) % rows, (col - range.left) % cols);
            let cell = block.rows.get(r as usize).and_then(|row| row.get(c as usize)?.as_ref());
            let Some(from) = block.from else {
                // Text from elsewhere takes on the look of the cells it lands in.
                draft.patch(at, |own| {
                    let Some(cell) = cell else { return Cell { typed: None, ..own } };
                    let text = as_typed(&own, cell.text());
                    let look = own.look();
                    let look = Look { bold: look.bold || cell.bold, align: cell.align.or(look.align), ..look };
                    with_text(own.with_look(look), text)
                });
                continue;
            };
            let own = cell.map(|cell| {
                if !is_formula(cell.text()) || cell.is_text() {
                    return cell.clone();
                }
                let text = shifted(cell.text(), row - from.row - r, col - from.col - c);
                Rc::new(with_text((**cell).clone(), text.into()))
            });
            draft.set(at, own);
        }
    }
}

/// Continues `source` over the rest of `target`, which reaches past it on one side.
pub fn fill_cells(draft: &mut Draft, source: Range, target: Range, mode: Mode) {
    let down = target.top < source.top || target.bottom > source.bottom;
    let (axis, across) = if down { (Axis::Row, Axis::Col) } else { (Axis::Col, Axis::Row) };
    let (first, last) = source.lines(across);
    let (start, end) = source.lines(axis);
    let (from, to) = target.lines(axis);
    for line in first..=last {
        let place = |i| if down { Position::new(i, line) } else { Position::new(line, i) };
        let cells = (start..=end).map(|i| draft.table.cell(place(i)).cloned()).collect();
        let line = Line::new(cells, axis, mode);
        for i in (from..=to).filter(|i| !(start..=end).contains(i)) {
            draft.set(place(i), line.at(i - start));
        }
    }
}

/// Empty cells and errors go last in either direction.
fn order(a: &Value, b: &Value, descending: bool, alphabet: Alphabet) -> Ordering {
    let last = |value: &Value| match value {
        Ok(Plain::Blank) => 2,
        Ok(Plain::Text(text)) if text.is_empty() => 2,
        Ok(_) => 0,
        Err(_) => 1,
    };
    let (Ok(x), Ok(y)) = (a, b) else { return last(a).cmp(&last(b)) };
    if last(a) + last(b) > 0 {
        return last(a).cmp(&last(b));
    }
    let order = match (x, y) {
        (Plain::Text(x), Plain::Text(y)) => natural(x, y, alphabet),
        _ => x.compare(y),
    };
    if descending { order.reverse() } else { order }
}

pub fn sort_rows(draft: &mut Draft, range: Range, by: i32, descending: bool) {
    let alphabet = Alphabet::of_system();
    let mut rows: Vec<_> = (range.top..=range.bottom)
        .map(|row| {
            let cells: Vec<_> =
                (range.left..=range.right).map(|col| draft.table.cell(Position::new(row, col)).cloned()).collect();
            (draft.table.value(Position::new(row, by)), row, cells)
        })
        .collect();
    rows.sort_by(|(a, ..), (b, ..)| order(a, b, descending, alphabet));
    for (row, (_, from, cells)) in (range.top..).zip(rows) {
        for (col, cell) in (range.left..).zip(cells) {
            // A formula goes on using the cells beside it.
            let cell = cell.map(|cell| {
                if row == from || cell.is_text() || !is_formula(cell.text()) {
                    return cell;
                }
                let text = shifted(cell.text(), row - from, 0);
                Rc::new(with_text((*cell).clone(), text.into()))
            });
            draft.set(Position::new(row, col), cell);
        }
    }
}
