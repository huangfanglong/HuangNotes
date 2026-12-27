//! What is selected, and where the keys take it.

use crate::address::{Axis, Position, Range};

/// Whole rows, columns or the whole sheet, however far it grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    Rows,
    Columns,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The cell that typing goes to.
    pub active: Position,
    /// The corner that stays and the corner that moves when the selection grows.
    pub anchor: Position,
    pub head: Position,
    pub whole: Option<Whole>,
}

/// The parts of a sheet that moving about needs.
pub trait Ground {
    /// How many rows and columns there are.
    fn size(&self) -> (i32, i32);
    fn is_filled(&self, at: Position) -> bool;
}

impl Selection {
    pub fn at(position: Position) -> Self {
        Self { active: position, anchor: position, head: position, whole: None }
    }

    pub fn over(range: Range) -> Self {
        Self { head: range.end(), ..Self::at(range.start()) }
    }

    /// Whole lines, from one to another.
    pub fn lines(axis: Axis, from: i32, to: i32) -> Self {
        let (at, whole): (fn(i32) -> Position, _) = match axis {
            Axis::Row => (|row| Position::new(row, 0), Whole::Rows),
            Axis::Col => (|col| Position::new(0, col), Whole::Columns),
        };
        Self { head: at(to), whole: Some(whole), ..Self::at(at(from)) }
    }

    /// The cells it covers in a sheet of this size.
    pub fn range(&self, (rows, columns): (i32, i32)) -> Range {
        let range = Range::span(self.anchor, self.head);
        let range = if self.has_whole(Axis::Row) { range.with_lines(Axis::Col, 0, columns - 1) } else { range };
        if self.has_whole(Axis::Col) { range.with_lines(Axis::Row, 0, rows - 1) } else { range }
    }

    /// Whether it goes along the lines of this kind from end to end.
    pub fn has_whole(&self, axis: Axis) -> bool {
        let own = if axis == Axis::Row { Whole::Rows } else { Whole::Columns };
        self.whole.is_some_and(|whole| whole == own || whole == Whole::All)
    }

    /// Kept inside a sheet that has become smaller.
    pub fn fitted(self, (rows, columns): (i32, i32)) -> Self {
        let fit = |at: Position| Position::new(at.row.min(rows - 1).max(0), at.col.min(columns - 1).max(0));
        Self { active: fit(self.active), anchor: fit(self.anchor), head: fit(self.head), ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// The place so many cells on.
    fn from(self, at: Position, count: i32) -> Position {
        match self {
            Self::Up => Position { row: at.row - count, ..at },
            Self::Down => Position { row: at.row + count, ..at },
            Self::Left => Position { col: at.col - count, ..at },
            Self::Right => Position { col: at.col + count, ..at },
        }
    }
}

fn is_inside(at: Position, ground: &dyn Ground) -> bool {
    let (rows, columns) = ground.size();
    (0..rows).contains(&at.row) && (0..columns).contains(&at.col)
}

/// So many cells on, or as far as the sheet goes.
pub fn step(from: Position, direction: Direction, ground: &dyn Ground, count: i32) -> Position {
    let (rows, columns) = ground.size();
    let Position { row, col } = direction.from(from, count);
    Position::new(row.min(rows - 1).max(0), col.min(columns - 1).max(0))
}

/// Ctrl+arrow: to the end of the filled cells, or over a gap to the next ones.
pub fn edge(from: Position, direction: Direction, ground: &dyn Ground) -> Position {
    let next = |at| Some(direction.from(at, 1)).filter(|at| is_inside(*at, ground));
    let Some(mut here) = next(from) else { return from };
    if ground.is_filled(from) && ground.is_filled(here) {
        while let Some(ahead) = next(here).filter(|at| ground.is_filled(*at)) {
            here = ahead;
        }
        return here;
    }
    while !ground.is_filled(here) {
        let Some(ahead) = next(here) else { break };
        here = ahead;
    }
    here
}

/// The block of filled cells around a cell, bounded by empty rows and columns.
pub fn region(from: Position, ground: &dyn Ground) -> Range {
    let (rows, columns) = ground.size();
    let mut range = Range::from(from);
    // One cell wider than the block: cells that touch at a corner belong together.
    let row = |r: &Range, row: i32| {
        ((r.left - 1).max(0)..=(r.right + 1).min(columns - 1)).any(|col| ground.is_filled(Position::new(row, col)))
    };
    let column = |r: &Range, col: i32| {
        ((r.top - 1).max(0)..=(r.bottom + 1).min(rows - 1)).any(|row| ground.is_filled(Position::new(row, col)))
    };
    loop {
        let before = range;
        while range.bottom < rows - 1 && row(&range, range.bottom + 1) {
            range.bottom += 1;
        }
        while range.top > 0 && row(&range, range.top - 1) {
            range.top -= 1;
        }
        while range.right < columns - 1 && column(&range, range.right + 1) {
            range.right += 1;
        }
        while range.left > 0 && column(&range, range.left - 1) {
            range.left -= 1;
        }
        if range == before {
            return range;
        }
    }
}

/// Enter and Tab walk through a selection of several cells and start over at its end.
/// Tab goes along the rows and Enter down the columns.
pub fn within(selection: Selection, range: Range, by: Axis, back: bool) -> Selection {
    let from = if range.contains(selection.active) { selection.active } else { selection.anchor };
    let (rows, columns) = (i64::from(range.height()), i64::from(range.width()));
    let (row, col) = (i64::from(from.row - range.top), i64::from(from.col - range.left));
    let place = if by == Axis::Col { row * columns + col } else { col * rows + row };
    let next = (place + if back { -1 } else { 1 }).rem_euclid(rows * columns);
    let (row, col) = if by == Axis::Col { (next / columns, next % columns) } else { (next % rows, next / rows) };
    Selection { active: Position::new(range.top + row as i32, range.left + col as i32), ..selection }
}
