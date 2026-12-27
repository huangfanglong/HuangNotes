//! Moving about, selecting and scrolling, with keys, pointer, wheel and finger.

mod common;

use common::{CTRL, SHIFT, Screen, open, open_with, sheet};
use huangnotes_base::testing::{settle, wait};
use rune::{Cursor, Key, KeyEvent, Mods, TouchPhase};
use serde_json::{Value, json};

fn data() -> Value {
    json!({ "A1": "a", "B1": "b", "A2": "c", "A3": "d", "A6": "e", "C6": "f" })
}

fn large(more: Value) -> Screen {
    let mut content = json!({ "rows": 5000, "columns": 60 });
    content.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    open_with(&sheet(data(), content), false, (1000.0, 600.0))
}

/// The left upper corner of a cell in the window onto the grid.
fn within(on: &Screen, cell: &str) -> (f32, f32) {
    let ([x, y, ..], [left, top, ..]) = (on.place(cell), on.place(&format!("cells-{}", on.id.number())));
    (x - left, y - top)
}

#[test]
fn arrows_go_to_edges_and_ends() {
    let mut on = open(data());
    let steps: [(&[&str], &str); 8] = [
        (&["ArrowDown", "ArrowRight"], "B2"),
        (&["Mod+Home"], "A1"),
        (&["Mod+ArrowDown"], "A3"),
        (&["Mod+ArrowDown"], "A6"),
        (&["End"], "C6"),
        (&["Home"], "A6"),
        (&["Mod+End"], "C6"),
        (&["Mod+Home", "Mod+Shift+ArrowDown", "Shift+ArrowRight"], "A1:B3"),
    ];
    for (keys, name) in steps {
        on.press(keys);
        assert_eq!(on.name(), name, "after {keys:?}");
    }
    // Alt with an arrow belongs to the app.
    on.press(&["Mod+Home", "Alt+ArrowRight"]);
    assert_eq!(on.name(), "A1");
}

#[test]
fn a_page_is_what_fits_the_window() {
    let mut on = large(json!({}));
    let fits = |on: &Screen| ((on.place(&format!("cells-{}", on.id.number()))[3] - 24.0) / 24.0).floor() as i32 - 1;
    let rows = fits(&on);
    on.press(&["PageDown"]);
    assert_eq!(on.name(), format!("A{}", 1 + rows));
    on.press(&["PageDown", "PageUp", "Shift+PageDown"]);
    assert_eq!(on.name(), format!("A{}:A{}", 1 + rows, 1 + 2 * rows));
    on.press(&["Mod+Home", "Alt+PageDown"]);
    assert_eq!(on.name(), "I1");
    on.press(&["Alt+PageUp"]);
    assert_eq!(on.name(), "A1");
}

#[test]
fn the_grid_follows_the_selected_cell() {
    let mut on = large(json!({}));
    on.press(&["Mod+ArrowDown", "Mod+ArrowDown", "Mod+ArrowDown"]);
    assert_eq!(on.name(), "A5000");
    let bottom = on.place(&format!("cells-{}", on.id.number()))[3];
    assert_eq!(within(&on, "A5000").1, bottom - 24.0);
    assert!(!on.has("A1"), "rows out of view aren't drawn");
    on.press(&["Mod+Home"]);
    assert_eq!(within(&on, "A1").1, 24.0);
    on.press(&["ArrowRight"; 12]);
    let ((left, _), [_, _, width, _]) = (within(&on, "M1"), on.place(&format!("cells-{}", on.id.number())));
    assert_eq!(left, width - 104.0);
}

#[test]
fn typing_goes_back_to_a_cell_out_of_view() {
    let mut on = large(json!({}));
    let (x, y) = on.middle("D5");
    for _ in 0..12 {
        on.rt.wheel(x, y, -300.0);
        wait(&mut on.rt, 0.5);
    }
    assert!(!on.has("A1"));
    on.write("x");
    assert!(on.has("A1") && on.entry() == "x");
}

#[test]
fn a_wheel_scrolls_and_names_stay() {
    let mut on = large(json!({}));
    let (x, y) = on.middle("D5");
    let names = on.place("name-B");
    on.rt.wheel(x, y, -240.0);
    wait(&mut on.rt, 1.0);
    let (_, top) = within(&on, "A20");
    assert!(top < 24.0 + 19.0 * 24.0, "{top}");
    assert_eq!(on.place("name-B"), names);
    assert_eq!(on.name(), "A1", "scrolling selects nothing");
    let numbers = on.place("number-20")[0];
    on.rt.wheel_xy(x, y, -400.0, 0.0);
    wait(&mut on.rt, 1.0);
    assert_eq!(on.place("number-20")[0], numbers);
    assert!(on.place("name-F")[0] < names[0] + 4.0 * 104.0);
}

#[test]
fn frozen_rows_and_columns_stay_in_view() {
    let mut on = large(json!({ "frozenRows": 2, "frozenColumns": 1 }));
    let before = [on.place("A1"), on.place("B1"), on.place("A12")];
    let (x, y) = on.middle("D8");
    on.rt.wheel_xy(x, y, -208.0, 0.0);
    wait(&mut on.rt, 1.0);
    on.rt.wheel(x, y, -240.0);
    wait(&mut on.rt, 1.0);
    let after = [on.place("A1"), on.place("B1"), on.place("A12")];
    assert_eq!(after[0], before[0], "both ways");
    assert!(after[1][1] == before[1][1] && after[1][0] < before[1][0], "a frozen row goes sideways only");
    assert!(after[2][0] == before[2][0] && after[2][1] < before[2][1], "a frozen column goes down only");
    // A press on frozen cells means them and not what lies below.
    on.click("A2");
    assert_eq!(on.name(), "A2");
    on.press(&["ArrowDown"]);
    assert_eq!(on.name(), "A3");
    let ([_, y, ..], [_, frozen, _, height]) = (on.place("A3"), on.place("A2"));
    assert_eq!(y, frozen + height, "it comes into view below them");
}

#[test]
fn a_press_selects_and_a_drag_goes_on() {
    let mut on = open(data());
    on.click("B2");
    assert_eq!(on.name(), "B2");
    on.drag_between("B2", "D5");
    assert_eq!(on.name(), "B2:D5");
    on.hold(SHIFT);
    on.click("C3");
    on.hold(Mods::NONE);
    assert_eq!(on.name(), "B2:C3");
    // Typing goes to the first cell.
    on.write("x");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["B2"]), ["x"]);
}

#[test]
fn names_select_whole_rows_and_columns_and_the_corner_everything() {
    let mut on = open(data());
    on.click("name-B");
    assert_eq!(on.name(), "B:B");
    on.drag_between("name-B", "name-D");
    assert_eq!(on.name(), "B:D");
    on.click("number-3");
    assert_eq!(on.name(), "3:3");
    on.hold(SHIFT);
    on.click("number-5");
    on.hold(Mods::NONE);
    assert_eq!(on.name(), "3:5");
    let [x, y, ..] = on.place(&format!("cells-{}", on.id.number()));
    on.click_at((x + 10.0, y + 10.0));
    assert_eq!(on.name(), "All");
}

#[test]
fn keys_select_the_block_of_data_rows_columns_and_everything() {
    let mut on = open(data());
    on.press(&["Mod+A"]);
    assert_eq!(on.name(), "A1:B3");
    on.press(&["Mod+A"]);
    assert_eq!(on.name(), "All");
    on.press(&["ArrowDown", "Shift+Space"]);
    assert_eq!(on.name(), "2:2");
    on.press(&["ArrowRight", "Mod+Space"]);
    assert_eq!(on.name(), "B:B");
}

#[test]
fn a_drag_beyond_the_edge_scrolls_on() {
    let mut on = large(json!({}));
    let [x, y, _, height] = on.place(&format!("cells-{}", on.id.number()));
    let from = on.middle("B3");
    on.down(from);
    on.move_to((x + 200.0, y + height + 60.0));
    wait(&mut on.rt, 1.0);
    let last = on.name();
    let row: i32 = last.rsplit('B').next().unwrap().parse().unwrap();
    assert!(last.starts_with("B3:") && row > 40, "{last}");
    on.up((x + 200.0, y + height + 60.0));
    wait(&mut on.rt, 0.5);
    assert_eq!(on.name(), last, "and stops when it is let go");
}

#[test]
fn the_name_box_goes_to_cells() {
    let mut on = large(json!({}));
    let name = format!("name-{}", on.id.number());
    on.click(&name);
    on.write("d4000");
    on.press(&["Enter"]);
    assert_eq!((on.name(), on.is_focused()), ("D4000".into(), true));
    let (_, top) = within(&on, "D4000");
    assert!(top > 0.0);
    on.click(&name);
    on.write("B:C");
    on.press(&["Enter"]);
    assert_eq!(on.name(), "B:C");
    // What isn't a name stays there, to be written over.
    on.click(&name);
    on.write("nowhere");
    on.press(&["Enter"]);
    on.write("b2:c4");
    on.press(&["Enter"]);
    assert_eq!(on.name(), "B2:C4");
    on.click(&name);
    on.write("zz");
    on.press(&["Escape"]);
    assert_eq!((on.name(), on.is_focused()), ("B2:C4".into(), true));
    on.click(&name);
    on.write("zz");
    on.click("other");
    assert_eq!(on.name(), "B2:C4");
}

#[test]
fn a_name_beyond_the_end_makes_more_of_the_sheet() {
    let mut on = open(json!({}));
    on.click(&format!("name-{}", on.id.number()));
    on.write("AZ900");
    on.press(&["Enter"]);
    assert_eq!(on.name(), "AZ900");
    assert!(on.has("AZ900"));
    // Only what is written there is stored.
    assert_eq!((on.content()["rows"].clone(), on.edits()), (json!(200), 0));
    on.write("x");
    on.press(&["Enter"]);
    assert_eq!((on.content()["rows"].clone(), on.content()["columns"].clone()), (json!(900), json!(52)));
}

#[test]
fn the_sheet_grows_while_it_is_scrolled() {
    let mut on = open(json!({}));
    let (x, y) = on.middle("D5");
    for _ in 0..30 {
        on.rt.wheel(x, y, -600.0);
        wait(&mut on.rt, 0.4);
    }
    let [_, top, _, height] = on.place("canvas");
    assert!(top < -10_000.0 && height + top > 1000.0, "{top} of {height}");
    assert!(on.has("number-750"));
    assert_eq!(on.edits(), 0);
}

#[test]
fn scroll_bars_are_dragged_and_pressed() {
    let mut on = large(json!({}));
    let thumb = |on: &Screen, bar: &str| {
        let all = on.rt.elements();
        let bar = all.iter().find(|part| part.key.as_deref() == Some(bar)).unwrap();
        let thumb = all.iter().find(|part| part.key.as_deref() == Some("thumb") && part.path.starts_with(&bar.path));
        thumb.unwrap().rect
    };
    let [x, y, width, height] = thumb(&on, "scroll-y");
    assert_eq!((width, height), (12.0, 24.0));
    let from = (x + 6.0, y + 12.0);
    let [_, _, _, room] = on.place(&format!("cells-{}", on.id.number()));
    on.drag(from, (from.0, from.1 + (room - 24.0) / 2.0));
    assert!(on.has("number-2500"), "half way");
    let bar = on.place("scroll-x");
    on.click_at((bar[0] + bar[2] - 4.0, bar[1] + 6.0));
    settle(&mut on.rt);
    assert!(on.place("name-I")[0] < on.place("number-2500")[0] + 42.0 + 104.0, "a page to the right");
}

#[test]
fn a_finger_scrolls_and_a_tap_selects() {
    let mut on = large(json!({}));
    let (x, y) = on.middle("C8");
    let touch = |on: &mut Screen, phase, x: f32, y: f32, time: f64| {
        on.rt.touch(1, phase, x, y, time);
        on.rt.frame(1.0 / 60.0);
    };
    touch(&mut on, TouchPhase::Started, x, y, 0.0);
    touch(&mut on, TouchPhase::Ended, x, y, 0.05);
    settle(&mut on.rt);
    assert_eq!(on.name(), "C8");
    let place = |on: &Screen| (on.place("D9")[0], on.place("D9")[1]);
    let before = place(&on);
    for (from, to) in [((x, y), (x, y - 120.0)), ((x, y), (x - 120.0, y))] {
        wait(&mut on.rt, 1.0);
        touch(&mut on, TouchPhase::Started, from.0, from.1, 0.0);
        for step in 1..=6 {
            let part = step as f32 / 6.0;
            let at = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
            touch(&mut on, TouchPhase::Moved, at.0, at.1, f64::from(step) * 0.05);
        }
        // Held still, so that nothing runs on.
        for step in 0..10 {
            touch(&mut on, TouchPhase::Moved, to.0, to.1, 0.3 + f64::from(step) * 0.05);
        }
        touch(&mut on, TouchPhase::Ended, to.0, to.1, 0.9);
    }
    wait(&mut on.rt, 1.0);
    let after = place(&on);
    assert!(
        (before.0 - after.0 - 120.0).abs() < 12.0 && (before.1 - after.1 - 120.0).abs() < 12.0,
        "{before:?} {after:?}"
    );
    assert_eq!(on.name(), "C8", "a finger that moves selects nothing");
}

#[test]
fn the_pointer_shows_what_it_would_do() {
    let mut on = open(data());
    let over = |on: &mut Screen, at: (f32, f32)| {
        on.move_to(at);
        on.rt.cursor()
    };
    let (cell, name, number, edge, handle) =
        (on.middle("C4"), on.middle("name-B"), on.middle("number-4"), on.middle("edge-B"), on.middle("handle"));
    assert_eq!(over(&mut on, cell), Cursor::Cell);
    assert_eq!(over(&mut on, name), Cursor::Default);
    assert_eq!(over(&mut on, number), Cursor::Default);
    assert_eq!(over(&mut on, edge), Cursor::ResizeColumn);
    assert_eq!(over(&mut on, handle), Cursor::Crosshair);
    on.press(&["F2"]);
    let field = on.middle(&format!("cell-field-{}", on.id.number()));
    assert_eq!(over(&mut on, field), Cursor::Text);
}

#[test]
fn escape_during_a_drag_stops_it() {
    let mut on = open(data());
    let (from, to) = (on.middle("B2"), on.middle("C4"));
    on.down(from);
    on.move_to(to);
    on.key(KeyEvent { key: Key::Escape, mods: Mods::NONE });
    on.move_to(on.middle("E9"));
    on.up(on.middle("E9"));
    assert_eq!(on.name(), "B2:C4");
    // With Ctrl it is still a selection.
    on.hold(CTRL);
    on.click("D4");
    on.hold(Mods::NONE);
    assert_eq!(on.name(), "D4");
}

#[test]
fn a_sheet_that_comes_back_on_screen_is_where_it_was() {
    let mut on = large(json!({}));
    on.click(&format!("name-{}", on.id.number()));
    on.write("AB2000");
    on.press(&["Enter"]);
    let before = on.place("AB2000");
    on.rt.update(|w, _| w.set(common::Hidden(true)));
    settle(&mut on.rt);
    assert!(!on.has("AB2000"));
    on.rt.update(|w, _| w.set(common::Hidden(false)));
    settle(&mut on.rt);
    assert_eq!((on.name(), on.place("AB2000")), ("AB2000".into(), before));
}

#[test]
fn a_sheet_that_moves_to_another_part_of_the_window_is_where_it_was() {
    let mut on = large(json!({}));
    on.click(&format!("name-{}", on.id.number()));
    on.write("AB2000");
    on.press(&["Enter"]);
    on.write("typed");
    let before = on.place("AB2000");
    on.rt.update(|w, _| w.set(common::Pane("right")));
    settle(&mut on.rt);
    assert_eq!((on.place("AB2000"), on.cells()["AB2000"]["v"].clone()), (before, json!("typed")));
    let (x, y) = on.middle("AB2000");
    on.rt.wheel(x, y, -48.0);
    wait(&mut on.rt, 1.0);
    let after = on.place("AB2000");
    assert!((before[1] - 60.0..before[1] - 30.0).contains(&after[1]), "{before:?} {after:?}");
    on.rt.wheel(x, y, -48.0);
    wait(&mut on.rt, 1.0);
    assert!(on.place("AB2000")[1] < after[1] - 30.0);
}
