//! What the cells of a row look like: their text, and how far it reaches over empty neighbours.

use std::borrow::Cow;
use std::rc::Rc;

use crate::address::{MAX_ROWS, Position, Range};
use crate::content::{Align, Cell};
use crate::format::{Kind, Shown, decimals_of};
use crate::geometry::{COLUMN, Edges, PAD};
use crate::lexer::is_formula;
use crate::numbers::{fixed, head, is_space, units};
use crate::table::Table;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub side: Side,
    pub bold: bool,
    pub fill: Option<u8>,
    pub is_error: bool,
    /// Its text runs on over empty neighbours.
    pub runs: bool,
    /// The line to the right of it gives way to such a text.
    pub open: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub col: i32,
    pub text: Rc<str>,
    pub look: Look,
    /// How far the text runs on over the cells to the right.
    pub over: f32,
}

/// Text that begins in a column that isn't drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Tail {
    pub col: i32,
    pub text: Rc<str>,
    pub bold: bool,
    pub width: f32,
}

/// The width of a text, bold or not.
pub type Measure<'a> = &'a dyn Fn(&str, bool) -> f32;

pub struct Tracks<'a> {
    pub edges: &'a Edges,
    pub measure: Measure<'a>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub cells: Vec<Drawn>,
    pub tail: Option<Tail>,
}

/// Hardly a character is wider at this size, emoji included. Shorter texts needn't be measured.
const WIDEST: f32 = 18.0;
/// Nothing wider than this fits on a screen.
const LONGEST: usize = 600;

/// Line breaks become spaces.
fn one_line(text: &Rc<str>) -> Rc<str> {
    let mut rest = head(text, LONGEST);
    if rest.len() == text.len() && !rest.contains('\n') {
        return text.clone();
    }
    let mut out = String::new();
    while let Some(end) = rest.find('\n') {
        out.push_str(rest[..end].trim_end_matches(is_space));
        out.push(' ');
        rest = rest[end..].trim_start_matches(is_space);
    }
    out.push_str(rest);
    out.into()
}

fn look_of(cell: &Cell, kind: Kind) -> Look {
    let side = match (cell.align, kind) {
        (Some(Align::Left), _) => Side::Left,
        (Some(Align::Center), _) => Side::Center,
        (Some(Align::Right), _) => Side::Right,
        // Another version may know more ways than this one.
        _ if cell.other("align").is_some() => Side::Left,
        (None, Kind::Number | Kind::Date) => Side::Right,
        (None, Kind::Truth | Kind::Error) => Side::Center,
        (None, Kind::Empty | Kind::Text) => Side::Left,
    };
    Look { side, bold: cell.bold, fill: cell.fill, is_error: kind == Kind::Error, ..Look::default() }
}

/// Whether text from the left may cover a cell.
fn is_free(table: &Table, row: i32, col: i32) -> bool {
    table.cell(Position::new(row, col)).is_none_or(|cell| cell.text().is_empty() && cell.fill.is_none())
}

fn fits_surely(text: &str, width: f32) -> bool {
    units(text) as f32 * WIDEST + 2.0 * PAD <= width
}

/// How far the text of a cell runs over the empty cells up to column `last`.
fn reach(table: &Table, at: Position, last: i32, text: &str, tracks: &Tracks) -> f32 {
    let Tracks { edges, measure } = tracks;
    let cell = table.cell(at);
    if cell.is_some_and(|cell| look_of(cell, Kind::Text).side != Side::Left) || fits_surely(text, edges.width(at.col)) {
        return 0.0;
    }
    let missing = measure(text, cell.is_some_and(|cell| cell.bold)) + 2.0 * PAD - edges.width(at.col);
    if missing <= 0.0 {
        return 0.0;
    }
    let start = edges.right(at.col);
    let mut end = at.col;
    while end < last && edges.right(end) - start < missing && is_free(table, at.row, end + 1) {
        end += 1;
    }
    missing.min(edges.right(end) - start)
}

/// All figures are as wide as a 0.
fn figures(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|b| matches!(b, b'1'..=b'9')) {
        text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect()
    } else {
        text.into()
    }
}

/// A number that is cut off would read as another one. A plain result gives up decimals first.
fn fitted(text: &Rc<str>, width: f32, cell: &Cell, measure: Measure) -> Rc<str> {
    if fits_surely(text, width) {
        return text.clone();
    }
    let room = width - 2.0 * PAD;
    let fits = |text: &str| measure(&figures(text), cell.bold) <= room + 1.0;
    if fits(text) {
        return text.clone();
    }
    let is_plain = cell.format.is_none()
        && cell.shown_decimals().is_none()
        && cell.other("format").is_none()
        && is_formula(cell.text());
    if is_plain
        && let Ok(n) = text.parse::<f64>()
        && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'-' | b'.'))
        && let Some(shorter) = (0..decimals_of(text)).rev().map(|places| fixed(n, places)).find(|text| fits(text))
    {
        return shorter.into();
    }
    let signs = (room / measure("#", cell.bold)).floor().clamp(1.0, 200.0);
    "#".repeat(signs as usize).into()
}

/// The cells of `cols`, which stand next to each other. Text may run into them from the
/// columns before, back to column `start`.
pub fn draw_line(table: &Table, row: i32, cols: std::ops::Range<i32>, start: i32, tracks: &Tracks) -> Line {
    let edges = tracks.edges;
    let last = cols.end - 1;
    let tail = tail_of(table, row, cols.start, last, start, tracks);
    let mut covered = tail.as_ref().map_or(0.0, |tail| edges.left(tail.col) + tail.width);
    let cells = cols.map(|col| {
        let at = Position::new(row, col);
        let end = edges.right(col);
        let Some(cell) = table.cell(at) else {
            let look = Look { open: covered > end, ..Look::default() };
            return Drawn { col, look, ..Drawn::default() };
        };
        let shown = table.shown(at);
        let mut look = look_of(cell, shown.kind);
        let mut over = 0.0;
        let text = match shown.kind {
            Kind::Number | Kind::Date => fitted(&shown.text, edges.width(col), cell, tracks.measure),
            Kind::Text => {
                let text = one_line(&shown.text);
                over = reach(table, at, last, &text, tracks);
                if over > 0.0 {
                    covered = end + over;
                }
                text
            }
            _ => shown.text,
        };
        look.runs = over > 0.0;
        look.open = covered > end;
        Drawn { col, text, look, over }
    });
    Line { cells: cells.collect(), tail }
}

fn tail_of(table: &Table, row: i32, first: i32, last: i32, start: i32, tracks: &Tracks) -> Option<Tail> {
    let col = (start..first).rev().find(|col| !is_free(table, row, *col))?;
    let at = Position::new(row, col);
    let cell = table.cell(at).filter(|cell| !cell.text().is_empty())?;
    let Shown { text, kind: Kind::Text } = table.shown(at) else { return None };
    let text = one_line(&text);
    let edges = tracks.edges;
    let width = edges.width(col) + reach(table, at, last, &text, tracks);
    (edges.left(col) + width > edges.left(first)).then_some(Tail { col, text, bold: cell.bold, width })
}

/// The width that shows everything in a column, or the usual one if it is empty.
pub fn fit_width(table: &Table, col: i32, measure: Measure, most: i32) -> i32 {
    let cells = table.filled(Range { top: 0, left: col, bottom: MAX_ROWS - 1, right: col });
    let widest = cells
        .map(|(at, cell)| {
            let shown = table.shown(at);
            let text = if shown.is_numeric() { figures(&shown.text).into() } else { one_line(&shown.text) };
            measure(&text, cell.bold)
        })
        .fold(0.0, f32::max);
    if widest > 0.0 { ((widest.ceil() + 2.0 * PAD) as i32 + 2).min(most) } else { COLUMN }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    /// Every character is 10 wide.
    fn measure(text: &str, _: bool) -> f32 {
        text.chars().count() as f32 * 10.0
    }

    fn line(cells: Value, from: i32) -> Line {
        let edges = Edges::new(26, &BTreeMap::from([(1, 60)]));
        let table = Table::new(&json!({ "cells": cells }), 0);
        draw_line(&table, 0, from..6, 0, &Tracks { edges: &edges, measure: &measure })
    }

    /// The names that the styles of the older version have.
    fn looks(line: &Line) -> Vec<String> {
        let names = |look: &Look| {
            let side = match look.side {
                Side::Left => "",
                Side::Center => "center",
                Side::Right => "right",
            };
            let fill = look.fill.map(|fill| format!("fill-{fill}")).unwrap_or_default();
            let flag = |on, name: &'static str| if on { name } else { "" };
            let all = [
                side,
                flag(look.bold, "bold"),
                &fill,
                flag(look.is_error, "error"),
                flag(look.runs, "runs"),
                flag(look.open, "open"),
            ];
            all.into_iter().filter(|name| !name.is_empty()).collect::<Vec<_>>().join(" ")
        };
        line.cells.iter().map(|cell| names(&cell.look)).collect()
    }

    #[test]
    fn cells_are_aligned_by_value_and_show_the_chosen_look() {
        let cells = json!({ "A1": { "v": "5" }, "B1": { "v": "x" }, "C1": { "v": "=1/0" },
            "D1": { "v": "5", "align": "left", "bold": true, "fill": 3 }, "E1": { "v": "true" } });
        assert_eq!(looks(&line(cells, 0)), ["right", "", "center error", "bold fill-3", "center", ""]);
    }

    #[test]
    fn long_text_runs_over_empty_cells_and_hides_the_lines_between() {
        // 20 characters need 214 pixels: 104 in A, 60 in B and 50 in C.
        let line = line(json!({ "A1": { "v": "x".repeat(20) } }), 0);
        assert_eq!(line.cells[0].over, 200.0 + 2.0 * PAD - COLUMN as f32);
        assert_eq!(looks(&line), ["runs open", "open", "", "", "", ""]);
    }

    #[test]
    fn it_stops_at_a_cell_that_holds_something_or_has_a_colour() {
        let long = "x".repeat(40);
        let stopped = line(json!({ "A1": { "v": long }, "C1": { "v": "y" } }), 0);
        assert_eq!((stopped.cells[0].over, &looks(&stopped)[0][..]), (60.0, "runs open"));
        assert_eq!(line(json!({ "A1": { "v": long }, "B1": { "fill": 1 } }), 0).cells[0].over, 0.0);
        assert_eq!(line(json!({ "A1": { "v": long, "align": "right" } }), 0).cells[0].over, 0.0);
    }

    #[test]
    fn text_that_begins_before_the_first_column_in_view_is_drawn() {
        let long = "x".repeat(40);
        let from_before = line(json!({ "A1": { "v": long, "bold": true } }), 2);
        let tail = Tail { col: 0, text: long.as_str().into(), bold: true, width: 400.0 + 2.0 * PAD };
        assert_eq!(from_before.tail, Some(tail));
        assert_eq!(looks(&from_before), ["open", "open", "", ""]);
        assert_eq!(line(json!({ "A1": { "v": "short" } }), 2).tail, None);
        assert_eq!(line(json!({ "A1": { "v": long }, "B1": { "v": "1" } }), 2).tail, None);
    }

    #[test]
    fn signs_stand_for_a_number_that_does_not_fit() {
        let shown = |cell: Value| line(json!({ "B1": cell }), 0).cells[1].text.to_string();
        assert_eq!(shown(json!({ "v": "1234567" })), "####");
        assert_eq!(shown(json!({ "v": "1234" })), "1234");
        assert_eq!(shown(json!({ "v": "=2/3" })), "0.67");
        assert_eq!(shown(json!({ "v": "=2/3", "decimals": 5 })), "####");
    }

    #[test]
    fn a_column_fits_its_text() {
        let content =
            json!({ "cells": { "A1": { "v": "abc" }, "A9": { "v": "abcdef" }, "B1": { "v": "x".repeat(100) } } });
        let table = Table::new(&content, 0);
        assert_eq!(fit_width(&table, 0, &measure, 480), 60 + 14 + 2);
        assert_eq!(fit_width(&table, 1, &measure, 480), 480);
        assert_eq!(fit_width(&table, 2, &measure, 480), COLUMN);
    }

    #[test]
    fn line_breaks_become_spaces() {
        let one = |text: &str| one_line(&text.into()).to_string();
        let texts = [one("a \n\n b\nc"), one(" a\n"), one("\n\na"), one("plain ")];
        assert_eq!(texts, ["a b c", " a ", " a", "plain "]);
    }
}
