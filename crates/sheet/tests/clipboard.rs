//! Copying, cutting and pasting, within the app and with other programs.

mod common;

use common::{CTRL, SHIFT, Screen, open, open_with, sheet};
use huangnotes_base::testing::settle;
use rune::{ClipboardContent, Key, KeyEvent};
use serde_json::{Value, json};

const TYPE: &str = "application/x-huangnotes-sheet";

/// Puts something on the clipboard as another program would.
fn give(on: &mut Screen, text: &str, html: Option<&str>) {
    let content = ClipboardContent::new(text.to_owned());
    on.clipboard.set_content(match html {
        Some(html) => content.with_html(html.to_owned()),
        None => content,
    });
}

fn paste(on: &mut Screen) {
    on.press(&["Mod+V"]);
    settle(&mut on.rt);
}

#[test]
fn cells_are_copied_with_their_formulas_and_looks() {
    let mut on = open(json!({ "A1": "2", "B1": { "v": "=A1*2", "bold": true } }));
    on.drag_between("A1", "B1");
    on.press(&["Mod+C"]);
    let html = on.clipboard.content().and_then(|content| content.html().map(str::to_owned)).unwrap();
    assert_eq!((on.copied(), html.contains("<td")), ("2\t4".into(), true));
    on.click("A2");
    paste(&mut on);
    assert_eq!(on.cells()["B2"], json!({ "v": "=A2*2", "bold": true }));
    assert_eq!((on.name(), on.shown(&["A2", "B2"])), ("A2:B2".into(), vec!["2".into(), "4".into()]));
    on.press(&["Mod+Z"]);
    assert_eq!(on.cells().as_object().unwrap().len(), 2);
}

#[test]
fn cells_that_were_cut_move_and_formulas_follow() {
    let mut on = open(json!({ "A1": "2", "C1": "=A1" }));
    on.press(&["Mod+X"]);
    assert_eq!(on.shown(&["A1"]), ["2"], "they stay until they are pasted");
    on.click("B5");
    let ([left, top, ..], [x, y, ..]) = (on.place("A1"), on.place("mark-1"));
    assert_eq!((x, y), (left, top), "an outline shows them");
    paste(&mut on);
    assert_eq!(on.cells(), json!({ "B5": { "v": "2" }, "C1": { "v": "=B5" } }));
    // From then on they are only copied.
    on.click("B6");
    paste(&mut on);
    assert_eq!(on.cells(), json!({ "B5": { "v": "2" }, "B6": { "v": "2" }, "C1": { "v": "=B5" } }));
}

#[test]
fn the_insert_key_copies_and_pastes_as_well() {
    let mut on = open(json!({ "A1": "=1+1" }));
    on.key(KeyEvent { key: Key::Insert, mods: CTRL });
    on.press(&["ArrowDown"]);
    on.key(KeyEvent { key: Key::Insert, mods: SHIFT });
    settle(&mut on.rt);
    assert_eq!(on.cells()["A2"], json!({ "v": "=1+1" }));
}

#[test]
fn escape_and_any_change_drop_a_cut() {
    let mut on = open(json!({ "A1": "2" }));
    on.press(&["Mod+X"]);
    assert!(on.has("mark-1"));
    on.press(&["Escape"]);
    assert!(!on.has("mark-1"));
    on.press(&["Tab"]);
    assert_eq!(on.name(), "B1", "that Escape was for the cut, so Tab stays in the sheet");
    paste(&mut on);
    assert_eq!(on.cells(), json!({ "A1": { "v": "2" }, "B1": { "v": "2" } }));
    on.press(&["Mod+X", "ArrowDown"]);
    on.write("x");
    on.press(&["Enter"]);
    assert!(!on.has("mark-1"));
}

#[test]
fn the_menu_copies_cuts_and_pastes_as_the_keys_do() {
    let mut on = open(json!({ "A1": "=1+1" }));
    on.right_click("A1");
    on.choose(&["Copy"]);
    on.right_click("B2");
    on.choose(&["Paste"]);
    settle(&mut on.rt);
    assert_eq!(on.cells()["B2"], json!({ "v": "=1+1" }));
    on.right_click("B2");
    on.choose(&["Cut"]);
    on.right_click("C3");
    on.choose(&["Paste"]);
    settle(&mut on.rt);
    assert_eq!(on.cells(), json!({ "A1": { "v": "=1+1" }, "C3": { "v": "=1+1" } }));
}

#[test]
fn a_table_from_another_program_is_pasted_as_values() {
    let mut on = open(json!({}));
    let html = "<table><tr><td style=\"font-weight:700\">Name</td><td align=center>Age</td></tr><tr><td>Mai</td><td>31</td></tr></table>";
    give(&mut on, "Name\tAge\r\nMai\t31\r\n", Some(html));
    paste(&mut on);
    let expected = json!({ "A1": { "v": "Name", "bold": true }, "B1": { "v": "Age", "align": "center" },
        "A2": { "v": "Mai" }, "B2": { "v": "31" } });
    assert_eq!((on.cells(), on.name()), (expected, "A1:B2".into()));
    on.click("D1");
    give(&mut on, "1\t2\n\"a\nb\"\t=1+2", None);
    paste(&mut on);
    assert_eq!(on.shown(&["D1", "E1", "D2", "E2"]), ["1", "2", "a b", "3"]);
}

#[test]
fn copied_cells_come_back_from_a_clipboard_that_keeps_only_text_and_html() {
    let mut on = open(json!({ "A1": "2", "B1": "=A1*2" }));
    on.drag_between("A1", "B1");
    on.press(&["Mod+C"]);
    let (text, html) = (on.copied(), on.clipboard.content().unwrap().html().unwrap().to_owned());
    give(&mut on, &text, Some(&html));
    assert!(on.clipboard.read_format(TYPE).is_none());
    on.click("A2");
    paste(&mut on);
    assert_eq!(on.cells()["B2"], json!({ "v": "=A2*2" }));
    // Only values, for text alone.
    give(&mut on, &text, None);
    on.click("A3");
    paste(&mut on);
    assert_eq!(on.cells()["B3"], json!({ "v": "4" }));
}

#[test]
fn a_block_repeats_where_it_fits_and_a_column_goes_into_a_column_once() {
    let mut on = open(json!({ "A1": "1", "A2": "2" }));
    on.press(&["Mod+C"]);
    on.drag_between("C1", "D2");
    paste(&mut on);
    assert_eq!(on.shown(&["C1", "D1", "C2", "D2"]), ["1", "1", "1", "1"]);
    on.press(&["Mod+Z"]);
    on.click("name-A");
    on.press(&["Mod+C"]);
    assert_eq!(on.copied(), "1\r\n2");
    on.click("name-C");
    paste(&mut on);
    let expected = json!({ "A1": { "v": "1" }, "A2": { "v": "2" }, "C1": { "v": "1" }, "C2": { "v": "2" } });
    assert_eq!(on.cells(), expected);
}

#[test]
fn while_typing_copy_and_paste_are_about_the_text() {
    let mut on = open(json!({ "A1": "word" }));
    on.press(&["F2", "Shift+Home", "Mod+C"]);
    assert_eq!((on.copied(), on.clipboard.read_format(TYPE).is_none()), ("word".into(), true));
    on.press(&["End"]);
    give(&mut on, "s\r\nand more", None);
    paste(&mut on);
    assert_eq!(on.entry(), "words\nand more");
    on.press(&["Enter"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "words\nand more" } }));
}

#[test]
fn text_that_is_dropped_on_the_app_or_comes_from_a_script_is_pasted_as_well() {
    let mut on = open(json!({}));
    on.rt.paste("1\t2");
    settle(&mut on.rt);
    assert_eq!((on.shown(&["A1", "B1"]), on.name()), (vec!["1".into(), "2".into()], "A1:B1".into()));
}

#[test]
fn a_sheet_that_is_only_for_reading_is_not_pasted_into() {
    let content: Value = sheet(json!({ "A1": "x" }), json!({}));
    let mut on = open_with(&content, true, (1000.0, 600.0));
    give(&mut on, "y", None);
    paste(&mut on);
    on.rt.paste("z");
    settle(&mut on.rt);
    assert_eq!((on.cells(), on.edits()), (content["cells"].clone(), 0));
}
