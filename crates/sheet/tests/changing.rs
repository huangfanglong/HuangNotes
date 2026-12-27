//! What the bar, the menus, the keys and the pointer change about cells, rows and columns.

mod common;

use common::{CTRL, Screen, open, open_with, sheet};
use huangnotes_base::testing::settle;
use rune::Mods;
use serde_json::{Value, json};

fn text(value: &str) -> Vec<String> {
    value.split(' ').map(str::to_owned).collect()
}

fn select(on: &mut Screen, name: &str) {
    on.click(&format!("name-{}", on.id.number()));
    on.write(name);
    on.press(&["Enter"]);
    assert_eq!(on.name(), name);
}

/// Opens the menu of what is selected, at a cell or a name in it.
fn menu(on: &mut Screen, at: &str, labels: &[&str]) {
    on.right_click(at);
    on.choose(labels);
}

#[test]
fn buttons_and_keys_turn_looks_on_and_off() {
    let mut on = open(json!({ "A1": "x" }));
    select(&mut on, "A1:B1");
    on.click("bold");
    on.click("text-align-center");
    on.click("fill-2");
    let look = json!({ "bold": true, "align": "center", "fill": 2 });
    let mut first = look.clone();
    first["v"] = "x".into();
    assert_eq!(on.cells(), json!({ "A1": first, "B1": look }));
    assert!(on.is_focused(), "the cells keep the keys");
    let fill = |on: &Screen, cell: &str| on.part(cell).unwrap().fill;
    let marks = on.rt.state.theme.marks;
    assert_eq!(fill(&on, "A1"), marks[1]);
    assert!(fill(&on, "B1") != marks[1] && fill(&on, "B1") != fill(&on, "C1"), "mixed with the colour of a selection");
    on.press(&["Mod+B"]);
    on.click("text-align-center");
    on.click("fill-2");
    assert_eq!(on.cells(), json!({ "A1": { "v": "x" } }));
    on.click("text-align-right");
    on.click("text-align-left");
    assert_eq!(on.cells()["B1"], json!({ "align": "left" }));
}

#[test]
fn a_format_is_chosen_from_a_menu_and_decimals_with_buttons() {
    let mut on = open(json!({ "A1": "1.5", "A2": "2" }));
    select(&mut on, "A1:A2");
    let format = format!("format-{}", on.id.number());
    assert_eq!(on.words(&format), "As typed");
    on.click(&format);
    assert_eq!(
        on.menu(),
        text("As_typed Number Percent Date Text").iter().map(|s| s.replace('_', " ")).collect::<Vec<_>>()
    );
    on.choose(&["Number"]);
    assert_eq!((on.words(&format), on.shown(&["A1", "A2"])), ("Number".into(), text("1.5 2")));
    on.click("more");
    assert_eq!(on.shown(&["A1", "A2"]), ["1.50", "2.00"]);
    on.click("fewer");
    on.click("fewer");
    assert_eq!(on.shown(&["A1", "A2"]), ["2", "2"]);
    on.click(&format);
    on.choose(&["Percent"]);
    assert_eq!(on.shown(&["A1", "A2"]), ["150%", "200%"]);
    // In an empty percent cell a bare number is a percentage.
    on.press(&["Delete"]);
    on.write("30");
    on.press(&["Mod+Enter"]);
    assert_eq!(on.shown(&["A1", "A2"]), ["30%", "30%"]);
    on.click(&format);
    on.choose(&["Text"]);
    on.write("007");
    on.press(&["Enter"]);
    assert_eq!((on.shown(&["A1"]), on.cells()["A1"].clone()), (text("007"), json!({ "v": "007", "format": "text" })));
}

#[test]
fn delete_clears_what_was_typed_and_the_menu_clears_the_rest() {
    let mut on = open(json!({ "A1": { "v": "x", "bold": true }, "B1": "y" }));
    select(&mut on, "A1:B1");
    on.press(&["Delete"]);
    assert_eq!(on.cells(), json!({ "A1": { "bold": true } }));
    on.press(&["Mod+Z"]);
    menu(&mut on, "A1", &["Clear formatting"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "x" }, "B1": { "v": "y" } }));
    menu(&mut on, "A1", &["Clear"]);
    assert_eq!((on.cells(), on.is_focused()), (json!({}), true));
    on.press(&["Mod+Z", "Backspace"]);
    assert_eq!(on.cells(), json!({}));
}

#[test]
fn everything_can_be_undone_and_done_again() {
    let mut on = open(json!({}));
    for (text, key) in [("1", "Enter"), ("2", "Enter"), ("=A1+A2", "Enter")] {
        on.write(text);
        on.press(&[key]);
    }
    assert_eq!(on.shown(&["A3"]), ["3"]);
    on.press(&["Mod+Z"]);
    assert_eq!((on.cells(), on.name()), (json!({ "A1": { "v": "1" }, "A2": { "v": "2" } }), "A3".into()));
    on.press(&["Mod+Z", "Mod+Z"]);
    assert_eq!((on.cells(), on.name()), (json!({}), "A1".into()));
    let edits = on.edits();
    on.press(&["Mod+Z"]);
    assert_eq!(on.edits(), edits, "there is nothing before");
    on.press(&["Mod+Y", "Mod+Shift+Z", "Mod+Y"]);
    assert_eq!(on.shown(&["A1", "A2", "A3"]), ["1", "2", "3"]);
}

#[test]
fn today_is_typed_with_a_key() {
    let mut on = open(json!({}));
    on.press(&["Mod+;"]);
    assert_eq!(on.shown(&["A1"]), [huangnotes_base::time::today()]);
    on.write("=TODAY()");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["A1"]), [huangnotes_base::time::today()]);
}

#[test]
fn rows_and_columns_are_added_and_deleted_from_the_menu_of_a_cell() {
    let mut on = open(json!({ "A1": "a", "A2": "b", "B1": "=A2" }));
    menu(&mut on, "A2", &["Insert", "Row above"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "a" }, "A3": { "v": "b" }, "B1": { "v": "=A3" } }));
    assert_eq!(on.name(), "2:2");
    menu(&mut on, "A1", &["Insert", "Row below"]);
    menu(&mut on, "A1", &["Insert", "Column to the left"]);
    menu(&mut on, "A1", &["Insert", "Column to the right"]);
    assert_eq!(on.cells(), json!({ "C1": { "v": "a" }, "C4": { "v": "b" }, "D1": { "v": "=C4" } }));
    menu(&mut on, "C2", &["Delete", "Row"]);
    menu(&mut on, "A1", &["Delete", "Column"]);
    assert_eq!(on.cells(), json!({ "B1": { "v": "a" }, "B3": { "v": "b" }, "C1": { "v": "=B3" } }));
}

#[test]
fn as_many_lines_are_added_and_deleted_as_are_selected() {
    let mut on = open(json!({ "A1": "a", "A2": "b", "A3": "c" }));
    on.drag_between("number-2", "number-3");
    menu(&mut on, "number-3", &["Insert 2 rows above"]);
    assert_eq!((on.shown(&["A1", "A4", "A5"]), on.name()), (text("a b c"), "2:3".into()));
    menu(&mut on, "number-2", &["Delete 2 rows"]);
    assert_eq!(on.shown(&["A1", "A2", "A3"]), ["a", "b", "c"]);
    on.click("name-A");
    menu(&mut on, "name-A", &["Insert column to the right"]);
    menu(&mut on, "name-A", &["Insert column to the left"]);
    assert_eq!((on.shown(&["B1"]), on.name()), (text("a"), "A:A".into()));
    menu(&mut on, "name-A", &["Delete column"]);
    assert_eq!(on.shown(&["A1"]), ["a"]);
    on.click("number-1");
    menu(&mut on, "number-1", &["Insert row below"]);
    assert_eq!(on.shown(&["A1", "A3"]), ["a", "b"]);
}

#[test]
fn a_menu_opens_on_what_it_is_for() {
    let mut on = open(json!({ "A1": "a" }));
    on.right_click("C3");
    assert_eq!(on.name(), "C3");
    on.press(&["Escape"]);
    assert_eq!((on.menu().len(), on.is_focused()), (0, true));
    // Inside a selection it is for all of it.
    on.drag_between("B2", "D4");
    on.right_click("C3");
    assert!(on.name() == "B2:D4" && on.menu().contains(&"Continue the series".into()));
    on.press(&["Escape"]);
    on.right_click("name-B");
    assert!(on.name() == "B:B" && on.menu().contains(&"Set width…".into()));
    on.press(&["Escape"]);
    // The menu key opens it below the selected cell.
    on.press(&["Mod+Home"]);
    on.key(rune::KeyEvent { key: rune::Key::ContextMenu, mods: Mods::NONE });
    assert!(on.menu().contains(&"Paste".into()));
    let ([left, top, ..], [x, y, _, height]) = (on.place("menu"), on.place("A1"));
    assert!((left - x).abs() < 9.0 && (top - y - height).abs() < 9.0, "{left}, {top}");
    on.press(&["Escape", "ArrowDown"]);
    assert_eq!(on.name(), "A2");
}

#[test]
fn a_menu_opens_even_if_something_else_had_the_keys() {
    let mut on = open(json!({ "A1": "a" }));
    on.click("other");
    menu(&mut on, "A1", &["Clear"]);
    assert_eq!((on.cells(), on.is_focused()), (json!({}), true));
}

#[test]
fn rows_are_sorted_from_the_menu() {
    let table = json!({ "A1": "Chapter", "B1": "Words", "A2": "Two", "B2": "30", "A3": "One", "B3": "10",
        "A4": "Six", "B4": "20", "D9": "apart" });
    let mut on = open(table);
    menu(&mut on, "B3", &["Sort A to Z"]);
    assert_eq!(on.shown(&["A1", "A2", "A3", "A4", "D9"]), ["Chapter", "One", "Six", "Two", "apart"]);
    menu(&mut on, "A2", &["Sort Z to A"]);
    assert_eq!(on.shown(&["A2", "A3", "A4"]), ["Two", "Six", "One"]);
    on.click("name-B");
    menu(&mut on, "name-B", &["Sort A to Z"]);
    assert_eq!(on.shown(&["A2", "A3", "A4"]), ["One", "Six", "Two"]);
}

#[test]
fn rows_and_columns_are_frozen_from_the_menu() {
    let mut on = open(json!({ "A1": "a" }));
    on.click("number-1");
    menu(&mut on, "number-1", &["Freeze row 1"]);
    assert_eq!(on.content()["frozenRows"], 1);
    on.click("name-B");
    menu(&mut on, "name-B", &["Freeze columns A to B"]);
    assert_eq!(on.content()["frozenColumns"], 2);
    on.right_click("name-B");
    assert!(!on.menu().iter().any(|label| label.starts_with("Freeze")), "they are already");
    on.choose(&["Unfreeze columns"]);
    on.click("number-1");
    menu(&mut on, "number-1", &["Unfreeze rows"]);
    assert_eq!((on.content()["frozenRows"].clone(), on.content()["frozenColumns"].clone()), (json!(0), json!(0)));
    // More than a few would leave little of the window.
    on.click("number-13");
    on.right_click("number-13");
    let entry = on.rt.elements().into_iter().find(|part| part.label.as_deref() == Some("Freeze rows 1 to 13"));
    assert!(entry.unwrap().disabled);
}

#[test]
fn a_column_is_made_wider_with_the_pointer() {
    let mut on = open(json!({ "A1": "a", "B1": "b" }));
    let edge = on.middle("edge-A");
    on.down(edge);
    on.move_to((edge.0 + 30.0, edge.1 + 5.0));
    assert_eq!((on.place("A1")[2], on.edits()), (134.0, 0), "it shows while it is dragged");
    on.up((edge.0 + 30.0, edge.1 + 5.0));
    assert_eq!((on.content()["widths"].clone(), on.edits()), (json!({ "A": 134 }), 1));
    // Never so narrow that it is gone. Escape brings back what was.
    let edge = on.middle("edge-B");
    on.rest();
    on.drag(edge, (edge.0 - 500.0, edge.1));
    assert_eq!(on.content()["widths"], json!({ "A": 134, "B": 24 }));
    let edge = on.middle("edge-A");
    on.down(edge);
    on.move_to((edge.0 + 70.0, edge.1));
    on.press(&["Escape"]);
    on.up((edge.0 + 70.0, edge.1));
    assert_eq!((on.place("A1")[2], on.content()["widths"].clone()), (134.0, json!({ "A": 134, "B": 24 })));
}

#[test]
fn several_columns_get_the_same_width() {
    let mut on = open(json!({}));
    on.drag_between("name-B", "name-D");
    let edge = on.middle("edge-C");
    on.drag(edge, (edge.0 + 20.0, edge.1));
    assert_eq!(on.content()["widths"], json!({ "B": 124, "C": 124, "D": 124 }));
}

#[test]
fn a_double_click_on_an_edge_fits_a_column_to_its_text() {
    let mut on = open(json!({ "A1": "a text that is somewhat longer than the column", "A2": "x" }));
    on.double_click("edge-A");
    let width = on.place("A1")[2];
    assert!(width > 200.0 && width < 400.0, "{width}");
    let [left, _, size, _] = on.place("A1");
    let words =
        on.rt.elements().into_iter().find(|part| {
            part.text.as_deref().is_some_and(|text| text.starts_with("a text")) && part.path.contains("A1")
        });
    let text = words.unwrap();
    assert!(text.text_size.unwrap()[0] + 14.0 <= size && text.rect[0] == left + 7.0);
    // An empty one gets the usual width.
    on.drag_between("edge-B", "name-D");
    on.double_click("edge-B");
    assert_eq!(on.place("name-B")[2], 104.0);
    on.click("name-A");
    menu(&mut on, "name-A", &["Fit width to text"]);
    assert_eq!(on.place("A1")[2], width);
}

#[test]
fn a_width_is_asked_for_in_pixels() {
    let mut on = open(json!({}));
    on.click("name-B");
    menu(&mut on, "name-B", &["Set width…"]);
    let words = huangnotes_base::testing::words(&on.rt);
    assert!(words.contains("Width of column B") && words.contains("In pixels. The usual width is 104."), "{words}");
    assert_eq!(on.words("question-line"), "104");
    on.write("150");
    on.press(&["Enter"]);
    assert_eq!((on.content()["widths"].clone(), on.is_focused()), (json!({ "B": 150 }), true));
    on.drag_between("name-B", "name-C");
    menu(&mut on, "name-B", &["Set width…"]);
    assert!(huangnotes_base::testing::words(&on.rt).contains("Width of the columns"));
    on.write("no number");
    on.press(&["Enter"]);
    menu(&mut on, "name-B", &["Set width…"]);
    on.press(&["Escape"]);
    assert_eq!(on.content()["widths"], json!({ "B": 150 }));
}

#[test]
fn the_handle_fills_cells() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "B1": "5" }));
    on.drag_between("A1", "A2");
    let handle = on.middle("handle");
    on.down(handle);
    on.move_to(on.middle("A5"));
    // An outline shows how far it goes.
    let [_, top, _, height] = on.place("mark-1");
    assert_eq!((top, height), (on.place("A1")[1], 5.0 * 24.0));
    on.up(on.middle("A5"));
    assert_eq!((on.shown(&["A3", "A4", "A5"]), on.name()), (text("3 4 5"), "A1:A5".into()));
    on.rest();
    // A single number repeats, and with Ctrl it goes on.
    on.click("B1");
    on.drag_between("handle", "B3");
    assert_eq!(on.shown(&["B2", "B3"]), ["5", "5"]);
    on.click("B1");
    let (from, to) = (on.middle("handle"), on.middle("D1"));
    on.down(from);
    on.hold(CTRL);
    on.move_to(to);
    on.up(to);
    on.hold(Mods::NONE);
    assert_eq!(on.shown(&["C1", "D1"]), ["6", "7"]);
    on.press(&["Mod+Z"]);
    assert_eq!(on.shown(&["C1", "D1"]), ["", ""]);
}

#[test]
fn a_double_click_on_the_handle_fills_as_far_as_the_neighbours_go() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "A3": "3", "B1": "=A1*2" }));
    on.click("B1");
    on.double_click("handle");
    assert_eq!((on.shown(&["B1", "B2", "B3", "B4"]), on.name()), (text("2 4 6 "), "B1:B3".into()));
}

#[test]
fn keys_fill_down_and_to_the_right() {
    let mut on = open(json!({ "A1": "=B1*2", "B1": "1", "B2": "2", "B3": "3" }));
    select(&mut on, "A1:A3");
    on.press(&["Mod+D"]);
    assert_eq!(on.shown(&["A1", "A2", "A3"]), ["2", "4", "6"]);
    on.click("C1");
    on.press(&["Mod+R"]);
    assert_eq!(on.shown(&["C1"]), ["1"]);
    // The app replaces in the whole book with this one.
    on.click("D1");
    on.press(&["Mod+Shift+R"]);
    assert_eq!(on.shown(&["D1"]), [""]);
}

#[test]
fn a_series_goes_on_from_the_menu() {
    let mut on = open(json!({ "A1": "Mon", "B1": "Chapter 1" }));
    select(&mut on, "A1:A3");
    menu(&mut on, "A2", &["Continue the series"]);
    select(&mut on, "B1:D1");
    menu(&mut on, "C1", &["Continue the series"]);
    assert_eq!(on.shown(&["A2", "A3", "C1", "D1"]), ["Tue", "Wed", "Chapter 2", "Chapter 3"]);
}

#[test]
fn a_sheet_that_is_only_for_reading_offers_only_copying() {
    let content: Value = sheet(json!({ "A1": "x", "A2": "2" }), json!({}));
    let mut on = open_with(&content, true, (1000.0, 600.0));
    assert!(!on.has("tools") && !on.has("handle") && !on.has("edge-A"));
    on.right_click("A1");
    assert_eq!(on.menu(), ["Copy"]);
    on.choose(&["Copy"]);
    assert_eq!(on.copied(), "x");
    on.press(&["ArrowDown", "Mod+X", "ArrowDown", "Mod+V"]);
    assert_eq!((on.cells(), on.copied()), (content["cells"].clone(), "2".into()));
    // Until it may be written to again.
    let id = on.id;
    on.rt.update(move |w, _| w.get_mut(id).unwrap().set_readonly(false));
    settle(&mut on.rt);
    on.write("y");
    on.press(&["Enter"]);
    assert!(on.has("tools") && on.cells()["A3"]["v"] == "y");
}

#[test]
fn another_device_changes_the_sheet() {
    let mut on = open(json!({ "A1": "old", "B2": "x" }));
    on.click("B2");
    on.press(&["F2"]);
    on.write("y");
    let theirs =
        json!({ "cells": { "A1": { "v": "theirs" }, "B2": { "v": "z" } }, "rows": 300, "later": { "kept": 1 } });
    on.rt.update(|w, _| {
        let id = w.the::<common::Shown>().0;
        w.get_mut(id).unwrap().replace(&theirs);
    });
    settle(&mut on.rt);
    // What is being typed isn't lost, and nobody has lost the place.
    assert_eq!(
        (on.shown(&["A1"]), on.entry(), on.name(), on.is_focused()),
        (text("theirs"), "xy".into(), "B2".into(), true)
    );
    on.press(&["Enter"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "theirs" }, "B2": { "v": "xy" } }));
    assert_eq!((on.content()["later"].clone(), on.content()["rows"].clone()), (json!({ "kept": 1 }), json!(300)));
    on.press(&["Mod+Z", "Mod+Z"]);
    assert_eq!(on.cells()["A1"], json!({ "v": "theirs" }), "their change isn't undone");
}
