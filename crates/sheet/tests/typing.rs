//! Typing into cells, in the grid and in the bar.

mod common;

use common::{Heard, SHIFT, open, open_with, sheet};
use huangnotes_base::testing::{settle, wait};
use rune::{Ime, Key, Mods};
use serde_json::json;

#[test]
fn typing_replaces_what_a_cell_holds() {
    let mut on = open(json!({ "A1": "old" }));
    on.write("new");
    assert_eq!((on.entry(), on.bar(), on.shown(&["A1"])), ("new".into(), "new".into(), vec!["old".into()]));
    on.press(&["Enter"]);
    assert_eq!((on.shown(&["A1"]), on.name(), on.entry()), (vec!["new".into()], "A2".into(), String::new()));
    assert_eq!(on.cells(), json!({ "A1": { "v": "new" } }));
}

#[test]
fn escape_gives_up() {
    let mut on = open(json!({ "A1": "old" }));
    on.write("x");
    on.press(&["Escape"]);
    assert_eq!((on.cells(), on.entry(), on.name()), (json!({ "A1": { "v": "old" } }), String::new(), "A1".into()));
    // The keys still go to the cells.
    on.press(&["ArrowDown"]);
    assert_eq!(on.name(), "A2");
}

#[test]
fn tab_goes_on_to_the_right_and_enter_back_below_the_first() {
    let mut on = open(json!({}));
    for (text, key) in [("1", "Tab"), ("2", "Tab"), ("3", "Enter")] {
        on.write(text);
        on.press(&[key]);
    }
    assert_eq!((on.shown(&["A1", "B1", "C1"]), on.name()), (vec!["1".into(), "2".into(), "3".into()], "A2".into()));
    on.press(&["Shift+Enter", "ArrowRight", "Shift+Tab"]);
    assert_eq!(on.name(), "A1");
}

#[test]
fn f2_and_a_double_click_change_a_text_in_place() {
    let mut on = open(json!({ "A1": "cat", "B2": "dog" }));
    on.press(&["F2", "ArrowLeft"]);
    on.write("r");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["A1"]), ["cart"]);
    on.double_click("B2");
    assert_eq!((on.entry(), on.name()), ("dog".into(), "B2".into()));
    on.write("s");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["B2"]), ["dogs"]);
}

#[test]
fn an_arrow_key_ends_what_was_begun_by_typing() {
    let mut on = open(json!({}));
    on.write("one");
    on.press(&["ArrowRight"]);
    assert_eq!((on.shown(&["A1"]), on.name()), (vec!["one".into()], "B1".into()));
    // F2 gives the arrows to the caret, and once more takes them back.
    on.write("two");
    on.press(&["F2", "ArrowLeft"]);
    on.write("-");
    on.press(&["F2", "ArrowDown"]);
    assert_eq!((on.shown(&["B1"]), on.name()), (vec!["tw-o".into()], "B2".into()));
}

#[test]
fn alt_enter_breaks_a_line_and_ctrl_enter_fills_the_selection() {
    let mut on = open(json!({}));
    on.write("one");
    on.press(&["Alt+Enter"]);
    on.write("two");
    on.press(&["Enter"]);
    assert_eq!((on.cells(), on.shown(&["A1"])), (json!({ "A1": { "v": "one\ntwo" } }), vec!["one two".into()]));
    on.press(&["Shift+ArrowRight"]);
    on.write("5");
    on.press(&["Mod+Enter"]);
    assert_eq!((on.shown(&["A2", "B2"]), on.name()), (vec!["5".into(), "5".into()], "A2:B2".into()));
}

#[test]
fn the_field_grows_with_its_text_down_and_to_the_edge_of_the_window() {
    let mut on = open(json!({}));
    let field = format!("cell-field-{}", on.id.number());
    on.write("a");
    let [left, top, width, height] = on.place(&field);
    assert_eq!((left, top, width, height), (on.place("A1")[0], on.place("A1")[1], 103.0, 23.0));
    on.write(&"many words ".repeat(12));
    let [_, _, width, height] = on.place(&field);
    assert!(width > 600.0 && height == 23.0, "{width} × {height}");
    on.write(&"many words ".repeat(12));
    let [left, _, width, height] = on.place(&field);
    let [grid, _, room, _] = on.place(&format!("cells-{}", on.id.number()));
    assert!(left + width <= grid + room && height == 46.0, "{left} + {width}, {height}");
}

#[test]
fn the_field_moves_with_its_cell_and_a_wheel_over_it_scrolls() {
    let mut on = open(json!({}));
    let field = format!("cell-field-{}", on.id.number());
    on.click("C9");
    on.write("x");
    let (x, y) = on.middle(&field);
    on.rt.wheel(x, y, -48.0);
    for _ in 0..40 {
        on.rt.frame(1.0 / 60.0);
        let (field, cell) = (on.place(&field), on.place("C9"));
        assert!((field[1] - cell[1]).abs() < 0.6 && field[0] == cell[0], "{field:?} {cell:?}");
    }
    assert!(on.middle(&field).1 < y - 20.0);
    assert_eq!(on.entry(), "x");
}

#[test]
fn a_field_over_a_frozen_cell_stays_with_it() {
    let content = sheet(json!({ "A1": "x" }), json!({ "frozenRows": 1, "frozenColumns": 1, "rows": 900 }));
    let mut on = open_with(&content, false, (1000.0, 600.0));
    let (x, y) = on.middle("D9");
    on.rt.wheel_xy(x, y, -104.0, 0.0);
    wait(&mut on.rt, 1.0);
    on.rt.wheel(x, y, -480.0);
    wait(&mut on.rt, 1.0);
    let field = format!("cell-field-{}", on.id.number());
    for cell in ["A1", "C1", "A24", "D24"] {
        on.click(cell);
        on.press(&["F2"]);
        assert_eq!(on.place(&field)[..2], on.place(cell)[..2], "over {cell}");
        on.press(&["Escape"]);
    }
}

#[test]
fn many_lines_scroll_into_view_as_they_are_typed() {
    let mut on = open(json!({}));
    let field = format!("cell-field-{}", on.id.number());
    let [_, top, _, height] = on.place(&format!("cells-{}", on.id.number()));
    on.click("B19");
    for _ in 0..6 {
        on.write("a");
        on.press(&["Alt+Enter"]);
    }
    let [_, y, _, own] = on.place(&field);
    assert!(own == 7.0 * 23.0 && y + own <= top + height + 0.5, "{y} + {own} in {top} + {height}");
    assert_eq!(on.place("B19")[1], y);
}

#[test]
fn the_caret_stays_in_view_in_the_bar() {
    let mut on = open(json!({}));
    on.click("words");
    for _ in 0..16 {
        on.write("a");
        on.press(&["Alt+Enter"]);
    }
    let [_, top, _, height] = on.place(&format!("bar-text-{}", on.id.number()));
    let [_, y, _, caret] = on.rt.ime_area().unwrap();
    assert_eq!(height, 210.0);
    assert!(y >= top && y + caret <= top + height, "{y} in {top} + {height}");
}

#[test]
fn an_input_method_opens_its_window_at_the_selected_cell() {
    let mut on = open(json!({}));
    on.click("C5");
    let ([x, y, _, height], [left, top, ..]) = (on.rt.ime_area().unwrap(), on.place("C5"));
    assert!((x - left - 7.0).abs() < 1.5 && y >= top && y + height <= top + 24.0, "{x}, {y} at {left}, {top}");
}

#[test]
fn a_text_is_written_in_the_bar_as_well() {
    let mut on = open(json!({ "A1": "cat", "A2": "x" }));
    on.click("words");
    // The caret went where the press was, behind the text.
    on.write("s");
    assert_eq!((on.bar(), on.entry()), ("cats".into(), "cats".into()));
    on.press(&["Enter"]);
    assert_eq!((on.shown(&["A1"]), on.name(), on.is_focused()), (vec!["cats".into()], "A2".into(), true));
    on.click("words");
    on.write("y");
    on.press(&["Escape"]);
    assert_eq!((on.bar(), on.is_focused()), ("x".into(), true));
}

#[test]
fn an_entry_goes_on_from_the_cell_to_the_bar_and_back() {
    let mut on = open(json!({ "A1": "1" }));
    on.click("B2");
    on.write("ab");
    on.click("words");
    on.write("c");
    on.click(&format!("cell-field-{}", on.id.number()));
    on.write("d");
    assert_eq!((on.entry().len(), on.bar(), on.edits()), (4, on.entry(), 4), "all of it is one entry");
    on.press(&["Escape"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "1" } }));
    // Cells go into a formula in the bar as well, which keeps the caret.
    on.click("words");
    on.write("=");
    on.click("A1");
    on.write("+1");
    assert_eq!((on.bar(), on.is_focused()), ("=A1+1".into(), false));
    on.press(&["Enter"]);
    assert_eq!((on.shown(&["B2"]), on.name(), on.is_focused()), (vec!["2".into()], "B3".into(), true));
}

#[test]
fn a_long_text_opens_over_the_grid_while_it_is_written_in_the_bar() {
    let mut on = open(json!({ "A1": "a long text ".repeat(60) }));
    let box_height = |on: &common::Screen| on.place(&format!("bar-text-{}", on.id.number()))[3];
    let grid = on.place("A1");
    assert_eq!(box_height(&on), 30.0);
    on.click("words");
    let open = box_height(&on);
    assert!(open > 100.0 && open <= 210.0, "{open}");
    assert_eq!(on.place("A1"), grid);
    on.press(&["Escape"]);
    assert_eq!(box_height(&on), 30.0);
}

#[test]
fn a_press_on_another_cell_keeps_what_was_typed() {
    let mut on = open(json!({}));
    on.write("kept");
    on.click("C3");
    assert_eq!((on.shown(&["A1"]), on.name()), (vec!["kept".into()], "C3".into()));
}

#[test]
fn leaving_the_sheet_keeps_what_was_typed() {
    let mut on = open(json!({}));
    on.write("kept");
    on.click("other");
    assert_eq!((on.cells(), on.is_focused()), (json!({ "A1": { "v": "kept" } }), false));
}

#[test]
fn half_written_text_is_there_to_be_saved_but_half_a_formula_is_not() {
    let mut on = open(json!({ "A1": "old" }));
    on.write("A lo");
    assert_eq!((on.edits(), on.cells()), (4, json!({ "A1": { "v": "A lo" } })));
    on.press(&["Escape"]);
    assert_eq!((on.edits(), on.cells()), (5, json!({ "A1": { "v": "old" } })));
    on.write("=SUM(");
    assert_eq!((on.edits(), on.cells()), (5, json!({ "A1": { "v": "old" } })));
    // The app keeps it when the note is closed.
    on.rt.state.get_mut(on.id).unwrap().finish();
    assert_eq!(on.cells(), json!({ "A1": { "v": "=SUM(" } }));
}

#[test]
fn an_input_method_begins_an_entry_and_nothing_of_it_is_lost() {
    let mut on = open(json!({ "A1": "old" }));
    on.rt.ime(Ime::Preedit("ni".into(), Some((2, 2)), Vec::new()));
    settle(&mut on.rt);
    let field = format!("cell-field-{}", on.id.number());
    assert_eq!(on.place(&field)[..2], on.place("A1")[..2]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "ni" } }), "what it shows is there to be saved");
    on.rt.ime(Ime::Preedit("nihao".into(), Some((5, 5)), Vec::new()));
    settle(&mut on.rt);
    on.rt.ime(Ime::Commit("你好".into()));
    settle(&mut on.rt);
    assert_eq!((on.entry(), on.bar()), ("你好".into(), "你好".into()));
    on.press(&["Enter"]);
    assert_eq!((on.shown(&["A1"]), on.name()), (vec!["你好".into()], "A2".into()));
}

#[test]
fn a_press_elsewhere_keeps_what_an_input_method_still_holds() {
    let mut on = open(json!({}));
    on.write("a");
    on.rt.ime(Ime::Preedit("ni".into(), Some((2, 2)), Vec::new()));
    settle(&mut on.rt);
    on.click("B2");
    assert_eq!((on.shown(&["A1"]), on.name()), (vec!["ani".into()], "B2".into()));
}

#[test]
fn letters_with_accents_come_in_steps_from_vietnamese_keyboards() {
    let mut on = open(json!({}));
    on.write("to");
    // Such a program takes a letter back and writes another one.
    on.press(&["Backspace"]);
    on.write("ô");
    on.press(&["Shift+ArrowLeft"]);
    on.write("ộ");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["A1"]), ["tộ"]);
}

#[test]
fn cells_that_are_pressed_go_into_a_formula() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "B2": "3" }));
    on.click("D1");
    on.write("=");
    on.click("A1");
    assert_eq!((on.entry(), on.name()), ("=A1".into(), "D1".into()));
    on.write("+SUM(");
    on.drag_between("A1", "B2");
    assert_eq!(on.entry(), "=A1+SUM(A1:B2");
    // Shift stretches what was pointed at last.
    on.write(")*");
    on.click("A1");
    on.hold(SHIFT);
    on.click("A2");
    on.hold(Mods::NONE);
    assert_eq!(on.entry(), "=A1+SUM(A1:B2)*A1:A2");
    on.press(&["Backspace", "Backspace", "Backspace", "Enter"]);
    assert_eq!((on.shown(&["D1"]), on.cells()["D1"]["v"].clone()), (vec!["7".into()], json!("=A1+SUM(A1:B2)*A1")));
}

#[test]
fn whole_rows_and_columns_go_into_a_formula_by_their_names() {
    let mut on = open(json!({ "A1": "1", "A2": "2" }));
    on.click("D5");
    on.write("=SUM(");
    on.click("name-A");
    assert_eq!(on.entry(), "=SUM(A:A");
    on.click("number-2");
    assert_eq!(on.entry(), "=SUM(2:2");
}

#[test]
fn arrow_keys_point_at_cells_and_the_cells_are_outlined() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "A3": "3" }));
    on.press(&["ArrowDown", "ArrowDown", "ArrowDown"]);
    on.write("=SUM(");
    on.press(&["ArrowUp", "Mod+Shift+ArrowUp"]);
    assert_eq!(on.entry(), "=SUM(A1:A3");
    let ([left, top, ..], [x, y, width, height]) = (on.place("A1"), on.place("mark-0"));
    assert_eq!((x, y, width, height), (left, top, 104.0, 72.0));
    on.write(")");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["A4"]), ["6"]);
}

#[test]
fn f4_fixes_a_reference() {
    let mut on = open(json!({}));
    on.write("=B2");
    for expected in ["=$B$2", "=B$2", "=$B2", "=B2"] {
        on.press(&["F4"]);
        assert_eq!(on.entry(), expected);
    }
}

#[test]
fn typing_can_be_undone_letter_by_letter_before_it_is_kept() {
    let mut on = open(json!({ "A1": "old" }));
    on.press(&["F2"]);
    on.write("er");
    assert_eq!(on.entry(), "older");
    on.press(&["Mod+Z"]);
    assert_eq!(on.entry(), "old");
}

#[test]
fn a_button_leaves_the_caret_where_it_is() {
    let mut on = open(json!({}));
    on.write("ab");
    on.click("bold");
    on.write("c");
    on.press(&["Enter"]);
    assert_eq!(on.cells(), json!({ "A1": { "v": "abc", "bold": true } }));
}

#[test]
fn a_right_click_while_typing_is_about_the_text() {
    let mut on = open(json!({ "A1": "word" }));
    on.press(&["F2"]);
    on.right_click(&format!("cell-field-{}", on.id.number()));
    assert_eq!((on.menu().len(), on.entry()), (0, "word".into()), "the menu of the cells doesn't open");
}

#[test]
fn escape_and_then_tab_leave_the_sheet() {
    let mut on = open(json!({}));
    on.press(&["Tab"]);
    assert_eq!((on.name(), on.is_focused()), ("B1".into(), true));
    on.press(&["Escape"]);
    assert!(on.is_focused(), "arrow keys still work");
    on.press(&["Tab"]);
    assert_eq!((on.name(), on.is_focused()), ("B1".into(), false));
    assert!(on.part("other").unwrap().focused, "nothing else in the sheet comes after the cells");
    on.click("C3");
    on.press(&["Escape", "Shift+Tab"]);
    assert!(on.part("fill-4").unwrap().focused);
    on.press(&["Space"]);
    assert_eq!(on.cells(), json!({ "C3": { "fill": 4 } }));
}

#[test]
fn what_the_sheet_has_no_use_for_goes_on_to_the_app() {
    let mut on = open(json!({ "A1": "x" }));
    on.rt.state.the_mut::<Heard>().0.clear();
    on.press(&["Escape", "Alt+ArrowLeft", "Mod+K", "Mod+Shift+R", "F5"]);
    on.press(&["ArrowDown", "Mod+B", "Mod+Z", "Tab", "F2", "Escape"]);
    let heard = &on.rt.state.the::<Heard>().0;
    let expected = [Key::Escape, Key::Left, Key::Command('k'), Key::Command('r'), Key::Function(5)];
    assert_eq!(heard[..], expected);
}

#[test]
fn nothing_can_be_typed_into_a_sheet_that_is_only_for_reading() {
    let mut on = open_with(&sheet(json!({ "A1": "x" }), json!({})), true, (1000.0, 600.0));
    on.write("y");
    on.press(&["Delete", "F2", "Mod+B", "Mod+D"]);
    on.double_click("A1");
    on.write("z");
    assert_eq!((on.cells(), on.entry(), on.edits()), (json!({ "A1": { "v": "x" } }), String::new(), 0));
    on.click("words");
    on.write("z");
    assert_eq!(on.bar(), "x");
    on.click("A1");
    on.press(&["ArrowDown"]);
    assert_eq!(on.name(), "A2");
}
