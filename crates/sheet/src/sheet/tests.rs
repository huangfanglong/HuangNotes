//! Keys and commands on a sheet without a window. `tests/` uses one on screen.

use rune::{Key, KeyEvent, Mods};
use serde_json::{Value, json};

use super::*;
use crate::content::Format;
use crate::fill::Mode;
use crate::geometry::COLUMN;
use crate::keys::press;

struct Opened(Sheet);

fn with(cells: Value, more: Value, readonly: bool) -> Opened {
    let mut content = more;
    let named = cells.as_object().unwrap().iter().map(|(name, cell)| {
        let cell = if cell.is_string() { json!({ "v": cell }) } else { cell.clone() };
        (name.clone(), cell)
    });
    content["cells"] = Value::Object(named.collect());
    Opened(Sheet::new(&content, readonly))
}

fn open(cells: Value) -> Opened {
    with(cells, json!({}), false)
}

impl Opened {
    /// Presses keys such as `Ctrl+Shift+ArrowDown` and says which of them were taken.
    fn keys(&mut self, names: &[&str]) -> Vec<bool> {
        let one = |name: &&str| {
            let mut held: Vec<&str> = name.split('+').collect();
            let name = held.pop().unwrap();
            let main = held.contains(&"Ctrl");
            let mods = Mods {
                cmd: main,
                ctrl: main,
                shift: held.contains(&"Shift"),
                alt: held.contains(&"Alt"),
                ..Mods::NONE
            };
            let key = match name {
                "ArrowUp" => Key::Up,
                "ArrowDown" => Key::Down,
                "ArrowLeft" => Key::Left,
                "ArrowRight" => Key::Right,
                "Enter" => Key::Enter,
                "Tab" => Key::Tab,
                "Escape" => Key::Escape,
                "Delete" => Key::Delete,
                "Home" => Key::Home,
                "End" => Key::End,
                "PageDown" => Key::PageDown,
                "PageUp" => Key::PageUp,
                "F2" => Key::Function(2),
                "F4" => Key::Function(4),
                _ if main => Key::Command(name.chars().next().unwrap()),
                _ => Key::Text(name.into()),
            };
            let taken = press(&mut self.0, &KeyEvent { key, mods });
            self.0.sync();
            taken
        };
        names.iter().map(one).collect()
    }

    fn write(&mut self, text: &str) {
        if self.0.is_readonly() {
            return;
        }
        self.0.entry.field_mut().insert(text);
        self.0.typed(Place::Cell);
        self.0.sync();
    }

    fn go(&mut self, name: &str) {
        assert!(self.0.go_to_name(crate::typing::read_name(name)), "{name}");
        self.0.sync();
    }

    fn at(&self) -> String {
        self.0.selection.active.name()
    }

    fn range(&self) -> String {
        self.0.range().name()
    }

    fn text(&self, name: &str) -> &str {
        self.0.table.text(Position::read(name).unwrap())
    }

    fn column(&self, col: i32, rows: i32) -> Vec<String> {
        (0..rows).map(|row| self.0.table.shown(Position::new(row, col)).text.to_string()).collect()
    }

    fn cells(&self) -> Value {
        self.0.read()["cells"].clone()
    }

    fn point(&mut self, from: &str, to: &str, whole: Option<Whole>) {
        let [anchor, head] = [from, to].map(|name| Position::read(name).unwrap());
        self.0.point(Selection { active: anchor, anchor, head, whole });
        self.0.sync();
    }
}

fn data() -> Opened {
    open(json!({ "A1": "a", "B1": "b", "A2": "c", "A3": "d", "A6": "e", "C6": "f" }))
}

#[test]
fn arrows_go_to_edges_and_ends() {
    let mut on = data();
    let steps: [(&[&str], &str); 8] = [
        (&["ArrowDown", "ArrowRight"], "B2"),
        (&["Ctrl+Home"], "A1"),
        (&["ArrowUp", "ArrowLeft"], "A1"),
        (&["Ctrl+ArrowDown"], "A3"),
        (&["Ctrl+ArrowDown"], "A6"),
        (&["End"], "C6"),
        (&["Home"], "A6"),
        (&["Ctrl+End"], "C6"),
    ];
    for (keys, at) in steps {
        on.keys(keys);
        assert_eq!(on.at(), at, "after {keys:?}");
    }
    on.keys(&["Ctrl+Home", "Ctrl+ArrowRight", "Ctrl+ArrowRight"]);
    assert_eq!(on.at(), "Z1");
    on.keys(&["Ctrl+Home", "Ctrl+Shift+ArrowDown", "Shift+ArrowRight"]);
    assert_eq!((on.at(), on.range()), ("A1".into(), "A1:B3".into()));
    on.keys(&["Shift+ArrowUp"; 3]);
    assert_eq!(on.range(), "A1:B1");
}

#[test]
fn pages_are_as_long_as_what_is_in_view_and_the_sheet_grows_at_its_end() {
    let mut on = with(json!({}), json!({ "rows": 60 }), false);
    on.0.port.height = HEAD + 20.0 * ROW;
    on.keys(&["PageDown", "PageDown"]);
    assert_eq!(on.at(), "A39");
    on.keys(&["PageDown"]);
    assert_eq!(on.at(), "A58");
    assert!(on.0.size().0 > 100);
    // Looking around isn't an edit.
    assert_eq!((on.0.shape().rows, on.0.edits()), (60, 0));
}

#[test]
fn the_block_of_data_is_selected_first_and_then_everything() {
    let mut on = data();
    on.keys(&["Ctrl+a"]);
    assert_eq!(on.range(), "A1:B3");
    on.keys(&["Ctrl+a"]);
    assert_eq!(on.0.selection.whole, Some(Whole::All));
    on.keys(&["ArrowDown", "Shift+ "]);
    assert_eq!((on.range(), on.0.selection.whole), ("A2:Z2".into(), Some(Whole::Rows)));
    on.keys(&["Ctrl+ "]);
    assert_eq!(on.0.selection.whole, Some(Whole::All));
    on.keys(&["ArrowDown", "Ctrl+ "]);
    assert_eq!(on.0.selection.whole, Some(Whole::Columns));
}

#[test]
fn enter_returns_to_the_column_where_tab_began() {
    let mut on = open(json!({}));
    on.keys(&["ArrowRight"]);
    for (text, key) in [("1", "Tab"), ("2", "Tab"), ("3", "Enter")] {
        on.write(text);
        on.keys(&[key]);
    }
    assert_eq!(on.at(), "B2");
    on.keys(&["Tab", "ArrowDown", "Enter"]);
    assert_eq!(on.at(), "C4");
}

#[test]
fn enter_and_tab_walk_around_inside_a_selection() {
    let mut on = open(json!({}));
    on.go("A1:B2");
    let keys = ["Tab", "Tab", "Tab", "Tab", "Enter", "Enter", "Shift+Enter", "Shift+Tab"];
    let seen = keys.map(|key| {
        on.keys(&[key]);
        on.at()
    });
    assert_eq!(seen, ["B1", "A2", "B2", "A1", "A2", "B1", "A2", "B1"]);
    assert_eq!(on.range(), "A1:B2");
}

#[test]
fn it_scrolls_just_far_enough_past_what_is_frozen() {
    let mut on = with(json!({}), json!({ "frozenRows": 2, "frozenColumns": 1 }), false);
    let column = COLUMN as f32;
    on.0.port.height = HEAD + 10.0 * ROW;
    on.0.port.width = on.0.head() + 5.0 * column;
    on.keys(&["ArrowDown"; 12]);
    assert_eq!(on.0.port.y, 3.0 * ROW);
    on.keys(&["ArrowUp"; 8]);
    assert_eq!(on.0.port.y, 2.0 * ROW);
    on.keys(&["ArrowUp"; 3]);
    assert_eq!(on.0.port.y, 0.0);
    on.keys(&["ArrowRight"; 6]);
    assert_eq!(on.0.port.x, 2.0 * column);
    let head = on.0.head();
    assert_eq!(on.0.cell_at(head + 10.0, HEAD + 10.0), Position::new(0, 0));
    assert_eq!(on.0.cell_at(head + column + 10.0, HEAD + 2.0 * ROW + 1.0), Position::new(2, 3));
}

#[test]
fn only_what_is_in_view_is_drawn() {
    let mut on = with(json!({}), json!({ "rows": 10_000, "columns": 100 }), false);
    on.0.scrolled(Port { x: (20 * COLUMN) as f32, y: 5000.0 * ROW, ..on.0.port });
    let (rows, columns) = (on.0.drawn_rows(), on.0.drawn_columns());
    assert!(rows.len() < 60 && rows.contains(&5000), "{rows:?}");
    assert!(columns.len() < 20 && columns.contains(&20), "{columns:?}");
}

#[test]
fn tab_can_leave_after_escape() {
    let mut on = open(json!({}));
    assert_eq!(on.keys(&["Escape", "Tab"]), [false, false]);
    assert_eq!(on.keys(&["ArrowDown", "Tab"]), [true, true]);
}

#[test]
fn typing_replaces_and_escape_gives_up() {
    let mut on = open(json!({ "A1": "old" }));
    on.write("n");
    on.write("ew");
    on.keys(&["Enter"]);
    assert_eq!((on.text("A1"), on.at()), ("new", "A2".into()));
    on.keys(&["ArrowUp"]);
    on.write("x");
    on.keys(&["Escape"]);
    assert_eq!((on.text("A1"), on.0.entry.is_open()), ("new", false));
    assert!(on.0.edits() > 0);
}

#[test]
fn f2_changes_a_text_in_place_where_arrows_move_the_caret() {
    let mut on = open(json!({ "A1": "cat" }));
    on.keys(&["F2"]);
    assert_eq!((&on.0.entry.text[..], on.0.entry.field().range()), ("cat", (3, 3)));
    assert_eq!(on.keys(&["ArrowLeft"]), [false]);
    on.write("s");
    on.keys(&["Enter"]);
    assert_eq!((on.text("A1"), on.at()), ("cats", "A2".into()));
    on.write("dog");
    assert_eq!(on.keys(&["ArrowRight"]), [true]);
    assert_eq!((on.text("A2"), on.at()), ("dog", "B2".into()));
}

#[test]
fn half_written_text_is_saved_but_half_a_formula_is_not() {
    let mut on = open(json!({ "A1": "old" }));
    on.write("A long");
    assert_eq!(on.cells(), json!({ "A1": { "v": "A long" } }));
    on.keys(&["Escape"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "old" } }));
    let before = on.0.edits();
    on.write("=SUM(");
    assert_eq!((on.0.edits(), on.cells()), (before, json!({ "A1": { "v": "old" } })));
}

#[test]
fn alt_enter_breaks_lines_and_ctrl_enter_fills_a_selection() {
    let mut on = open(json!({}));
    on.write("one");
    on.keys(&["Alt+Enter"]);
    on.write("two");
    on.keys(&["Enter"]);
    assert_eq!(on.text("A1"), "one\ntwo");
    on.keys(&["Shift+ArrowRight", "Shift+ArrowDown"]);
    on.write("=A1");
    on.keys(&["Ctrl+Enter"]);
    assert_eq!(["A2", "B2", "A3", "B3"].map(|name| on.text(name)), ["=A1", "=B1", "=A2", "=B2"]);
    on.0.undo();
    assert_eq!(on.text("B3"), "");
}

#[test]
fn an_entry_stays_open_while_another_device_changes_the_sheet() {
    let mut on = open(json!({ "A1": "old" }));
    on.keys(&["ArrowDown", "ArrowDown"]);
    on.write("mine");
    on.0.replace(&json!({ "cells": { "A1": { "v": "theirs" } } }));
    on.keys(&["Enter"]);
    assert_eq!((on.text("A1"), on.text("A3")), ("theirs", "mine"));
}

#[test]
fn nothing_changes_in_a_sheet_that_is_only_for_reading() {
    let mut on = with(json!({ "A1": "x" }), json!({}), true);
    on.write("y");
    assert_eq!(on.keys(&["Delete", "F2", "Ctrl+b", "ArrowDown"]), [false, false, false, true]);
    assert_eq!((on.text("A1"), on.0.entry.is_open(), on.at()), ("x", false, "A2".into()));
    assert_eq!(on.0.edits(), 0);
}

#[test]
fn references_are_put_where_one_can_stand() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "B2": "3" }));
    on.keys(&["ArrowRight", "ArrowRight"]);
    on.write("=");
    assert!(on.0.points());
    on.point("A1", "A1", None);
    assert_eq!(on.0.entry.text, "=A1");
    // Dragging on makes a range of it.
    on.point("A1", "B2", None);
    assert_eq!(on.0.entry.text, "=A1:B2");
    on.point("B2", "B2", None);
    on.keys(&["F4"]);
    assert_eq!(on.0.entry.text, "=$B$2");
    assert!(!on.0.points());
    on.write("*SUM(");
    on.point("A1", "B1", Some(Whole::Columns));
    let sides: Vec<_> = on.0.entry.mentioned().iter().map(|range| (range.left, range.right)).collect();
    assert_eq!(sides, [(1, 1), (0, 1)]);
    on.keys(&["Enter"]);
    assert_eq!(on.text("C1"), "=$B$2*SUM(A:B");
    assert_eq!(on.column(2, 1), ["18"]);
}

#[test]
fn arrow_keys_point_as_well() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "A3": "3" }));
    on.keys(&["ArrowDown"; 3]);
    on.write("=SUM(");
    on.keys(&["ArrowUp", "Ctrl+Shift+ArrowUp"]);
    assert_eq!(on.0.entry.text, "=SUM(A1:A3");
    on.write(")");
    on.keys(&["ArrowRight"]);
    assert_eq!(on.text("A4"), "=SUM(A1:A3)");
}

#[test]
fn nothing_points_inside_a_text_or_behind_a_value() {
    let mut on = open(json!({}));
    on.write("=\"see ");
    assert!(!on.0.points());
    on.write("\" & 5");
    assert!(!on.0.points());
    on.write(",");
    assert!(on.0.points());
}

#[test]
fn looks_are_turned_on_and_off() {
    let mut on = open(json!({ "A1": "x" }));
    on.go("A1:B1");
    let looks = |on: &mut Opened| {
        on.0.toggle_bold();
        on.0.set_align(crate::content::Align::Center);
        on.0.set_fill(2);
    };
    looks(&mut on);
    let look = json!({ "bold": true, "align": "center", "fill": 2 });
    let mut first = look.clone();
    first["v"] = "x".into();
    assert_eq!(on.cells(), json!({ "A1": first, "B1": look }));
    looks(&mut on);
    assert_eq!(on.cells(), json!({ "A1": { "v": "x" } }));
}

#[test]
fn decimals_are_counted_from_what_is_shown() {
    let mut on = open(json!({ "A1": "1.5", "A2": { "v": "2", "format": "number" } }));
    on.go("A1:A2");
    on.0.change_decimals(true);
    assert_eq!(on.column(0, 2), ["1.50", "2.00"]);
    on.0.change_decimals(false);
    on.0.change_decimals(false);
    assert_eq!(on.column(0, 2), ["2", "2"]);
    on.0.set_format(Some(Format::Percent));
    assert_eq!(on.column(0, 2), ["150%", "200%"]);
}

#[test]
fn a_whole_column_is_formatted_without_filling_the_largest_sheet() {
    let mut on = with(json!({}), json!({ "rows": 9000 }), false);
    on.go("B:B");
    on.0.set_format(Some(Format::Percent));
    assert_eq!(on.cells().as_object().unwrap().len(), 200);
}

#[test]
fn as_many_lines_are_added_as_are_selected() {
    let mut on = open(json!({ "A1": "a", "A2": "b", "A3": "c" }));
    on.go("2:3");
    on.0.insert_lines(Axis::Row, crate::commands::Side::Before);
    assert_eq!(on.column(0, 5), ["a", "", "", "b", "c"]);
    assert_eq!((on.0.range().lines(Axis::Row), on.0.selection.whole), ((1, 2), Some(Whole::Rows)));
    on.0.remove_lines(Axis::Row);
    assert_eq!(on.column(0, 3), ["a", "b", "c"]);
    on.0.undo();
    assert_eq!(on.0.range().lines(Axis::Row), (1, 2));
}

#[test]
fn it_stays_where_it_is_scrolled_when_columns_come_and_go() {
    let mut on = with(json!({ "A500": "x" }), json!({ "rows": 900 }), false);
    on.0.scroll_to(0.0, 5000.0);
    on.go("B:B");
    on.0.insert_lines(Axis::Col, crate::commands::Side::Before);
    on.0.remove_lines(Axis::Col);
    on.0.undo();
    assert_eq!(on.0.port.y, 5000.0);
    // Rows that are shown but not stored can't be taken from the ones that are.
    on.0.scrolled(Port { x: 0.0, y: 890.0 * ROW, ..on.0.port });
    on.go("950:960");
    on.0.remove_lines(Axis::Row);
    assert_eq!(on.0.shape().rows, 900);
}

#[test]
fn a_cell_stays_selected_when_the_last_lines_go() {
    let mut on = with(json!({ "A1": "a" }), json!({ "rows": 3 }), false);
    on.go("A1:A3");
    on.0.remove_lines(Axis::Row);
    assert_eq!((on.0.shape().rows, on.at()), (1, "A1".into()));
}

fn chapters() -> Opened {
    open(json!({ "A1": "Chapter", "B1": "Words", "A2": "Two", "B2": "30", "A3": "One", "B3": "10",
        "A4": "Six", "B4": "20", "D9": "apart" }))
}

#[test]
fn sorting_takes_the_block_around_a_cell_and_leaves_its_heading() {
    let mut on = chapters();
    on.go("B3");
    on.0.sort(false);
    assert_eq!(on.column(0, 4), ["Chapter", "One", "Six", "Two"]);
    assert_eq!(on.column(1, 4), ["Words", "10", "20", "30"]);
}

#[test]
fn a_heading_is_found_from_any_column_and_by_bold_type() {
    let mut on = chapters();
    on.go("A2");
    on.0.sort(false);
    assert_eq!(on.column(0, 4), ["Chapter", "One", "Six", "Two"]);
    let mut on = open(json!({ "A1": { "v": "Name", "bold": true }, "A2": "Mai", "A3": "Lan" }));
    on.go("A3");
    on.0.sort(false);
    assert_eq!(on.column(0, 3), ["Name", "Lan", "Mai"]);
    on.0.sort(true);
    assert_eq!(on.column(0, 3), ["Name", "Mai", "Lan"]);
}

#[test]
fn sorting_leaves_frozen_rows_and_takes_a_selection_as_it_is() {
    let mut on = with(json!({ "A1": "9", "A2": "3", "A3": "1", "A4": "2" }), json!({ "frozenRows": 1 }), false);
    on.go("A:A");
    on.0.sort(false);
    assert_eq!(on.column(0, 4), ["9", "1", "2", "3"]);
    on.go("A3:A4");
    on.0.sort(true);
    assert_eq!(on.column(0, 4), ["9", "1", "3", "2"]);
}

#[test]
fn filling_goes_down_along_a_neighbour_and_on_as_a_series() {
    let mut on = open(json!({ "A1": "=ROUND(B1)", "B1": "1", "B2": "2", "B3": "3", "C1": "Mon" }));
    on.go("A1:A2");
    on.0.fill_from(Axis::Row);
    assert_eq!(on.column(0, 3), ["1", "2", ""]);
    on.go("A3");
    on.0.fill_from(Axis::Row);
    assert_eq!(on.column(0, 3), ["1", "2", "3"]);
    on.go("C1");
    on.0.fill_along();
    assert_eq!(on.column(2, 4), ["Mon", "Tue", "Wed", ""]);
    on.go("B3:B5");
    on.0.continue_series();
    assert_eq!(on.column(1, 5), ["1", "2", "3", "4", "5"]);
    on.go("C1");
    on.write("Fri");
    on.0.commit(false);
    on.0.sync();
    on.go("C1:E1");
    on.0.continue_series();
    assert_eq!(["C1", "D1", "E1"].map(|name| on.text(name)), ["Fri", "Sat", "Sun"]);
    on.go("E1");
    on.0.fill_to(Range { bottom: 1, ..on.0.range() }, Mode::Flip);
    assert_eq!(on.text("E2"), "Sun");
}

/// Pastes what is on the clipboard, as from this app or as from another one.
fn paste(on: &mut Opened, offer: &crate::transfer::Offer) {
    on.0.paste_parcel(crate::clipboard::Parcel::read(offer.parcel.as_bytes()).unwrap());
}

#[test]
fn formulas_are_carried_inside_the_app_and_values_outside() {
    let mut on = open(json!({ "A1": "2", "B1": { "v": "=A1*2", "bold": true } }));
    on.go("A1:B1");
    let offer = on.0.copy(false);
    assert_eq!(offer.text, "2\t4");
    on.go("A2");
    paste(&mut on, &offer);
    assert_eq!(on.cells()["B2"], json!({ "v": "=A2*2", "bold": true }));
    assert_eq!(on.range(), "A2:B2");
    // A clipboard may give only text and HTML back. Values alone come from plain text.
    on.go("A3");
    on.0.paste_foreign(&offer.html, "2\t4");
    on.go("A4");
    on.0.paste_foreign("", "2\t4");
    assert_eq!((on.text("B3"), on.text("B4")), ("=A3*2", "4"));
}

#[test]
fn cells_that_were_cut_move_once() {
    let mut on = open(json!({ "A1": "2", "C1": "=A1" }));
    on.go("A1");
    let offer = on.0.copy(true);
    assert_eq!(on.0.cut.as_ref().map(|cut| cut.range.name()), Some("A1".into()));
    on.go("B5");
    let moved = json!({ "B5": { "v": "2" }, "C1": { "v": "=B5" } });
    paste(&mut on, &offer);
    assert_eq!(on.cells(), moved);
    paste(&mut on, &offer);
    assert_eq!(on.cells(), moved);
    on.go("B6");
    paste(&mut on, &offer);
    assert_eq!(on.cells()["B6"], json!({ "v": "2" }));
}

#[test]
fn a_copied_column_is_pasted_into_a_column_once() {
    let mut on = open(json!({ "A1": "1", "A2": "2" }));
    on.go("A:A");
    let offer = on.0.copy(false);
    on.go("C:C");
    paste(&mut on, &offer);
    let expected = json!({ "A1": { "v": "1" }, "A2": { "v": "2" }, "C1": { "v": "1" }, "C2": { "v": "2" } });
    assert_eq!(on.cells(), expected);
}
