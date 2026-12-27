//! Adding, removing, joining and dividing cells.

use serde_json::{Value, json};

use super::{
    Grid, Rect, cell_around, columns_of, fewer_columns, is_in_table, more_columns, number, rows_of, selected_cell,
    widths_of, with,
};
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Node, Slice};
use crate::select::Selection;

/// What a command works on: some cells of a table.
struct Picked {
    rect: Rect,
    start: usize,
    grid: Grid,
    table: Node,
}

impl Picked {
    fn of(e: &mut Edit) -> Option<Self> {
        let selection = e.selection();
        if !is_in_table(&e.doc, &selection) {
            return None;
        }
        let cell = selected_cell(&e.doc, &selection)?;
        let pos = e.doc.resolve(cell);
        let depth = pos.depth() - 1;
        let (table, start) = (pos.node(depth).clone(), pos.start(depth));
        let grid = Grid::of(&table);
        let rect = match selection {
            Selection::Cells { anchor, head } => grid.between(anchor - start, head - start),
            _ => grid.find(cell - start),
        };
        Some(Self { rect, start, grid, table })
    }

    /// Looks at the table again after a change.
    fn renew(&mut self, e: &Edit) -> bool {
        let Some(table) = e.doc.node_at(self.start - 1).filter(|node| node.kind() == Kind::Table) else { return false };
        self.table = table.clone();
        self.grid = Grid::of(table);
        true
    }

    fn cell(&self, at: usize) -> &Node {
        self.table.node_at(at).expect("a cell of this table")
    }

    fn is_header(&self, at: usize) -> bool {
        self.cell(at).kind() == Kind::TableHeader
    }
}

fn empty(kind: Kind) -> Node {
    Node::filled(kind, &Value::Null)
}

/// Puts a table in at the caret.
pub fn insert_table(e: &mut Edit, rows: usize, columns: usize, header: bool) -> bool {
    let row = |kind: Kind| Node::new(Kind::TableRow, vec![empty(kind); columns]);
    let lines = (0..rows).map(|i| row(if header && i == 0 { Kind::TableHeader } else { Kind::TableCell }));
    let table = Node::new(Kind::Table, lines.collect::<Vec<_>>());
    let (from, _) = e.selected();
    e.replace_selection_with(table, true);
    e.select_near((from + 1).min(e.doc.content().size()), true);
    true
}

pub fn add_column(e: &mut Edit, after: bool) -> bool {
    let Some(picked) = Picked::of(e) else { return false };
    let column = if after { picked.rect.right } else { picked.rect.left };
    insert_column(e, &picked, column);
    true
}

fn insert_column(e: &mut Edit, Picked { grid, start, table, .. }: &Picked, column: usize) {
    let since = e.steps.len();
    let beside = column.saturating_sub(1);
    let header = (0..grid.height)
        .all(|row| table.node_at(grid.at(row, beside)).is_some_and(|cell| cell.kind() == Kind::TableHeader));
    // Beside a column of headings comes one of plain cells at the edge.
    let like =
        if header { if column == 0 || column == grid.width { None } else { Some(column) } } else { Some(beside) };
    let mut row = 0;
    while row < grid.height {
        if column > 0 && column < grid.width && grid.at(row, column - 1) == grid.at(row, column) {
            let at = grid.at(row, column);
            let cell = table.node_at(at).expect("a cell of this table");
            let pos = e.moved(start + at, true, since);
            e.set_attrs(pos, &more_columns(&cell.attrs().value(), column - grid.column(at), 1));
            row += rows_of(cell);
        } else {
            let kind = like.and_then(|like| table.node_at(grid.at(row, like))).map_or(Kind::TableCell, Node::kind);
            let pos = e.moved(start + grid.place(row, column, table), true, since);
            e.insert(pos, empty(kind));
            row += 1;
        }
    }
}

fn remove_column(e: &mut Edit, Picked { grid, start, table, .. }: &Picked, column: usize) {
    let since = e.steps.len();
    let mut row = 0;
    while row < grid.height {
        let at = grid.at(row, column);
        let cell = table.node_at(at).expect("a cell of this table");
        let pos = e.moved(start + at, true, since);
        let wide = (column > 0 && grid.at(row, column - 1) == at)
            || (column + 1 < grid.width && grid.at(row, column + 1) == at);
        if wide {
            e.set_attrs(pos, &fewer_columns(&cell.attrs().value(), column - grid.column(at), 1));
        } else {
            e.delete(pos, pos + cell.size());
        }
        row += rows_of(cell);
    }
}

/// Keeps the caret in the table that something was deleted from.
fn stay_in(e: &mut Edit, table: usize, since: usize) {
    let table = e.moved(table, true, since);
    let (from, _) = e.selected();
    let at = e.doc.resolve(from);
    let around = (1..=at.depth()).rev().find(|d| at.node(*d).kind() == Kind::Table).map(|d| at.before(d));
    if around == Some(table) {
        return;
    }
    if let Some(end) = e.doc.node_at(table).map(|node| table + node.size() - 1) {
        e.select_near(end, false);
    }
}

pub fn delete_column(e: &mut Edit) -> bool {
    let Some(mut picked) = Picked::of(e) else { return false };
    let Rect { left, right, .. } = picked.rect;
    if left == 0 && right == picked.grid.width {
        return false;
    }
    let since = e.steps.len();
    for column in (left..right).rev() {
        remove_column(e, &picked, column);
        if column == left || !picked.renew(e) {
            break;
        }
    }
    stay_in(e, picked.start - 1, since);
    true
}

pub fn add_row(e: &mut Edit, after: bool) -> bool {
    let Some(picked) = Picked::of(e) else { return false };
    let row = if after { picked.rect.bottom } else { picked.rect.top };
    insert_row(e, &picked, row);
    true
}

fn insert_row(e: &mut Edit, Picked { grid, start, table, .. }: &Picked, row: usize) {
    let pos = start + table.content().iter().take(row).map(Node::size).sum::<usize>();
    let beside = row.saturating_sub(1);
    let header = (0..grid.width)
        .all(|column| table.node_at(grid.at(beside, column)).is_some_and(|cell| cell.kind() == Kind::TableHeader));
    let like = if header { if row == 0 || row == grid.height { None } else { Some(row) } } else { Some(beside) };
    let mut cells = Vec::new();
    let mut column = 0;
    while column < grid.width {
        if row > 0 && row < grid.height && grid.at(row, column) == grid.at(row - 1, column) {
            let at = grid.at(row, column);
            let cell = table.node_at(at).expect("a cell of this table");
            e.set_attrs(start + at, &with(&cell.attrs().value(), "rowspan", json!(rows_of(cell) + 1)));
            column += columns_of(cell);
        } else {
            let kind = like.and_then(|like| table.node_at(grid.at(like, column))).map_or(Kind::TableCell, Node::kind);
            cells.push(empty(kind));
            column += 1;
        }
    }
    e.insert(pos, Node::new(Kind::TableRow, cells));
}

fn remove_row(e: &mut Edit, Picked { grid, start, table, .. }: &Picked, row: usize) {
    let pos: usize = table.content().iter().take(row).map(Node::size).sum();
    let since = e.steps.len();
    e.delete(start + pos, start + pos + table.child(row).size());
    let mut column = 0;
    let mut seen = Vec::new();
    while column < grid.width {
        let at = grid.at(row, column);
        let cell = table.node_at(at).expect("a cell of this table");
        if seen.contains(&at) {
            column += 1;
            continue;
        }
        seen.push(at);
        if row > 0 && at == grid.at(row - 1, column) {
            let pos = e.moved(start + at, true, since);
            e.set_attrs(pos, &with(&cell.attrs().value(), "rowspan", json!(rows_of(cell) - 1)));
            column += columns_of(cell) - 1;
        } else if row + 1 < grid.height && at == grid.at(row + 1, column) {
            let copy = Node::with(
                cell.kind(),
                &with(&cell.attrs().value(), "rowspan", json!(rows_of(cell) - 1)),
                cell.content().clone(),
            );
            let pos = e.moved(start + grid.place(row + 1, column, table), true, since);
            e.insert(pos, copy);
            column += columns_of(cell) - 1;
        }
        column += 1;
    }
}

pub fn delete_row(e: &mut Edit) -> bool {
    let Some(mut picked) = Picked::of(e) else { return false };
    let Rect { top, bottom, .. } = picked.rect;
    if top == 0 && bottom == picked.grid.height {
        return false;
    }
    let since = e.steps.len();
    for row in (top..bottom).rev() {
        remove_row(e, &picked, row);
        if row == top || !picked.renew(e) {
            break;
        }
    }
    stay_in(e, picked.start - 1, since);
    true
}

fn is_empty(cell: &Node) -> bool {
    cell.len() == 1 && cell.child(0).kind().is_textblock() && cell.child(0).is_empty()
}

fn reaches_out(grid: &Grid, rect: Rect) -> bool {
    let sides = (rect.top..rect.bottom).any(|row| {
        (rect.left > 0 && grid.at(row, rect.left) == grid.at(row, rect.left - 1))
            || (rect.right < grid.width && grid.at(row, rect.right - 1) == grid.at(row, rect.right))
    });
    sides
        || (rect.left..rect.right).any(|column| {
            (rect.top > 0 && grid.at(rect.top, column) == grid.at(rect.top - 1, column))
                || (rect.bottom < grid.height && grid.at(rect.bottom - 1, column) == grid.at(rect.bottom, column))
        })
}

/// Makes one cell of those that are selected.
pub fn merge_cells(e: &mut Edit) -> bool {
    match e.selection() {
        Selection::Cells { anchor, head } if anchor != head => {}
        _ => return false,
    }
    let Some(picked) = Picked::of(e) else { return false };
    let (rect, start) = (picked.rect, picked.start);
    if reaches_out(&picked.grid, rect) {
        return false;
    }
    let since = e.steps.len();
    let (mut seen, mut content) = (Vec::new(), Fragment::default());
    for row in rect.top..rect.bottom {
        for column in rect.left..rect.right {
            let at = picked.grid.at(row, column);
            if seen.contains(&at) {
                continue;
            }
            if !seen.is_empty() {
                let cell = picked.cell(at);
                if !is_empty(cell) {
                    content = content.append(cell.content());
                }
                let pos = e.moved(start + at, true, since);
                e.delete(pos, pos + cell.size());
            }
            seen.push(at);
        }
    }
    let Some(&first) = seen.first() else { return true };
    let cell = picked.cell(first);
    let columns = columns_of(cell);
    let attrs = more_columns(&cell.attrs().value(), columns, rect.right - rect.left - columns);
    e.set_attrs(start + first, &with(&attrs, "rowspan", json!(rect.bottom - rect.top)));
    if content.size() > 0 {
        let end = first + 1 + cell.content().size();
        let from = if is_empty(cell) { first + 1 } else { end };
        e.replace_with(start + from, start + end, content);
    }
    e.select(Selection::Cells { anchor: start + first, head: start + first });
    true
}

/// Makes several cells of one that reaches over more than one place.
pub fn split_cell(e: &mut Edit) -> bool {
    let selection = e.selection();
    let pos = match selection {
        Selection::Cells { anchor, head } if anchor == head => anchor,
        Selection::Cells { .. } => return false,
        _ => {
            let (from, _) = e.selected();
            let Some(pos) = cell_around(&e.doc.resolve(from)) else { return false };
            pos
        }
    };
    let Some(cell) = e.doc.node_at(pos).filter(|node| node.kind().is_cell()).cloned() else { return false };
    if columns_of(&cell) == 1 && rows_of(&cell) == 1 {
        return false;
    }
    let Some(picked) = Picked::of(e) else { return false };
    let (rect, since) = (picked.rect, e.steps.len());
    let base = with(&with(&cell.attrs().value(), "rowspan", json!(1)), "colspan", json!(1));
    let attrs = |i: usize| match widths_of(&cell) {
        Some(widths) => {
            let own = widths.get(i).filter(|w| w.as_f64().is_some_and(|w| w > 0.0));
            with(&base, "colwidth", own.map_or(Value::Null, |w| json!([w])))
        }
        None => base.clone(),
    };
    let mut last = None;
    for row in rect.top..rect.bottom {
        let mut at = picked.grid.place(row, rect.left, &picked.table);
        if row == rect.top {
            at += cell.size();
        }
        for column in rect.left..rect.right {
            if column == rect.left && row == rect.top {
                continue;
            }
            let place = e.moved(picked.start + at, true, since);
            last = Some(place);
            e.insert(place, Node::filled(cell.kind(), &attrs(column - rect.left)));
        }
    }
    e.set_attrs(pos, &attrs(0));
    if matches!(selection, Selection::Cells { .. }) {
        e.select(Selection::Cells { anchor: pos, head: last.unwrap_or(pos) });
    }
    true
}

/// Which cells become headings, or plain ones if they are headings already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    Row,
    Column,
    Cell,
}

pub fn toggle_header(e: &mut Edit, header: Header) -> bool {
    let Some(picked) = Picked::of(e) else { return false };
    let grid = &picked.grid;
    let start = picked.start;
    if header == Header::Cell {
        let cells = grid.cells(picked.rect);
        let any = cells.iter().any(|at| picked.is_header(*at));
        for at in cells {
            if any == picked.is_header(at) {
                let kind = if any { Kind::TableCell } else { Kind::TableHeader };
                e.set_node(start + at, kind, &picked.cell(at).attrs().value());
            }
        }
        return true;
    }
    let row = Rect { left: 0, top: 0, right: grid.width, bottom: 1 };
    let column = Rect { left: 0, top: 0, right: 1, bottom: grid.height };
    let headed = |rect: Rect| grid.cells(rect).iter().all(|at| picked.is_header(*at));
    let (own, other) = if header == Header::Row { (row, column) } else { (column, row) };
    // The corner stays a heading for the other direction.
    let first = usize::from(headed(other));
    let rect = if header == Header::Row { Rect { left: first, ..own } } else { Rect { top: first, ..own } };
    let kind = if headed(own) { Kind::TableCell } else { Kind::TableHeader };
    for at in grid.cells(rect) {
        if let Some(cell) = e.doc.node_at(start + at).cloned() {
            e.set_node(start + at, kind, &cell.attrs().value());
        }
    }
    true
}

pub fn next_cell(e: &mut Edit, forward: bool) -> bool {
    let selection = e.selection();
    if !is_in_table(&e.doc, &selection) {
        return false;
    }
    let Some(cell) = selected_cell(&e.doc, &selection).map(|pos| e.doc.resolve(pos)) else { return false };
    let depth = cell.depth();
    let (row, table) = (cell.index(depth - 1), cell.node(depth - 1));
    let found = if forward {
        if cell.index(depth) + 1 < cell.parent().len() {
            cell.node_after().map(|node| cell.pos + node.size())
        } else {
            let mut start = cell.after(depth);
            table.content().iter().skip(row + 1).find_map(|line| {
                let own = start;
                start += line.size();
                (!line.is_empty()).then_some(own + 1)
            })
        }
    } else if let Some(before) = cell.node_before() {
        Some(cell.pos - before.size())
    } else {
        let mut end = cell.before(depth);
        table.content().iter().take(row).rev().find_map(|line| {
            let own = end;
            end -= line.size();
            line.content().last().map(|last| own - 1 - last.size())
        })
    };
    let Some(found) = found else { return false };
    let size = e.doc.node_at(found).map_or(0, Node::size);
    let inside = Selection::between(&e.doc, found, found + size);
    e.select(inside);
    true
}

/// What the tabulator does in a table: the next cell, or a new row behind the last one.
pub fn tab(e: &mut Edit, forward: bool) -> bool {
    if next_cell(e, forward) {
        return true;
    }
    let added = forward && add_row(e, true);
    if added {
        next_cell(e, true);
    }
    added
}

pub fn delete_table(e: &mut Edit) -> bool {
    let selection = e.selection();
    let at = e.doc.resolve(selection.ends(&e.doc).0);
    let Some(depth) = (1..=at.depth()).rev().find(|d| at.node(*d).kind() == Kind::Table) else { return false };
    e.delete(at.before(depth), at.after(depth));
    true
}

/// Deletes a table of which every cell is selected.
pub fn delete_if_whole(e: &mut Edit) -> bool {
    let Selection::Cells { head, .. } = e.selection() else { return false };
    let at = e.doc.resolve(head);
    let mut cells = 0;
    at.node(at.depth() - 1).descendants(&mut |node, _, _| {
        cells += usize::from(node.kind().is_cell());
        node.kind() != Kind::Table
    });
    cells == e.ranges().len() && delete_table(e)
}

/// Empties the selected cells.
pub fn clear_cells(e: &mut Edit) -> bool {
    let Selection::Cells { anchor, head } = e.selection() else { return false };
    let since = e.steps.len();
    let (grid, start) = Grid::around(&e.doc, anchor);
    let blank = empty(Kind::TableCell).content().clone();
    for at in grid.cells(grid.between(anchor - start, head - start)) {
        let Some(cell) = e.docs.get(since).unwrap_or(&e.doc).node_at(start + at).cloned() else { continue };
        if *cell.content() != blank {
            let (from, to) = (e.moved(start + at + 1, true, since), e.moved(start + at + cell.size() - 1, true, since));
            e.replace(from, to, &Slice::closed(blank.clone()));
        }
    }
    true
}

/// The properties of all cells of the table around a cell, to put them back.
pub fn cells_of(doc: &Node, cell: usize) -> Vec<(usize, Value)> {
    let at = doc.resolve(cell);
    let depth = at.depth() - 1;
    let (table, start) = (at.node(depth), at.start(depth));
    let mut all = Vec::new();
    table.descendants(&mut |node, pos, _| {
        if node.kind().is_cell() {
            all.push((start + pos, node.attrs().value()));
        }
        node.kind() == Kind::TableRow
    });
    all
}

/// Makes the column that ends with a cell this wide.
pub fn set_width(e: &mut Edit, cell: usize, width: f64) -> bool {
    let at = e.doc.resolve(cell);
    let depth = at.depth() - 1;
    let (table, start) = (at.node(depth).clone(), at.start(depth));
    let grid = Grid::of(&table);
    let Some(last) = table.node_at(cell - start).map(columns_of) else { return false };
    let column = grid.column(cell - start) + last - 1;
    let since = e.steps.len();
    for row in 0..grid.height {
        let own = grid.at(row, column);
        if row > 0 && own == grid.at(row - 1, column) {
            continue;
        }
        let Some(node) = table.node_at(own) else { continue };
        let index = if columns_of(node) == 1 { 0 } else { column - grid.column(own) };
        let mut widths = widths_of(node).cloned().unwrap_or_else(|| vec![json!(0); columns_of(node)]);
        if widths.get(index).and_then(Value::as_f64) == Some(width) {
            continue;
        }
        if let Some(own) = widths.get_mut(index) {
            *own = number(width);
        }
        e.set_attrs(start + own, &with(&node.attrs().value(), "colwidth", Value::Array(widths)));
    }
    e.steps.len() > since
}
