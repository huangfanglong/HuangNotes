//! Cells that are pasted into a table.

use serde_json::{Value, json};

use super::{Grid, Rect, columns_of, fewer_columns, is_in_table, rows_of, selected_cell, with};
use crate::change::Change;
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Node, Slice};
use crate::select::Selection;

/// A rectangle of cells, by rows.
pub struct Cells {
    width: usize,
    height: usize,
    rows: Vec<Fragment>,
}

fn empty(kind: Kind) -> Node {
    Node::filled(kind, &Value::Null)
}

fn fitted(kind: Kind, slice: &Slice) -> Fragment {
    let node = empty(kind);
    let size = node.content().size();
    let mut change = Change::new(node);
    change.replace(0, size, slice);
    change.doc.content().clone()
}

/// The cells in a piece that was copied from a table.
pub fn pasted_cells(slice: &Slice) -> Option<Cells> {
    if slice.size() == 0 {
        return None;
    }
    let Slice { mut content, mut open_start, mut open_end } = slice.clone();
    while content.len() == 1 && ((open_start > 0 && open_end > 0) || content.first()?.kind() == Kind::Table) {
        open_start = open_start.saturating_sub(1);
        open_end = open_end.saturating_sub(1);
        content = content.first()?.content().clone();
    }
    let rows = match content.first()?.kind() {
        Kind::TableRow => {
            let last = content.len() - 1;
            let row = |(i, row): (usize, &Node)| {
                let left = if i > 0 { 0 } else { open_start.saturating_sub(1) };
                let right = if i < last { 0 } else { open_end.saturating_sub(1) };
                let cells = row.content().clone();
                if left + right > 0 { fitted(Kind::TableRow, &Slice::new(cells, left, right)) } else { cells }
            };
            content.iter().enumerate().map(row).collect()
        }
        kind if kind.is_cell() => {
            vec![if open_start + open_end > 0 {
                fitted(Kind::TableRow, &Slice::new(content, open_start, open_end))
            } else {
                content
            }]
        }
        _ => return None,
    };
    Some(rectangle(rows))
}

fn rectangle(mut rows: Vec<Fragment>) -> Cells {
    let mut widths: Vec<usize> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        for cell in row.iter() {
            let end = i + rows_of(cell);
            if widths.len() < end {
                widths.resize(end, 0);
            }
            widths[i..end].iter_mut().for_each(|width| *width += columns_of(cell));
        }
    }
    widths.resize(widths.len().max(rows.len()), 0);
    let width = widths.iter().copied().max().unwrap_or(0);
    for (r, own) in widths.iter().enumerate() {
        if r >= rows.len() {
            rows.push(Fragment::default());
        }
        if *own < width {
            rows[r] = rows[r].append(&vec![empty(Kind::TableCell); width - own].into());
        }
    }
    Cells { width, height: rows.len(), rows }
}

/// Repeats or cuts cells until they are this many.
fn clip(cells: Cells, new_width: usize, new_height: usize) -> Cells {
    let Cells { width, height, mut rows } = cells;
    if width != new_width {
        let mut added = vec![0; rows.len()];
        let mut next = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let (mut out, mut column, mut i) = (Vec::new(), added[r], 0);
            while column < new_width && !row.is_empty() {
                let mut cell = row.get(i % row.len()).expect("one of them").clone();
                let columns = columns_of(&cell);
                if column + columns > new_width {
                    let attrs = fewer_columns(&cell.attrs().value(), columns, column + columns - new_width);
                    cell = Node::with(cell.kind(), &attrs, cell.content().clone());
                }
                column += columns_of(&cell);
                for below in added.iter_mut().skip(r + 1).take(rows_of(&cell) - 1) {
                    *below += columns_of(&cell);
                }
                out.push(cell);
                i += 1;
            }
            next.push(out.into());
        }
        rows = next;
    }
    if height != new_height {
        let row = |r: usize| {
            let cut = |cell: &Node| {
                if r + rows_of(cell) <= new_height {
                    return cell.clone();
                }
                let left = new_height.saturating_sub(rows_of(cell)).max(1);
                Node::with(cell.kind(), &with(&cell.attrs().value(), "rowspan", json!(left)), cell.content().clone())
            };
            rows[r % height].iter().map(cut).collect::<Vec<_>>().into()
        };
        rows = (0..new_height).map(row).collect();
    }
    Cells { width: new_width, height: new_height, rows }
}

/// A table while cells are put into it.
struct Target {
    start: usize,
    table: Node,
    grid: Grid,
    since: usize,
}

impl Target {
    fn renew(&mut self, e: &Edit) {
        if let Some(table) = e.doc.node_at(self.start - 1) {
            self.table = table.clone();
            self.grid = Grid::of(table);
        }
        self.since = e.steps.len();
    }

    fn place(&self, e: &Edit, at: usize) -> usize {
        e.moved(self.start + at, true, self.since)
    }

    fn grow(&mut self, e: &mut Edit, width: usize, height: usize) {
        let mut any = false;
        if width > self.grid.width {
            any = true;
            let mut end = 0;
            for row in self.table.content().iter() {
                end += row.size();
                let kind = row.content().last().map_or(Kind::TableCell, Node::kind);
                let at = self.place(e, end - 1);
                e.insert(at, vec![empty(kind); width - self.grid.width]);
            }
        }
        if height > self.grid.height {
            any = true;
            let last = self.grid.height - 1;
            let kind = |column: usize| {
                let above =
                    if column < self.grid.width { self.table.node_at(self.grid.at(last, column)) } else { None };
                above.map_or(Kind::TableCell, Node::kind)
            };
            let row = Node::new(
                Kind::TableRow,
                (0..self.grid.width.max(width)).map(|column| empty(kind(column))).collect::<Vec<_>>(),
            );
            let at = self.place(e, self.table.size() - 2);
            e.insert(at, vec![row; height - self.grid.height]);
        }
        if any {
            self.renew(e);
        }
    }

    /// Cuts cells in two that reach over the upper or lower edge.
    fn cut_across(&mut self, e: &mut Edit, left: usize, right: usize, top: usize) {
        if top == 0 || top == self.grid.height {
            return;
        }
        let (mut any, mut column) = (false, left);
        while column < right {
            let at = self.grid.at(top, column);
            if self.grid.at(top - 1, column) == at {
                any = true;
                let cell = self.table.node_at(at).expect("a cell of this table").clone();
                let own = self.grid.find(at);
                let attrs = cell.attrs().value();
                let place = self.place(e, at);
                e.set_attrs(place, &with(&attrs, "rowspan", json!(top - own.top)));
                let below = self.place(e, self.grid.place(top, own.left, &self.table));
                let rest = own.top + rows_of(&cell) - top;
                e.insert(below, Node::filled(cell.kind(), &with(&attrs, "rowspan", json!(rest))));
                column += columns_of(&cell) - 1;
            }
            column += 1;
        }
        if any {
            self.renew(e);
        }
    }

    /// The same at the left or right edge.
    fn cut_down(&mut self, e: &mut Edit, top: usize, bottom: usize, left: usize) {
        if left == 0 || left == self.grid.width {
            return;
        }
        let (mut any, mut row) = (false, top);
        while row < bottom {
            let at = self.grid.at(row, left);
            if self.grid.at(row, left - 1) == at {
                any = true;
                let cell = self.table.node_at(at).expect("a cell of this table").clone();
                let own = self.grid.column(at);
                let attrs = cell.attrs().value();
                let place = self.place(e, at);
                e.set_attrs(place, &fewer_columns(&attrs, left - own, columns_of(&cell) - (left - own)));
                e.insert(place + cell.size(), Node::filled(cell.kind(), &fewer_columns(&attrs, 0, left - own)));
                row += rows_of(&cell) - 1;
            }
            row += 1;
        }
        if any {
            self.renew(e);
        }
    }
}

/// Puts cells over those of a table, from the caret on or into what is selected.
pub fn insert_cells(e: &mut Edit, slice: &Slice) -> bool {
    let selection = e.selection();
    if !is_in_table(&e.doc, &selection) {
        return false;
    }
    let pasted = pasted_cells(slice);
    let (start, rect, cells) = if let Selection::Cells { anchor, head } = selection {
        let (grid, start) = Grid::around(&e.doc, anchor);
        let rect = grid.between(anchor - start, head - start);
        let cells = pasted.unwrap_or_else(|| {
            let cell = Node::new(Kind::TableCell, fitted(Kind::TableCell, slice));
            Cells { width: 1, height: 1, rows: vec![cell.into()] }
        });
        (start, rect, clip(cells, rect.right - rect.left, rect.bottom - rect.top))
    } else {
        let Some(cells) = pasted else { return false };
        let Some(cell) = selected_cell(&e.doc, &selection) else { return false };
        let (grid, start) = Grid::around(&e.doc, cell);
        (start, grid.find(cell - start), cells)
    };
    let Rect { left, top, .. } = rect;
    let (right, bottom) = (left + cells.width, top + cells.height);
    let Some(table) = e.doc.node_at(start - 1).cloned() else { return false };
    let mut target = Target { start, grid: Grid::of(&table), table, since: e.steps.len() };
    target.grow(e, right, bottom);
    target.cut_across(e, left, right, top);
    target.cut_across(e, left, right, bottom);
    target.cut_down(e, top, bottom, left);
    target.cut_down(e, top, bottom, right);
    for row in top..bottom {
        let from = target.place(e, target.grid.place(row, left, &target.table));
        let to = target.place(e, target.grid.place(row, right, &target.table));
        e.replace(from, to, &Slice::closed(cells.rows[row - top].clone()));
    }
    target.renew(e);
    let anchor = start + target.grid.place(top, left, &target.table);
    let head = start + target.grid.place(bottom - 1, right - 1, &target.table);
    e.select(Selection::Cells { anchor, head });
    true
}
