//! Where rows and columns lie, in pixels.

use std::collections::BTreeMap;

use crate::address::Range;

/// Multiples of four stay whole pixels when Windows scales by 125 or 150 %, so all rows
/// come out equally high.
pub const ROW: f32 = 24.0;
pub const COLUMN: i32 = 104;
/// Height of the column names.
pub const HEAD: f32 = ROW;
/// Space beside the text of a cell.
pub const PAD: f32 = 7.0;

/// The left edges of all columns and the right edge of the last.
#[derive(Clone, Debug, PartialEq)]
pub struct Edges(Vec<f32>);

impl Edges {
    pub fn new(columns: i32, widths: &BTreeMap<i32, i32>) -> Self {
        let mut at = 0;
        let ends = (0..columns).map(|col| {
            at += widths.get(&col).copied().unwrap_or(COLUMN);
            at as f32
        });
        Self([0.0].into_iter().chain(ends).collect())
    }

    /// Where a column begins. Behind the last one that is where it ends.
    pub fn left(&self, col: i32) -> f32 {
        let col = (col.max(0) as usize).min(self.0.len() - 1);
        self.0[col]
    }

    pub fn right(&self, col: i32) -> f32 {
        self.left(col + 1)
    }

    pub fn width(&self, col: i32) -> f32 {
        self.right(col) - self.left(col)
    }

    /// The number of the last column.
    pub fn last(&self) -> i32 {
        self.0.len() as i32 - 2
    }

    /// The column at a distance from the start of the first one.
    pub fn column_at(&self, x: f32) -> i32 {
        let begun = self.0.partition_point(|edge| *edge <= x) as i32;
        (begun - 1).clamp(0, self.last().max(0))
    }
}

/// Room for the row numbers.
pub fn head_width(rows: i32) -> f32 {
    (rows.to_string().len() as f32 * 8.0 + 18.0).max(42.0)
}

/// Frozen lines have to leave some of the window to the lines that scroll.
pub fn pinned(count: i32, room: f32, end: impl Fn(i32) -> f32) -> i32 {
    (1..=count).rev().find(|count| end(*count) <= room * 0.7).unwrap_or(0)
}

/// Sides of an outline that are left out, as the range goes on in another part of the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Open {
    pub top: bool,
    pub left: bool,
    pub bottom: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub open: Open,
}

/// The outline of the part of a range that lies in one pane. It covers the grid lines
/// around the cells, except at the very edge, where names stand.
pub fn outline(range: Range, pane: Range, edges: &Edges, head: f32) -> Option<Outline> {
    let top = range.top.max(pane.top);
    let left = range.left.max(pane.left);
    let bottom = range.bottom.min(pane.bottom);
    let right = range.right.min(pane.right).min(edges.last());
    if top > bottom || left > right {
        return None;
    }
    let x = if left == 0 { 0.0 } else { 1.0 };
    let y = if top == 0 { 0.0 } else { 1.0 };
    Some(Outline {
        left: head + edges.left(left) - x,
        top: HEAD + top as f32 * ROW - y,
        width: edges.right(right) - edges.left(left) + x,
        height: (bottom - top + 1) as f32 * ROW + y,
        open: Open {
            top: range.top < pane.top,
            left: range.left < pane.left,
            bottom: range.bottom > pane.bottom,
            right: range.right > pane.right,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges() -> Edges {
        Edges::new(26, &BTreeMap::from([(1, 60)]))
    }

    #[test]
    fn a_point_is_in_a_column() {
        let found = [0.0, 103.0, 104.0, 163.0, 164.0, 99_999.0].map(|x| edges().column_at(x));
        assert_eq!(found, [0, 0, 1, 1, 2, 25]);
    }

    #[test]
    fn an_outline_is_open_where_it_goes_on_in_another_pane() {
        let range = Range { top: 0, left: 0, bottom: 4, right: 1 };
        let body = Range { top: 2, left: 0, bottom: 99, right: 25 };
        let expected = Outline {
            left: 40.0,
            top: HEAD + 2.0 * ROW - 1.0,
            width: 164.0,
            height: 3.0 * ROW + 1.0,
            open: Open { top: true, ..Open::default() },
        };
        assert_eq!(outline(range, body, &edges(), 40.0), Some(expected));
        assert_eq!(outline(Range { bottom: 1, ..range }, body, &edges(), 40.0), None);
    }

    #[test]
    fn no_more_is_frozen_than_leaves_room_to_scroll() {
        assert_eq!(pinned(3, 1000.0, |count| count as f32 * 26.0), 3);
        assert_eq!(pinned(100, 260.0, |count| count as f32 * 26.0), 7);
    }
}
