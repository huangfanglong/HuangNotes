//! Keeping tables rectangular, whatever was deleted or pasted.

use serde_json::json;

use super::{Grid, Problem, columns_of, fewer_columns, rows, rows_of, with};
use crate::change::Change;
use crate::edit::Edit;
use crate::model::{Kind, Node};
use crate::select::Selection;

/// Puts tables in order that a change has left with gaps.
pub fn repair(e: &mut Edit, old: &Node) {
    let mut tables = Vec::new();
    changed(old, &e.doc, 0, &mut |node, pos| {
        if node.kind() == Kind::Table {
            tables.push((node.clone(), pos));
        }
    });
    for (table, pos) in tables {
        repair_one(e, &table, pos);
    }
}

/// Calls `visit` with all nodes that weren't there before.
fn changed(old: &Node, new: &Node, mut offset: usize, visit: &mut dyn FnMut(&Node, usize)) {
    let mut j = 0;
    for (i, child) in new.content().iter().enumerate() {
        if let Some(same) = (j..old.len().min(i + 3)).find(|at| old.child(*at).is(child)) {
            j = same + 1;
            offset += child.size();
            continue;
        }
        visit(child, offset);
        if j < old.len() && old.child(j).same_markup(child) {
            changed(old.child(j), child, offset + 1, visit);
        } else {
            child.descendants(&mut |node, pos, _| {
                visit(node, offset + 1 + pos);
                true
            });
        }
        offset += child.size();
    }
}

fn repair_one(e: &mut Edit, table: &Node, pos: usize) {
    let grid = Grid::of(table);
    if grid.problems.is_empty() {
        return;
    }
    let mut missing = vec![0; grid.height];
    for problem in &grid.problems {
        let place = |e: &Change, cell: usize| e.moved(pos + 1 + cell, true, 0);
        match problem {
            Problem::Collision { row, cell, count } => {
                let Some(node) = table.node_at(*cell) else { continue };
                (0..rows_of(node)).filter_map(|j| row.checked_add(j)).for_each(|row| {
                    if let Some(missing) = missing.get_mut(row) {
                        *missing += count;
                    }
                });
                let at = place(e, *cell);
                e.set_attrs(at, &fewer_columns(&node.attrs().value(), columns_of(node) - count, *count));
            }
            Problem::Missing { row, count } => missing[*row] += count,
            Problem::Overlong { cell, count } => {
                let Some(node) = table.node_at(*cell) else { continue };
                let at = place(e, *cell);
                e.set_attrs(at, &with(&node.attrs().value(), "rowspan", json!(rows_of(node) - count)));
            }
            Problem::Widths { cell, widths } => {
                let Some(node) = table.node_at(*cell) else { continue };
                let at = place(e, *cell);
                e.set_attrs(at, &with(&node.attrs().value(), "colwidth", json!(widths)));
            }
            Problem::Empty => {
                let at = e.moved(pos, true, 0);
                e.delete(at, at + table.size());
            }
        }
    }
    let first = missing.iter().position(|n| *n > 0);
    let last = missing.iter().rposition(|n| *n > 0);
    let mut start = pos + 1;
    for (i, row) in table.content().iter().enumerate() {
        let end = start + row.size();
        if missing[i] > 0 {
            let kind = row.content().first().map_or(Kind::TableCell, Node::kind);
            let cells = vec![Node::filled(kind, &serde_json::Value::Null); missing[i]];
            let at_start = (i == 0 || first == Some(i - 1)) && last == Some(i);
            let side = e.moved(if at_start { start + 1 } else { end - 1 }, true, 0);
            e.insert(side, cells);
        }
        start = end;
    }
}

/// Selects cells where a selection covers them, and nothing across the edges of cells.
pub fn settle_selection(e: &mut Edit) {
    let selection = e.selection();
    let doc = e.doc.clone();
    let next = match selection {
        Selection::Node(pos) => match doc.node_at(pos) {
            Some(node) if node.kind().is_cell() => Some(Selection::Cells { anchor: pos, head: pos }),
            Some(node) if node.kind() == Kind::TableRow => Some(rows(&doc, pos + 1, pos + 1)),
            Some(node) if node.kind() == Kind::Table => {
                let grid = Grid::of(node);
                let last = pos + 1 + grid.at(grid.height - 1, grid.width - 1);
                Some(Selection::Cells { anchor: pos + 2, head: last })
            }
            _ => None,
        },
        Selection::Text { .. } => {
            let (from, to) = (selection.from(&doc), selection.to(&doc));
            if is_across_edge(&doc, from, to) {
                Some(Selection::caret(from))
            } else {
                let (start, end) = (doc.resolve(from), doc.resolve(to));
                let cell = |pos: &crate::model::Pos| {
                    (1..=pos.depth()).rev().find(|d| pos.node(*d).kind().is_cell()).map(|d| pos.node(d).clone())
                };
                let same = match (cell(&start), cell(&end)) {
                    (Some(a), Some(b)) => a.is(&b),
                    (a, b) => a.is_none() && b.is_none(),
                };
                (!same && end.offset == 0)
                    .then(|| Selection::Text { anchor: start.start(start.depth()), head: start.end(start.depth()) })
            }
        }
        _ => None,
    };
    if let Some(next) = next {
        e.select(next);
    }
}

/// Whether only the edges of two neighbouring cells lie between two positions.
fn is_across_edge(doc: &Node, from: usize, to: usize) -> bool {
    if from == to || from + 6 < to {
        return false;
    }
    let (start, end) = (doc.resolve(from), doc.resolve(to));
    let (mut after, mut before) = (from, to);
    let mut depth = start.depth();
    while start.after(depth + 1) >= start.end(depth) {
        if depth == 0 {
            return false;
        }
        depth -= 1;
        after += 1;
    }
    for d in (0..=end.depth()).rev() {
        if end.before(d + 1) > end.start(d) {
            break;
        }
        before -= 1;
    }
    after == before && matches!(start.node(depth).kind(), Kind::TableRow | Kind::Table)
}
