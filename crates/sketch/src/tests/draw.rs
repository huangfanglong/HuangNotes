//! Every tool draws what it is for.

use huangnotes_base::testing;
use serde_json::{Value, json};

use super::{Page, frame_of};

/// The middle of the canvas is the middle of an empty sketch.
fn drawn(tool: &str, from: (f64, f64), to: (f64, f64)) -> (Page, Value) {
    let mut page = Page::empty();
    page.key(tool);
    page.drag(from, to);
    let one = page.elements().pop().unwrap_or_default();
    (page, one)
}

#[test]
fn shapes_are_drawn_by_dragging() {
    for (tool, kind) in [("R", "rectangle"), ("2", "rectangle"), ("D", "diamond"), ("O", "ellipse")] {
        let (mut page, one) = drawn(tool, (400.0, 300.0), (620.0, 420.0));
        assert_eq!((&one["type"], frame_of(&one)), (&json!(kind), [400.0, 300.0, 220.0, 120.0]));
        // It is selected, and the next press selects as well.
        assert_eq!(page.picked().len(), 1);
        assert!(page.has("panel"));
        assert_eq!(page.sketch().tool.name(), "Select");
        assert_eq!(page.sketch().edits(), 1);
    }
}

#[test]
fn a_shape_can_be_drawn_backwards_square_and_from_its_middle() {
    let (_, one) = drawn("R", (620.0, 420.0), (400.0, 300.0));
    assert_eq!(frame_of(&one), [400.0, 300.0, 220.0, 120.0]);
    let mut page = Page::empty();
    page.key("R");
    page.press(400.0, 300.0);
    page.go(500.0, 340.0);
    page.hold(true, false, false);
    page.go(500.0, 340.0);
    assert_eq!(frame_of(&page.elements()[0]), [400.0, 300.0, 100.0, 100.0]);
    page.hold(false, false, true);
    page.go(500.0, 340.0);
    page.release(500.0, 340.0);
    assert_eq!(frame_of(&page.elements()[0]), [300.0, 260.0, 200.0, 80.0]);
}

#[test]
fn a_click_draws_nothing() {
    let mut page = Page::empty();
    page.key("R");
    page.click(400.0, 300.0);
    assert!(page.elements().is_empty());
    assert_eq!(page.sketch().edits(), 0);
}

#[test]
fn escape_takes_back_what_is_being_drawn() {
    let mut page = Page::empty();
    page.key("O");
    page.press(400.0, 300.0);
    page.go(500.0, 400.0);
    page.key("Escape");
    page.release(520.0, 420.0);
    assert!(page.elements().is_empty());
}

#[test]
fn the_tool_can_be_kept() {
    let mut page = Page::empty();
    page.button("stay");
    page.key("R");
    page.drag((400.0, 300.0), (450.0, 350.0));
    page.drag((500.0, 300.0), (550.0, 350.0));
    assert_eq!(page.elements().len(), 2);
    page.key("Q");
    page.drag((600.0, 300.0), (650.0, 350.0));
    page.drag((700.0, 300.0), (750.0, 350.0));
    assert_eq!(page.elements().len(), 3);
}

#[test]
fn a_line_is_dragged_or_made_point_by_point() {
    let (_, one) = drawn("L", (400.0, 300.0), (600.0, 350.0));
    assert_eq!((&one["type"], &one["points"]), (&json!("line"), &json!([[0, 0], [200, 50]])));
    let mut page = Page::empty();
    page.key("L");
    for (x, y) in [(400.0, 300.0), (500.0, 300.0), (500.0, 400.0)] {
        page.click(x, y);
    }
    page.key("Escape");
    let all = page.elements();
    assert_eq!((all.len(), &all[0]["points"]), (1, &json!([[0, 0], [100, 0], [100, 100]])));
    assert_eq!(page.sketch().edits(), 1);
    // A double click ends it as well, and doesn't begin a text.
    page.key("L");
    page.click(700.0, 300.0);
    page.go(800.0, 300.0);
    page.double_click(800.0, 300.0);
    let all = page.elements();
    assert_eq!((all.len(), &all[1]["points"]), (2, &json!([[0, 0], [100, 0]])));
    assert!(page.sketch().writing.is_none() && page.sketch().multi.is_none());
}

#[test]
fn a_line_that_comes_back_to_its_start_is_closed() {
    let mut page = Page::empty();
    page.key("6");
    for (x, y) in [(400.0, 300.0), (500.0, 300.0), (500.0, 400.0)] {
        page.click(x, y);
    }
    page.go(402.0, 302.0);
    page.click(402.0, 302.0);
    let all = page.elements();
    assert_eq!(all[0]["points"], json!([[0, 0], [100, 0], [100, 100], [0, 0]]));
}

#[test]
fn an_arrow_has_a_head_and_goes_round_or_with_corners() {
    let (mut page, one) = drawn("A", (400.0, 300.0), (600.0, 350.0));
    assert_eq!(
        (&one["type"], &one["endArrowhead"], &one["startArrowhead"]),
        (&json!("arrow"), &json!("arrow"), &Value::Null)
    );
    assert_eq!((&one["roundness"], &one["elbowed"]), (&json!({ "type": 2 }), &json!(false)));
    // The same key once more changes how the next one goes.
    page.key("A");
    page.key("A");
    page.drag((400.0, 500.0), (600.0, 650.0));
    let elbow = page.elements().pop().unwrap();
    assert_eq!((&elbow["elbowed"], &elbow["roundness"]), (&json!(true), &Value::Null));
    assert_eq!(elbow["points"].as_array().unwrap().len(), 4, "{elbow}");
}

#[test]
fn a_hand_draws_freely() {
    let mut page = Page::empty();
    page.key("P");
    page.press(400.0, 300.0);
    for step in 1..20 {
        page.go(400.0 + f64::from(step) * 6.0, 300.0 + f64::from(step % 5) * 4.0);
    }
    page.release(520.0, 300.0);
    let one = page.elements().pop().unwrap();
    assert_eq!((&one["type"], &one["simulatePressure"]), (&json!("freedraw"), &json!(true)));
    assert_eq!(one["points"].as_array().unwrap().len(), 21);
    // The pen stays in the hand.
    page.click(600.0, 300.0);
    assert_eq!(page.elements().len(), 2);
}

#[test]
fn the_eraser_takes_what_it_touches() {
    let shapes = json!([
        { "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100, "backgroundColor": "#ffc9c9" },
        { "id": "b", "type": "rectangle", "x": 200, "y": 0, "width": 100, "height": 100, "backgroundColor": "#ffc9c9" },
        { "id": "c", "type": "rectangle", "x": 400, "y": 0, "width": 100, "height": 100, "backgroundColor": "#ffc9c9" },
    ]);
    // The whole is 500 wide, so it begins at 350.
    let mut page = Page::new(json!({ "elements": shapes }));
    page.key("E");
    page.press(400.0, 450.0);
    page.go(600.0, 450.0);
    page.release(600.0, 450.0);
    let left: Vec<Value> = page.elements().iter().map(|one| one["id"].clone()).collect();
    assert_eq!(left, ["c"]);
    page.key("Mod+Z");
    assert_eq!(page.elements().len(), 3);
}

#[test]
fn what_the_eraser_touched_stays_with_alt() {
    let shape = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100, "backgroundColor": "#ffc9c9" });
    let mut page = Page::new(json!({ "elements": [shape] }));
    page.key("0");
    page.press(600.0, 450.0);
    page.hold(false, false, true);
    page.go(604.0, 452.0);
    page.release(604.0, 452.0);
    assert_eq!(page.elements().len(), 1);
}

#[test]
fn the_laser_pointer_leaves_nothing_behind() {
    let mut page = Page::empty();
    page.key("K");
    page.press(400.0, 300.0);
    page.go(500.0, 320.0);
    assert!(!page.sketch().ui.trail.is_empty());
    page.release(600.0, 300.0);
    assert!(page.elements().is_empty());
    testing::wait(&mut page.rt, 1.5);
    assert!(page.sketch().ui.trail.is_empty(), "it fades");
    assert_eq!(page.sketch().edits(), 0);
}

#[test]
fn all_fields_of_the_old_version_are_there() {
    let (_, one) = drawn("R", (400.0, 300.0), (620.0, 420.0));
    let mut names: Vec<&str> = one.as_object().unwrap().keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "angle",
            "backgroundColor",
            "boundElements",
            "fillStyle",
            "frameId",
            "groupIds",
            "height",
            "id",
            "index",
            "isDeleted",
            "link",
            "locked",
            "opacity",
            "roughness",
            "roundness",
            "seed",
            "strokeColor",
            "strokeStyle",
            "strokeWidth",
            "type",
            "updated",
            "version",
            "versionNonce",
            "width",
            "x",
            "y"
        ]
    );
}

#[test]
fn a_pen_draws_as_hard_as_it_is_pressed() {
    use crate::gesture::{Keys, Pointer};
    use crate::math::pt;
    let mut page = Page::empty();
    page.key("P");
    let keys = Keys::default();
    page.sketch().press(pt(0.0, 0.0), keys, Pointer::Pen(0.3));
    page.sketch().pull(pt(10.0, 0.0), keys, Pointer::Pen(0.6));
    page.sketch().release(pt(20.0, 5.0), keys, Pointer::Pen(0.2));
    let one = page.elements().remove(0);
    assert_eq!((&one["pressures"], &one["simulatePressure"]), (&json!([0.3, 0.6, 0.2]), &json!(false)));
    assert_eq!(one["points"], json!([[0, 0], [10, 0], [20, 5]]));
}
