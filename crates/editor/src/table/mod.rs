//! Tables: which cell lies where when some reach over several rows or columns. A port
//! of prosemirror-tables (MIT licence, by Marijn Haverbeke and others).

mod edit;
mod paste;
mod repair;

pub use edit::*;
pub use paste::{Cells, insert_cells, pasted_cells};
pub use repair::{repair, settle_selection};

use serde_json::{Value, json};

use crate::model::{Fragment, Kind, Node, Pos, Slice};
use crate::select::Selection;

/// Which cell covers each place of a table. Cells are given by where they begin,
/// counted from where the table begins inside.
pub struct Grid {
    pub width: usize,
    pub height: usize,
    map: Vec<usize>,
    problems: Vec<Problem>,
}

/// Something that keeps a table from being a rectangle.
enum Problem {
    /// Two cells lie over each other.
    Collision {
        row: usize,
        cell: usize,
        count: usize,
    },
    /// A cell reaches below the last row.
    Overlong {
        cell: usize,
        count: usize,
    },
    Missing {
        row: usize,
        count: usize,
    },
    /// Cells above each other disagree about how wide their column is.
    Widths {
        cell: usize,
        widths: Vec<Value>,
    },
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

/// How many columns or rows a cell reaches over.
fn span(cell: &Node, name: &str) -> usize {
    cell.attrs().number(name).map_or(1, |n| n as usize).max(1)
}

pub fn columns_of(cell: &Node) -> usize {
    span(cell, "colspan")
}

pub fn rows_of(cell: &Node) -> usize {
    span(cell, "rowspan")
}

/// How wide the columns of a cell were made. Nothing for one that is as wide as it likes.
pub fn widths_of(cell: &Node) -> Option<&Vec<Value>> {
    cell.attrs().get("colwidth").as_array()
}

const NONE: usize = usize::MAX;

impl Grid {
    pub fn of(table: &Node) -> Self {
        let (width, height) = (width_of(table), table.len());
        let mut map = vec![NONE; width * height];
        let mut problems = Vec::new();
        let mut widths: Vec<Option<(f64, usize)>> = vec![None; width];
        let (mut at, mut pos) = (0, 0);
        for (row, line) in table.content().iter().enumerate() {
            pos += 1;
            for i in 0.. {
                while at < map.len() && map[at] != NONE {
                    at += 1;
                }
                let Some(cell) = line.content().get(i) else { break };
                let (columns, rows) = (columns_of(cell), rows_of(cell));
                for h in 0..rows {
                    if h + row >= height {
                        problems.push(Problem::Overlong { cell: pos, count: rows - h });
                        break;
                    }
                    let start = at + h * width;
                    for w in 0..columns {
                        match map.get_mut(start + w) {
                            Some(place) if *place == NONE => *place = pos,
                            _ => problems.push(Problem::Collision { row, cell: pos, count: columns - w }),
                        }
                        let given =
                            widths_of(cell).and_then(|all| all.get(w)).and_then(Value::as_f64).filter(|w| *w > 0.0);
                        if let (Some(given), Some(column)) = (given, widths.get_mut((start + w) % width)) {
                            *column = match *column {
                                Some((before, count)) if before == given => Some((before, count + 1)),
                                Some((_, 1)) | None => Some((given, 1)),
                                other => other,
                            };
                        }
                    }
                }
                at += columns;
                pos += cell.size();
            }
            let mut missing = 0;
            while at < (row + 1) * width {
                missing += usize::from(map[at] == NONE);
                at += 1;
            }
            if missing > 0 {
                problems.push(Problem::Missing { row, count: missing });
            }
            pos += 1;
        }
        if width == 0 || height == 0 {
            problems.push(Problem::Empty);
        }
        let mut grid = Self { width, height, map, problems };
        if widths.iter().any(|w| w.is_some_and(|(_, count)| count < height)) {
            grid.find_wrong_widths(&widths, table);
        }
        grid
    }

    fn find_wrong_widths(&mut self, widths: &[Option<(f64, usize)>], table: &Node) {
        let mut seen = Vec::new();
        for i in 0..self.map.len() {
            let cell = self.map[i];
            if cell == NONE || seen.contains(&cell) {
                continue;
            }
            seen.push(cell);
            let Some(node) = table.node_at(cell) else { continue };
            let columns = columns_of(node);
            let mut next: Option<Vec<Value>> = None;
            for j in 0..columns {
                let given = widths_of(node).and_then(|all| all.get(j)).and_then(Value::as_f64);
                if let Some((width, _)) = widths[(i + j) % self.width].filter(|(width, _)| given != Some(*width)) {
                    let all =
                        next.get_or_insert_with(|| widths_of(node).cloned().unwrap_or_else(|| vec![json!(0); columns]));
                    all.resize(columns, json!(0));
                    all[j] = number(width);
                }
            }
            if let Some(widths) = next {
                self.problems.insert(0, Problem::Widths { cell, widths });
            }
        }
    }

    /// The table that a cell is in, and where that begins inside.
    pub fn around(doc: &Node, cell: usize) -> (Self, usize) {
        let pos = doc.resolve(cell);
        let depth = pos.depth() - 1;
        (Self::of(pos.node(depth)), pos.start(depth))
    }

    pub fn find(&self, cell: usize) -> Rect {
        let i = self.map.iter().position(|place| *place == cell).expect("a cell of this table");
        let (left, top) = (i % self.width, i / self.width);
        let (mut right, mut bottom) = (left + 1, top + 1);
        while right < self.width && self.map[i + right - left] == cell {
            right += 1;
        }
        while bottom < self.height && self.map[i + self.width * (bottom - top)] == cell {
            bottom += 1;
        }
        Rect { left, top, right, bottom }
    }

    pub fn column(&self, cell: usize) -> usize {
        self.find(cell).left
    }

    /// The cell that covers a place.
    pub fn at(&self, row: usize, column: usize) -> usize {
        self.map[row * self.width + column]
    }

    /// The cell beside or below this one, or before or above it.
    pub fn next(&self, cell: usize, across: bool, forward: bool) -> Option<usize> {
        let Rect { left, right, top, bottom } = self.find(cell);
        let (edge, limit) = if across {
            (if forward { right } else { left }, self.width)
        } else {
            (if forward { bottom } else { top }, self.height)
        };
        let place = if forward { Some(edge).filter(|e| *e < limit) } else { edge.checked_sub(1) }?;
        Some(if across { self.at(top, place) } else { self.at(place, left) })
    }

    pub fn between(&self, a: usize, b: usize) -> Rect {
        let (a, b) = (self.find(a), self.find(b));
        Rect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }
    }

    /// The cells that begin in a rectangle.
    pub fn cells(&self, rect: Rect) -> Vec<usize> {
        let (mut out, mut seen) = (Vec::new(), Vec::new());
        for row in rect.top..rect.bottom {
            for column in rect.left..rect.right {
                let cell = self.at(row, column);
                if seen.contains(&cell) {
                    continue;
                }
                seen.push(cell);
                let from_left = column == rect.left && column > 0 && self.at(row, column - 1) == cell;
                let from_above = row == rect.top && row > 0 && self.at(row - 1, column) == cell;
                if !from_left && !from_above {
                    out.push(cell);
                }
            }
        }
        out
    }

    /// Where a cell that begins at this place is or would go.
    pub fn place(&self, row: usize, column: usize, table: &Node) -> usize {
        let start: usize = table.content().iter().take(row).map(Node::size).sum();
        let mut index = column + row * self.width;
        let end = (row + 1) * self.width;
        while index < end && self.map[index] < start {
            index += 1;
        }
        if index == end { start + table.child(row).size() - 1 } else { self.map[index] }
    }
}

fn width_of(table: &Node) -> usize {
    let mut width = 0;
    for (row, line) in table.content().iter().enumerate() {
        let above = table
            .content()
            .iter()
            .take(row)
            .enumerate()
            .flat_map(|(j, line)| line.content().iter().map(move |cell| (j, cell)));
        let reaching: usize = above.filter(|(j, cell)| j + rows_of(cell) > row).map(|(_, cell)| columns_of(cell)).sum();
        width = width.max(reaching + line.content().iter().map(columns_of).sum::<usize>());
    }
    width
}

/// Whole numbers as such, as they were written before.
pub fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }
}

/// The properties of a cell with some of its columns gone.
pub(crate) fn fewer_columns(attrs: &Value, at: usize, count: usize) -> Value {
    let mut attrs = attrs.clone();
    attrs["colspan"] = json!(attrs["colspan"].as_u64().unwrap_or(1).saturating_sub(count as u64));
    if let Some(widths) = attrs["colwidth"].as_array_mut() {
        widths.drain(at.min(widths.len())..(at + count).min(widths.len()));
        if !widths.iter().any(|w| w.as_f64().is_some_and(|w| w > 0.0)) {
            attrs["colwidth"] = Value::Null;
        }
    }
    attrs
}

pub(crate) fn more_columns(attrs: &Value, at: usize, count: usize) -> Value {
    let mut attrs = attrs.clone();
    attrs["colspan"] = json!(attrs["colspan"].as_u64().unwrap_or(1) + count as u64);
    if let Some(widths) = attrs["colwidth"].as_array_mut() {
        let at = at.min(widths.len());
        widths.splice(at..at, std::iter::repeat_n(json!(0), count));
    }
    attrs
}

pub(crate) fn with(attrs: &Value, name: &str, value: Value) -> Value {
    let mut attrs = attrs.clone();
    attrs[name] = value;
    attrs
}

/// Whether a cell begins here.
pub fn at_cell(pos: &Pos) -> bool {
    pos.parent().kind() == Kind::TableRow && pos.index(pos.depth()) < pos.parent().len()
}

pub fn same_table(a: &Pos, b: &Pos) -> bool {
    let depth = a.depth() - 1;
    a.depth() == b.depth() && a.pos >= b.start(depth) && a.pos <= b.end(depth)
}

/// Where the cell begins that a position is in.
pub fn cell_around(pos: &Pos) -> Option<usize> {
    (1..pos.depth()).rev().find(|d| pos.node(*d).kind() == Kind::TableRow).map(|d| pos.before(d + 1))
}

fn cell_near(pos: &Pos) -> Option<usize> {
    let (mut after, mut at) = (pos.node_after(), pos.pos);
    while let Some(node) = after {
        if node.kind().is_cell() {
            return Some(at);
        }
        after = node.content().first().cloned();
        at += 1;
    }
    let (mut before, mut at) = (pos.node_before(), pos.pos);
    while let Some(node) = before {
        if node.kind().is_cell() {
            return Some(at - node.size());
        }
        before = node.content().last().cloned();
        at = at.saturating_sub(1);
    }
    None
}

pub fn is_in_table(doc: &Node, selection: &Selection) -> bool {
    let head = doc.resolve(selection.head(doc));
    (1..=head.depth()).any(|d| head.node(d).kind() == Kind::TableRow)
}

/// The cell that a command is for, by where it begins.
pub fn selected_cell(doc: &Node, selection: &Selection) -> Option<usize> {
    match *selection {
        Selection::Cells { anchor, head } => Some(anchor.max(head)),
        Selection::Node(pos) if doc.node_at(pos).is_some_and(|node| node.kind() == Kind::TableCell) => Some(pos),
        _ => {
            let head = doc.resolve(selection.head(doc));
            cell_around(&head).or_else(|| cell_near(&head))
        }
    }
}

/// Whether the cells between two are whole rows, and whether they are whole columns.
pub(crate) fn whole(doc: &Node, anchor: usize, head: usize) -> (bool, bool) {
    let (grid, start) = Grid::around(doc, anchor);
    let (a, b) = (grid.find(anchor - start), grid.find(head - start));
    let rows = a.left.min(b.left) == 0 && a.right.max(b.right) == grid.width;
    let columns = a.top.min(b.top) == 0 && a.bottom.max(b.bottom) == grid.height;
    (rows, columns)
}

/// Selects the whole columns of two cells.
pub fn columns(doc: &Node, mut anchor: usize, mut head: usize) -> Selection {
    let (grid, start) = Grid::around(doc, anchor);
    let (a, b) = (grid.find(anchor - start), grid.find(head - start));
    let last = grid.height - 1;
    if a.top <= b.top {
        if a.top > 0 {
            anchor = start + grid.at(0, a.left);
        }
        if b.bottom < grid.height {
            head = start + grid.at(last, b.right - 1);
        }
    } else {
        if b.top > 0 {
            head = start + grid.at(0, b.left);
        }
        if a.bottom < grid.height {
            anchor = start + grid.at(last, a.right - 1);
        }
    }
    Selection::Cells { anchor, head }
}

/// Selects the whole rows of two cells.
pub fn rows(doc: &Node, mut anchor: usize, mut head: usize) -> Selection {
    let (grid, start) = Grid::around(doc, anchor);
    let (a, b) = (grid.find(anchor - start), grid.find(head - start));
    let last = grid.width - 1;
    if a.left <= b.left {
        if a.left > 0 {
            anchor = start + grid.at(a.top, 0);
        }
        if b.right < grid.width {
            head = start + grid.at(b.top, last);
        }
    } else {
        if b.left > 0 {
            head = start + grid.at(b.top, 0);
        }
        if a.right < grid.width {
            anchor = start + grid.at(a.top, last);
        }
    }
    Selection::Cells { anchor, head }
}

/// A copy of the cells between two, as rows or, if they are all, as the table.
pub(crate) fn cut_out(doc: &Node, anchor: usize, head: usize) -> Slice {
    let pos = doc.resolve(anchor);
    let depth = pos.depth() - 1;
    let (table, start) = (pos.node(depth), pos.start(depth));
    let grid = Grid::of(table);
    let rect = grid.between(anchor - start, head - start);
    let (rows, columns) = whole(doc, anchor, head);
    if rows && columns {
        return Slice::new(table.clone().into(), 1, 1);
    }
    let (mut lines, mut seen) = (Vec::new(), Vec::new());
    for row in rect.top..rect.bottom {
        let mut line = Vec::new();
        for column in rect.left..rect.right {
            let at = grid.at(row, column);
            if seen.contains(&at) {
                continue;
            }
            seen.push(at);
            let Some(mut cell) = table.node_at(at).cloned() else { continue };
            let own = grid.find(at);
            if own.left < rect.left || own.right > rect.right {
                let mut attrs = cell.attrs().value();
                if own.left < rect.left {
                    attrs = fewer_columns(&attrs, 0, rect.left - own.left);
                }
                if own.right > rect.right {
                    let extra = own.right - rect.right;
                    let left = attrs["colspan"].as_u64().unwrap_or(1) as usize - extra;
                    attrs = fewer_columns(&attrs, left, extra);
                }
                cell = if own.left < rect.left {
                    Node::filled(cell.kind(), &attrs)
                } else {
                    Node::with(cell.kind(), &attrs, cell.content().clone())
                };
            }
            if own.top < rect.top || own.bottom > rect.bottom {
                let rows = own.bottom.min(rect.bottom) - own.top.max(rect.top);
                let attrs = with(&cell.attrs().value(), "rowspan", json!(rows));
                cell = if own.top < rect.top {
                    Node::filled(cell.kind(), &attrs)
                } else {
                    Node::with(cell.kind(), &attrs, cell.content().clone())
                };
            }
            line.push(cell);
        }
        lines.push(table.child(row).copy(Fragment::from(line)));
    }
    Slice::new(lines.into(), 1, 1)
}
