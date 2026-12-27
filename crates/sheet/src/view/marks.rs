//! Outlines around the selected cells, those that were cut, and those a formula mentions.

use rune::{Color, El, Shape, el};

use super::Scene;
use crate::address::{Position, Range};
use crate::geometry::{Open, Outline, outline};
use crate::selection::Ground;
use crate::sheet::Sheet;

/// How wide an outline is.
const EDGE: f32 = 2.0;
/// Of a dashed one, as long as browsers make them at this width.
const DASH: f32 = 6.0;
const GAP: f32 = 4.0;
/// The small square that fills other cells, and how far around it still counts.
const HANDLE: f32 = 9.0;
const AROUND: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Chosen,
    Cut,
    Filling,
    Mentioned,
}

pub struct Mark {
    range: Range,
    look: Look,
}

pub fn all(sheet: &Sheet) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut add = |range, look| out.push(Mark { range, look });
    if !sheet.entry.is_open() || !sheet.range().is_cell() {
        add(sheet.range(), Look::Chosen);
    }
    if let Some(cut) = &sheet.cut {
        add(cut.range, Look::Cut);
    }
    if let Some(range) = sheet.filling {
        add(range, Look::Filling);
    }
    sheet.entry.mentioned().into_iter().for_each(|range| add(range, Look::Mentioned));
    out
}

/// The parts of the grid, which each show outlines of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Body,
    /// Frozen columns.
    Side,
    /// Frozen rows.
    Top,
    Corner,
}

impl Pane {
    pub fn cells(self, sheet: &Sheet) -> Range {
        let ((rows, columns), top, left) = (sheet.size(), sheet.pinned_rows(), sheet.pinned_columns());
        let is_top = matches!(self, Self::Top | Self::Corner);
        let is_side = matches!(self, Self::Side | Self::Corner);
        let (from, to) = if is_top { (0, top - 1) } else { (top, rows - 1) };
        let (start, end) = if is_side { (0, left - 1) } else { (left, columns - 1) };
        Range { top: from, left: start, bottom: to, right: end }
    }

    /// The one in which a cell lies.
    pub fn of(sheet: &Sheet, at: Position) -> Self {
        match (at.row < sheet.pinned_rows(), at.col < sheet.pinned_columns()) {
            (false, false) => Self::Body,
            (false, true) => Self::Side,
            (true, false) => Self::Top,
            (true, true) => Self::Corner,
        }
    }
}

/// Where the handle is seen in a pane, unless the selection ends in another one. At the
/// end of the sheet nothing may stick out, or the grid would scroll further.
fn handle_in(sheet: &Sheet, pane: Pane) -> Option<[f32; 2]> {
    if sheet.is_readonly() || sheet.entry.is_open() {
        return None;
    }
    let range = sheet.range();
    let Outline { left, top, width, height, open } = outline(range, pane.cells(sheet), sheet.edges(), sheet.head())?;
    let (rows, columns) = sheet.size();
    let is_last = range.bottom == rows - 1 || range.right == columns - 1;
    let out = if is_last { HANDLE } else { HANDLE - 3.0 };
    (!open.bottom && !open.right).then_some([left + width - out, top + height - out])
}

/// Where the handle lies in the window onto the grid, with the edge around it.
pub fn handle_place(sheet: &Sheet) -> Option<[f32; 2]> {
    let pane = Pane::of(sheet, sheet.range().end());
    let [x, y] = handle_in(sheet, pane)?;
    let across = if matches!(pane, Pane::Side | Pane::Corner) { 0.0 } else { sheet.port.x };
    let down = if matches!(pane, Pane::Top | Pane::Corner) { 0.0 } else { sheet.port.y };
    Some([x - AROUND - across, y - AROUND - down])
}

pub fn outlines(s: &Scene, marks: &[Mark], pane: Pane, on_handle: impl Fn(El) -> El) -> Vec<El> {
    let Scene { sheet, t, .. } = *s;
    let ink = if sheet.focused { t.accent } else { t.line_strong };
    let cells = pane.cells(sheet);
    let one = |(i, mark): (usize, &Mark)| {
        let at = outline(mark.range, cells, sheet.edges(), sheet.head())?;
        let base = el().key(format!("mark-{i}")).absolute(at.left, at.top).size(at.width, at.height);
        Some(if mark.look == Look::Chosen {
            let Open { top, left, bottom, right } = at.open;
            base.border_sides([top, right, bottom, left].map(|open| if open { 0.0 } else { EDGE }), ink)
        } else {
            base.shape(dashes(at, seen(sheet, pane), ink))
        })
    };
    let mut out: Vec<El> = marks.iter().enumerate().filter_map(one).collect();
    if let Some([x, y]) = handle_in(sheet, pane).filter(|_| marks.iter().any(|mark| mark.look == Look::Chosen)) {
        let square = el().absolute(AROUND, AROUND).size(HANDLE, HANDLE).fill(ink).border(1.0, t.page);
        let (width, height) = sheet.full_size();
        let size = |at: f32, end: f32| (HANDLE + 2.0 * AROUND).min(end - at + AROUND);
        let around = el().key("handle").absolute(x - AROUND, y - AROUND).size(size(x, width), size(y, height));
        out.push(on_handle(around).child(square));
    }
    out
}

/// The part of the grid that is drawn, from left to right and from top to bottom.
fn seen(sheet: &Sheet, pane: Pane) -> [f32; 4] {
    let (width, height) = sheet.full_size();
    let ends = |from: f32, size: f32, most: f32| [(from - size).max(0.0), (from + 2.0 * size).min(most)];
    let [left, right] = ends(sheet.port.x, sheet.port.width, width);
    let [top, bottom] = ends(sheet.port.y, sheet.port.height, height);
    let (left, right) = if matches!(pane, Pane::Side | Pane::Corner) { (0.0, width) } else { (left, right) };
    let (top, bottom) = if matches!(pane, Pane::Top | Pane::Corner) { (0.0, height) } else { (top, bottom) };
    [left, right, top, bottom]
}

/// Where dashes begin on a line that starts and ends with one.
fn beats(long: f32) -> (f32, usize) {
    let fewest = ((long + GAP) / (DASH + GAP)).floor().max(1.0);
    let gap = |count: f32| (long - count * DASH) / (count - 1.0).max(1.0);
    let count = if gap(fewest + 1.0) <= 0.0 || (gap(fewest) - GAP).abs() < (gap(fewest + 1.0) - GAP).abs() {
        fewest
    } else {
        fewest + 1.0
    };
    (DASH + gap(count), count as usize)
}

/// A dashed outline, as far as it can be seen. A long one would have thousands of dashes.
fn dashes(at: Outline, [left, right, top, bottom]: [f32; 4], ink: Color) -> Shape {
    let mut shape = Shape::new();
    let mut side = |long: f32, from: f32, to: f32, rect: &dyn Fn(f32, f32) -> [f32; 4]| {
        let (beat, count) = beats(long);
        let first = (from / beat).floor().max(0.0) as usize;
        for i in (first..count).take_while(|i| *i as f32 * beat < to) {
            let start = i as f32 * beat;
            shape = std::mem::take(&mut shape).rect(rect(start, DASH.min(long - start)), ink);
        }
    };
    let Outline { width, height, open, .. } = at;
    let (across, down) = ((left - at.left, right - at.left), (top - at.top, bottom - at.top));
    if !open.top {
        side(width, across.0, across.1, &|start, long| [start, 0.0, long, EDGE]);
    }
    if !open.bottom {
        side(width, across.0, across.1, &|start, long| [start, height - EDGE, long, EDGE]);
    }
    if !open.left {
        side(height, down.0, down.1, &|start, long| [0.0, start, EDGE, long]);
    }
    if !open.right {
        side(height, down.0, down.1, &|start, long| [width - EDGE, start, EDGE, long]);
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dashed_line_starts_and_ends_with_a_dash() {
        for long in [6.0f32, 24.0, 104.0, 105.0, 313.0] {
            let (beat, count) = beats(long);
            assert!(((count - 1) as f32 * beat + DASH - long).abs() < 0.01, "{long}: {count} times {beat}");
            assert!(count == 1 || (6.0..=16.0).contains(&beat), "{long}: {beat}");
        }
    }
}
