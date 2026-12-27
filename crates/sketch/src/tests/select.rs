//! Selecting, moving, resizing and turning.

use serde_json::{Value, json};

use super::{Page, frame_of};

fn shape(id: &str, x: f64, y: f64, more: Value) -> Value {
    let mut one = json!({ "id": id, "type": "rectangle", "x": x, "y": y, "width": 100, "height": 100, "backgroundColor": "#a5d8ff" });
    more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
    one
}

/// Three squares, 500 by 100 in all: `a` begins at (350, 400) of the window, `b` at 550
/// and `c` at 750.
fn three(more: [Value; 3]) -> Page {
    let [a, b, c] = more;
    Page::new(json!({ "elements": [shape("a", 0.0, 0.0, a), shape("b", 200.0, 0.0, b), shape("c", 400.0, 0.0, c)] }))
}

fn plain() -> Page {
    three([json!({}), json!({}), json!({})])
}

fn place(page: &mut Page, id: &str) -> [f64; 4] {
    frame_of(page.elements().iter().find(|one| one["id"] == id).unwrap())
}

#[test]
fn a_click_selects_and_one_beside_lets_go() {
    let mut page = plain();
    page.click(400.0, 450.0);
    assert_eq!(page.picked(), ["a"]);
    page.click(600.0, 450.0);
    assert_eq!(page.picked(), ["b"]);
    page.click(500.0, 700.0);
    assert!(page.picked().is_empty());
    assert_eq!(page.sketch().edits(), 0);
}

#[test]
fn shift_selects_more_and_less() {
    let mut page = plain();
    page.click(400.0, 450.0);
    page.hold(true, false, false);
    page.click(600.0, 450.0);
    page.click(800.0, 450.0);
    assert_eq!(page.picked(), ["a", "b", "c"]);
    page.click(600.0, 450.0);
    assert_eq!(page.picked(), ["a", "c"]);
}

#[test]
fn a_box_selects_what_is_inside() {
    let mut page = plain();
    page.drag((320.0, 380.0), (700.0, 520.0));
    assert_eq!(page.picked(), ["a", "b"]);
    // Only half of the last one is in it.
    page.drag((530.0, 380.0), (800.0, 520.0));
    assert_eq!(page.picked(), ["b"]);
}

#[test]
fn everything_is_selected_and_let_go() {
    let mut page = three([json!({}), json!({}), json!({ "locked": true })]);
    page.key("Mod+A");
    assert_eq!(page.picked(), ["a", "b"]);
    page.key("Escape");
    assert!(page.picked().is_empty());
}

#[test]
fn elements_are_moved() {
    let mut page = plain();
    page.drag((400.0, 450.0), (430.0, 470.0));
    assert_eq!(place(&mut page, "a"), [30.0, 20.0, 100.0, 100.0]);
    page.hold(true, false, false);
    page.drag((430.0, 470.0), (480.0, 480.0));
    assert_eq!(place(&mut page, "a"), [80.0, 20.0, 100.0, 100.0], "Shift keeps to one direction");
    page.hold(false, false, false);
    page.key("Mod+Z");
    page.key("Mod+Z");
    assert_eq!(place(&mut page, "a"), [0.0, 0.0, 100.0, 100.0]);
    page.key("Mod+Shift+Z");
    assert_eq!(place(&mut page, "a"), [30.0, 20.0, 100.0, 100.0]);
}

#[test]
fn arrow_keys_move_in_one_step_to_undo() {
    let mut page = plain();
    page.click(400.0, 450.0);
    page.key("ArrowRight");
    page.key("ArrowRight");
    page.key("Shift+ArrowDown");
    assert_eq!(place(&mut page, "a"), [2.0, 5.0, 100.0, 100.0]);
    page.key("Mod+Z");
    assert_eq!(place(&mut page, "a"), [0.0, 0.0, 100.0, 100.0]);
}

#[test]
fn alt_drags_a_copy() {
    let mut page = plain();
    page.hold(false, false, true);
    page.drag((400.0, 450.0), (400.0, 650.0));
    let all = page.elements();
    assert_eq!(all.len(), 4);
    assert_eq!(frame_of(&all[0]), [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(frame_of(&all[3]), [0.0, 200.0, 100.0, 100.0]);
    assert_ne!((&all[3]["id"], &all[3]["seed"]), (&all[0]["id"], &all[0]["seed"]));
    assert_eq!(page.sketch().edits(), 1);
}

#[test]
fn a_corner_changes_the_size() {
    let mut page = plain();
    page.click(400.0, 450.0);
    // The handles are a little outside.
    page.drag((456.0, 506.0), (506.0, 526.0));
    assert_eq!(place(&mut page, "a"), [0.0, 0.0, 150.0, 120.0]);
    page.hold(true, false, false);
    page.drag((506.0, 526.0), (656.0, 540.0));
    let [x, y, w, h] = place(&mut page, "a");
    assert_eq!((x, y), (0.0, 0.0));
    assert!((w / h - 1.25).abs() < 0.01, "{w} {h}");
}

#[test]
fn several_get_another_size_together() {
    let mut page = plain();
    page.key("Mod+A");
    page.drag((856.0, 506.0), (606.0, 456.0));
    assert_eq!(place(&mut page, "a"), [0.0, 0.0, 50.0, 50.0]);
    assert_eq!(place(&mut page, "c"), [200.0, 0.0, 50.0, 50.0]);
}

#[test]
fn elements_are_turned() {
    let mut page = plain();
    page.click(400.0, 450.0);
    page.hold(true, false, false);
    // The handle for it is above the middle.
    page.drag((400.0, 378.0), (480.0, 450.0));
    let angle = page.elements()[0]["angle"].as_f64().unwrap();
    assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{angle}");
}

#[test]
fn a_locked_element_stays_where_it_is() {
    let mut page = three([json!({ "locked": true }), json!({}), json!({})]);
    page.drag((400.0, 450.0), (430.0, 470.0));
    assert_eq!(place(&mut page, "a"), [0.0, 0.0, 100.0, 100.0]);
    page.menu(400.0, 450.0);
    page.choose("Unlock");
    page.click(500.0, 700.0);
    page.drag((400.0, 450.0), (430.0, 470.0));
    assert_eq!(place(&mut page, "a"), [30.0, 20.0, 100.0, 100.0]);
    page.key("Mod+Shift+L");
    assert_eq!(page.elements()[0]["locked"], json!(true));
}

#[test]
fn groups_are_one_thing() {
    let mut page = plain();
    page.drag((320.0, 380.0), (700.0, 520.0));
    page.key("Mod+G");
    let all = page.elements();
    let group = |one: &Value| one["groupIds"].as_array().unwrap().clone();
    assert_eq!((group(&all[0]).len(), group(&all[0]) == group(&all[1])), (1, true));
    page.click(500.0, 700.0);
    page.click(400.0, 450.0);
    assert_eq!(page.picked(), ["a", "b"]);
    // A double click goes into it, Escape out of it again.
    page.double_click(600.0, 450.0);
    assert_eq!(page.picked(), ["b"]);
    page.key("Escape");
    assert_eq!(page.picked(), ["a", "b"]);
    page.key("Mod+Shift+G");
    assert!(page.elements().iter().all(|one| group(one).is_empty()));
}

#[test]
fn ctrl_selects_inside_a_group() {
    let group = json!({ "groupIds": ["g"] });
    let mut page = three([group.clone(), group, json!({})]);
    page.hold(false, true, false);
    page.click(600.0, 450.0);
    assert_eq!(page.picked(), ["b"]);
}

#[test]
fn elements_go_away_and_come_back() {
    let mut page = plain();
    page.click(400.0, 450.0);
    page.key("Delete");
    assert_eq!(page.elements().len(), 2);
    page.button("undo");
    assert_eq!((page.elements().len(), page.picked()), (3, vec!["a".to_owned()]));
    page.button("redo");
    assert_eq!(page.elements().len(), 2);
    assert_eq!(page.sketch().edits(), 3);
}

#[test]
fn copies_lie_beside() {
    let mut page = plain();
    page.click(400.0, 450.0);
    page.key("Mod+D");
    let all = page.elements();
    // Right above what it was made of.
    assert_eq!((all.len(), frame_of(&all[1])), (4, [10.0, 10.0, 100.0, 100.0]));
    assert_eq!(page.picked(), [all[1]["id"].as_str().unwrap()]);
}

#[test]
fn elements_go_up_and_down() {
    let mut page = plain();
    let order =
        |page: &mut Page| page.elements().iter().map(|one| one["id"].as_str().unwrap().to_owned()).collect::<String>();
    page.click(400.0, 450.0);
    page.key("Mod+]");
    assert_eq!(order(&mut page), "bac");
    page.button("Bring to front");
    assert_eq!(order(&mut page), "bca");
    page.button("Send backward");
    assert_eq!(order(&mut page), "bac");
    page.key("Mod+Shift+[");
    assert_eq!(order(&mut page), "abc");
    // The order is also in the names that the old version sorts by.
    let all = page.elements();
    let names: Vec<&str> = all.iter().map(|one| one["index"].as_str().unwrap()).collect();
    assert!(names.is_sorted(), "{names:?}");
}

#[test]
fn elements_are_aligned_and_distributed() {
    let mut page = three([json!({}), json!({ "y": 40 }), json!({ "x": 500, "y": 90 })]);
    page.key("Mod+A");
    page.button("Distribute horizontally");
    assert_eq!(place(&mut page, "b"), [250.0, 40.0, 100.0, 100.0]);
    page.button("Align top");
    assert_eq!(place(&mut page, "c"), [500.0, 0.0, 100.0, 100.0]);
    page.key("Mod+Shift+ArrowLeft");
    assert_eq!(place(&mut page, "b"), [0.0, 0.0, 100.0, 100.0]);
}

#[test]
fn elements_are_mirrored() {
    let mut page = plain();
    page.drag((320.0, 380.0), (700.0, 520.0));
    page.key("Shift+H");
    assert_eq!((place(&mut page, "a")[0], place(&mut page, "b")[0]), (200.0, 0.0));
    page.menu(400.0, 450.0);
    page.choose("Arrange");
    page.choose("Flip horizontally");
    assert_eq!((place(&mut page, "a")[0], place(&mut page, "b")[0]), (0.0, 200.0));
}

#[test]
fn everything_is_unlocked_at_once() {
    let locked = json!({ "locked": true });
    let mut page = three([locked.clone(), locked, json!({})]);
    page.menu(500.0, 700.0);
    page.choose("Unlock everything");
    assert!(page.elements().iter().all(|one| one["locked"] == json!(false)));
    assert_eq!(page.picked(), ["a", "b"]);
}

#[test]
fn elements_are_turned_upside_down() {
    let mut page = three([json!({}), json!({ "y": 150 }), json!({})]);
    page.drag((320.0, 300.0), (700.0, 640.0));
    page.key("Shift+V");
    assert_eq!((place(&mut page, "a")[1], place(&mut page, "b")[1]), (150.0, 0.0));
}
