//! What the pointer does on the grid: selecting, pointing at cells for a formula, filling,
//! resizing.

use crate::address::{Axis, Position, Range};
use crate::content::{NARROWEST, WIDEST};
use crate::entry::Place;
use crate::fill::Mode;
use crate::geometry::{COLUMN, HEAD, ROW};
use crate::selection::{Selection, Whole};
use crate::sheet::Sheet;

/// Less than this is a hand that isn't quite still.
const REACH: f32 = 4.0;
/// The grid scrolls by at most this much at a time while the pointer is held outside.
const FASTEST: f32 = 60.0;

/// Where the pointer is, in the window onto the grid, and what is held with it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moment {
    pub x: f32,
    pub y: f32,
    /// How far it has gone since the press.
    pub way: (f32, f32),
    pub shift: bool,
    /// Ctrl, or on a Mac the command key.
    pub main: bool,
    pub touch: bool,
    /// The how manieth press in quick succession this is.
    pub clicks: u32,
}

#[derive(Clone, Debug, Default)]
enum Task {
    #[default]
    Nothing,
    /// The selection that the press began. Its head follows.
    Select(Selection),
    Point(Selection),
    /// A finger, which selects only when it doesn't move. It scrolls from here.
    Touch {
        selection: Selection,
        from: f32,
    },
    /// With Ctrl held, the other way of filling.
    Fill {
        flip: bool,
    },
    Width {
        cols: Vec<i32>,
        before: f32,
    },
}

/// A press that is held.
#[derive(Clone, Debug, Default)]
pub struct Pull {
    task: Task,
    /// The pointer has moved far enough to mean it.
    moving: bool,
    /// The grid scrolls on, so the next frame looks again.
    pub scrolling: bool,
    last: Moment,
}

/// Names of rows and columns stand for all their cells.
fn whole_at(sheet: &Sheet, x: f32, y: f32) -> Option<Whole> {
    match (x < sheet.head(), y < HEAD) {
        (true, true) => Some(Whole::All),
        (false, true) => Some(Whole::Columns),
        (true, false) => Some(Whole::Rows),
        (false, false) => None,
    }
}

/// How far a point lies outside, in steps for scrolling.
fn beyond(value: f32, start: f32, end: f32) -> f32 {
    let by = if value < start { value - start } else { (value - end).max(0.0) };
    (by * 0.25).clamp(-FASTEST, FASTEST)
}

/// Where a selection begins that a press on a cell or a name starts.
fn start_of(whole: Option<Whole>, at: Position) -> Position {
    match whole {
        None => at,
        Some(Whole::Rows) => Position::new(at.row, 0),
        Some(Whole::Columns) => Position::new(0, at.col),
        Some(Whole::All) => Position::new(0, 0),
    }
}

/// The selection and the cells that filling reaches: down or across, whichever is further.
pub fn fill_target(source: Range, at: Position) -> Range {
    let past = |at: i32, (first, last): (i32, i32)| if at > last { at - last } else { (at - first).min(0) };
    let down = past(at.row, source.lines(Axis::Row));
    let across = past(at.col, source.lines(Axis::Col));
    let (is_down, by) =
        if down.abs() as f32 * ROW >= (across.abs() * COLUMN) as f32 { (true, down) } else { (false, across) };
    match (is_down, by) {
        (_, 0) => source,
        (true, 1..) => Range { bottom: at.row, ..source },
        (true, _) => Range { top: at.row, ..source },
        (false, 1..) => Range { right: at.col, ..source },
        (false, _) => Range { left: at.col, ..source },
    }
}

impl Sheet {
    fn covers(&self, whole: Option<Whole>, at: Position) -> bool {
        let range = self.range();
        match whole {
            None => range.contains(at),
            Some(Whole::Rows) => self.selection.has_whole(Axis::Row) && (range.top..=range.bottom).contains(&at.row),
            Some(Whole::Columns) => self.selection.has_whole(Axis::Col) && (range.left..=range.right).contains(&at.col),
            Some(Whole::All) => self.selection.whole == Some(Whole::All),
        }
    }

    /// Selects what a menu was opened on, unless it is selected already.
    pub(crate) fn aim(&mut self, x: f32, y: f32) {
        let (whole, cell) = (whole_at(self, x, y), self.cell_at(x, y));
        if !self.covers(whole, cell) {
            self.mark(Selection { whole, ..Selection::at(start_of(whole, cell)) });
        }
    }

    /// A press on the cells or on their names.
    pub(crate) fn press_cells(&mut self, now: Moment) {
        let (whole, cell) = (whole_at(self, now.x, now.y), self.cell_at(now.x, now.y));
        if !now.touch && whole != Some(Whole::All) && self.points() {
            let anchor = self.entry.pointed.filter(|_| now.shift).map_or(cell, |last| last.target.anchor);
            let target = Selection { active: anchor, anchor, head: cell, whole };
            self.point(target);
            return self.hold(Task::Point(target), now);
        }
        self.finish();
        let first = start_of(whole, cell);
        let begun = Selection { whole, ..Selection::at(first) };
        let further = now.shift && whole == self.selection.whole;
        let selection = if further { Selection { head: cell, ..self.selection } } else { begun };
        if now.touch {
            return self.hold(Task::Touch { selection, from: self.port.x }, now);
        }
        self.hand = Some(Place::Cell);
        self.mark(selection);
        self.hold(Task::Select(selection), now);
    }

    /// A press on the small square at the corner of the selection.
    pub(crate) fn press_handle(&mut self, now: Moment) {
        self.hold(Task::Fill { flip: false }, now);
    }

    /// A press on the edge between the names of two columns.
    pub(crate) fn press_edge(&mut self, col: i32, now: Moment) {
        let (cols, before) = (self.alike(col), self.edges().width(col));
        self.hold(Task::Width { cols, before }, now);
    }

    fn hold(&mut self, task: Task, now: Moment) {
        self.pull = Pull { task, last: now, ..Pull::default() };
    }

    /// The pointer has moved, or with `again` is held outside while the grid scrolls on.
    pub(crate) fn pull(&mut self, now: Moment, again: bool) {
        self.pull.moving |= now.way.0.hypot(now.way.1) >= REACH;
        self.pull.last = now;
        if self.pull.moving && (again || !self.pull.scrolling) {
            self.look();
        }
    }

    /// Follows the pointer from cell to cell, and scrolls on while it is held outside.
    fn look(&mut self) {
        let now = self.pull.last;
        self.pull.scrolling = false;
        let whole = match &self.pull.task {
            Task::Nothing => return,
            Task::Touch { from, .. } => {
                let x = from - now.way.0;
                return self.scroll_to(x, self.port.y);
            }
            Task::Width { cols, before } => {
                let size = (before + now.way.0).round().clamp(NARROWEST as f32, WIDEST as f32) as i32;
                let mut widths = (*self.shape().widths).clone();
                widths.extend(cols.iter().map(|col| (*col, size)));
                return self.try_widths(Some(widths));
            }
            Task::Fill { .. } => None,
            Task::Select(selection) | Task::Point(selection) => selection.whole,
        };
        let head = self.head();
        let port = self.port;
        let start_x = head + if port.x > 0.0 { self.pinned_width() } else { 0.0 };
        let start_y = HEAD + if port.y > 0.0 { self.pinned_height() } else { 0.0 };
        let across = if whole == Some(Whole::Rows) { 0.0 } else { beyond(now.x, start_x, port.width) };
        let down = if whole == Some(Whole::Columns) { 0.0 } else { beyond(now.y, start_y, port.height) };
        if across != 0.0 || down != 0.0 {
            self.scroll_to(port.x + across, port.y + down);
        }
        let least = (if across != 0.0 { start_x } else { head }, if down != 0.0 { start_y } else { HEAD });
        let cell = self.cell_at(now.x.min(port.width - 1.0).max(least.0), now.y.min(port.height - 1.0).max(least.1));
        self.over(cell, now);
        self.pull.scrolling = (self.port.x, self.port.y) != (port.x, port.y);
    }

    fn over(&mut self, cell: Position, now: Moment) {
        match &mut self.pull.task {
            Task::Select(selection) => {
                let selection = Selection { head: cell, ..*selection };
                if self.selection.head != cell {
                    self.mark(selection);
                }
            }
            Task::Point(target) => {
                let target = Selection { head: cell, ..*target };
                if self.entry.pointed.is_none_or(|last| last.target.head != cell) {
                    self.point(target);
                }
            }
            Task::Fill { flip } => {
                *flip = now.main;
                self.filling = Some(fill_target(self.range(), cell));
            }
            Task::Nothing | Task::Touch { .. } | Task::Width { .. } => {}
        }
    }

    /// The pointer was let go, or with `kept` unset taken away, as by Escape.
    pub(crate) fn release(&mut self, kept: bool) {
        let Pull { task, moving, last, .. } = std::mem::take(&mut self.pull);
        let clicked = kept && !moving;
        match task {
            Task::Nothing | Task::Point(_) => {}
            Task::Select(selection) | Task::Touch { selection, .. } => {
                if !clicked {
                    return;
                }
                if last.touch {
                    self.mark(selection);
                } else if selection.whole.is_none() {
                    self.reveal(selection.head, None);
                }
                if last.clicks == 2 && selection.whole.is_none() && self.begin(None, false) {
                    self.hand = Some(Place::Cell);
                }
            }
            Task::Fill { flip } => {
                let target = self.filling.take();
                if let Some(target) = target.filter(|_| kept && moving) {
                    self.fill_to(target, if flip { Mode::Flip } else { Mode::Auto });
                } else if clicked && last.clicks == 2 {
                    self.fill_along();
                }
            }
            Task::Width { cols, before } => {
                if moving {
                    self.try_widths(None);
                }
                if kept && moving {
                    let size = (before + last.way.0).round().clamp(NARROWEST as f32, WIDEST as f32) as i32;
                    self.set_widths(&cols.iter().map(|col| (*col, size)).collect::<Vec<_>>());
                } else if clicked && last.clicks == 2 {
                    self.fit_columns(&cols);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filling_goes_the_way_that_is_pulled_further() {
        let source = Range { top: 2, left: 2, bottom: 3, right: 2 };
        assert_eq!(fill_target(source, Position::new(9, 3)), Range { bottom: 9, ..source });
        assert_eq!(fill_target(source, Position::new(1, 2)), Range { top: 1, ..source });
        assert_eq!(fill_target(source, Position::new(4, 6)), Range { right: 6, ..source });
        assert_eq!(fill_target(source, Position::new(3, 2)), source);
    }
}
