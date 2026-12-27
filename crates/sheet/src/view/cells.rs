//! The rows of the grid: their numbers, and what their cells show.

use std::ops::Range as Lines;

use huangnotes_base::Id;
use huangnotes_base::fonts::{NORMAL, T1, numeral};
use huangnotes_base::theme::Theme;
use rune::text::font_epoch;
use rune::tok::TextStyle;
use rune::{Align, Color, Cursor, El, el, memo, text};

use super::marks::Pane;
use super::{Scene, key};
use crate::address::{Axis, Position};
use crate::geometry::{HEAD, PAD, ROW};
use crate::line::{Drawn, Side, Tail};
use crate::measure::{style, width};
use crate::sheet::Sheet;

/// The lines right of and below a cell.
pub const LINES: [f32; 4] = [0.0, 1.0, 1.0, 0.0];
/// Bolder than the names around it, for whole rows and columns that are selected.
pub const WHOLE: f32 = 600.0;

/// Half way between two colours, by way of the hues between them.
fn between(a: Color, b: Color) -> Color {
    let [a, b] = [a, b].map(|color| {
        let [l, x, y, _] = color.to_oklab();
        (l, x.hypot(y), y.atan2(x))
    });
    let turn = std::f32::consts::TAU;
    let hue = a.2 + ((b.2 - a.2 + 1.5 * turn) % turn - 0.5 * turn) / 2.0;
    let (light, chroma) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    Color::from_oklab([light, chroma * hue.cos(), chroma * hue.sin(), 1.0])
}

/// The name of a row or column in its box: by itself, beside selected cells, or for a line
/// that is selected as a whole.
pub fn name(t: &Theme, words: String, is_chosen: bool, is_whole: bool, width: f32) -> El {
    let (ground, ink, weight) = match (is_chosen, is_whole) {
        (_, true) => (t.tint, t.accent, WHOLE),
        (true, _) => (t.well, t.ink, NORMAL),
        _ => (t.panel, t.ink_3, NORMAL),
    };
    let font = TextStyle { line_height: ROW - 1.0, ..numeral(T1, weight) };
    let words = text(words).font(font).color(ink).align(Align::Center).absolute(0.0, 0.0).w(width - 1.0);
    el().size(width, ROW).fill(ground).border_sides(LINES, t.line).cursor(Cursor::Default).child(words)
}

/// The number of a row, which stands for all its cells.
pub fn number(s: &Scene, row: i32) -> El {
    let range = s.sheet.range();
    let is_chosen = (range.top..=range.bottom).contains(&row);
    let is_whole = is_chosen && s.sheet.selection.has_whole(Axis::Row);
    name(s.t, (row + 1).to_string(), is_chosen, is_whole, s.sheet.head())
        .key(format!("number-{}", row + 1))
        .role("rowheader")
        .row_index(row as usize + 1)
        .absolute(0.0, HEAD + row as f32 * ROW)
}

/// The name of the cells of a row in one of the panes.
fn strip(id: Id<Sheet>, pane: Pane, row: i32) -> String {
    key(id, &format!("{pane:?}-{}", row + 1))
}

/// Where a cell is found among the elements of the window.
pub fn path_of(id: Id<Sheet>, sheet: &Sheet, at: Position) -> String {
    format!("{}/{}", strip(id, Pane::of(sheet, at), at.row), at.name())
}

/// The part of a row that lies in one of the panes, which begin at the left edge of the
/// grid. Its cells are only built again when something about them has changed.
pub fn row(s: &Scene, pane: Pane, row: i32, cols: Lines<i32>, width: f32) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let (range, active) = (sheet.range(), sheet.selection.active);
    let chosen = (range.top..=range.bottom).contains(&row).then_some((range.left, range.right));
    let active = (active.row == row).then_some(active.col);
    let places = (cols.start, cols.end, sheet.pinned_columns(), sheet.head().to_bits(), width.to_bits());
    let version = (sheet.revision(), places, chosen, active, t.dark, t.accent_name, font_epoch());
    let cells = memo(strip(id, pane, row), version, || {
        let line = sheet.line(row, cols);
        let cells = line.cells.iter().map(|drawn| cell(s, row, drawn));
        let base = el().absolute(0.0, 0.0).size(width, ROW).children(cells);
        base.children(line.tail.as_ref().map(|tail| tail_of(s, tail)))
    });
    el().key(format!("row-{}", row + 1)).absolute(0.0, HEAD + row as f32 * ROW).size(width, ROW).child(cells)
}

fn words(t: &Theme, content: &str, is_bold: bool) -> El {
    text(content.to_owned()).font(style(is_bold)).color(t.ink)
}

fn cell(s: &Scene, row: i32, drawn: &Drawn) -> El {
    let Scene { sheet, t, .. } = *s;
    let (at, look) = (Position::new(row, drawn.col), drawn.look);
    let edges = sheet.edges();
    let size = edges.width(drawn.col);
    let is_chosen = sheet.range().contains(at);
    let own = look.fill.and_then(|fill| t.marks.get(usize::from(fill).checked_sub(1)?).copied());
    let ground = match own {
        // The cell that typing goes to keeps its own colour.
        own if is_chosen && sheet.selection.active != at => own.map_or(t.tint, |own| between(own, t.tint)),
        own => own.unwrap_or(t.page),
    };
    let base = el()
        .key(at.name())
        .role("gridcell")
        .column_index(drawn.col as usize + 1)
        .row_index(row as usize + 1)
        .a11y_selected(is_chosen)
        .absolute(sheet.head() + edges.left(drawn.col), 0.0)
        .size(size, ROW)
        .fill(ground)
        .border_sides(if look.open { [0.0, 0.0, 1.0, 0.0] } else { LINES }, t.line);
    if drawn.text.is_empty() {
        return base;
    }
    let words = words(t, &drawn.text, look.bold);
    let words = if look.is_error { words.color(t.bad) } else { words };
    let room = size - 1.0 - 2.0 * PAD;
    if look.runs {
        // The text goes over the cells that follow.
        let shown = el().absolute(PAD, 0.0).size(room + drawn.over, ROW).clip_x().child(words);
        return base.child(shown).paint_order(1);
    }
    let fits = width(&drawn.text, look.bold) <= room + 1.0;
    let side = match look.side {
        // What doesn't fit is cut off at its end.
        Side::Right if fits => Align::End,
        Side::Center if fits => Align::Center,
        _ => Align::Start,
    };
    let words = words.align(side).absolute(PAD, 0.0);
    if fits { base.child(words.w(room.max(1.0))) } else { base.child(el().size(size - 1.0, ROW).clip_x().child(words)) }
}

/// The end of a text that begins in a column out of view.
fn tail_of(s: &Scene, tail: &Tail) -> El {
    let left = s.sheet.head() + s.sheet.edges().left(tail.col);
    let words = words(s.t, &tail.text, tail.bold).absolute(PAD, 0.0);
    let shown = el().key("tail").absolute(left, 0.0).size(tail.width, ROW).clip_x().a11y_hidden();
    shown.child(words).paint_order(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::oklch;

    #[test]
    fn colours_meet_half_way_around_the_wheel() {
        let near = |a: Color, b: Color| {
            let (a, b) = (a.to_oklab(), b.to_oklab());
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
        };
        assert!(near(between(oklch(0.8, 0.04, 160.0), oklch(0.9, 0.02, 200.0)), oklch(0.85, 0.03, 180.0)));
        assert!(near(between(oklch(0.8, 0.04, 350.0), oklch(0.8, 0.04, 30.0)), oklch(0.8, 0.04, 10.0)));
        assert!(near(between(oklch(0.8, 0.04, 30.0), oklch(0.8, 0.04, 350.0)), oklch(0.8, 0.04, 10.0)));
    }
}
