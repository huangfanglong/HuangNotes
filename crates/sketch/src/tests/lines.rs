//! Points of lines, and arrows that hold on to shapes.

use serde_json::{Value, json};

use super::{Page, frame_of};

fn shape(id: &str, x: f64, y: f64, bound: &[&str]) -> Value {
    let bound: Vec<Value> = bound.iter().map(|id| json!({ "id": id, "type": "arrow" })).collect();
    json!({ "id": id, "type": "rectangle", "x": x, "y": y, "width": 100, "height": 100, "backgroundColor": "#a5d8ff", "boundElements": bound })
}

/// Two squares, 300 apart, and what is between them. `a` begins at (400, 400).
fn two(more: &[Value]) -> Page {
    let mut all = vec![shape("a", 0.0, 0.0, &[]), shape("b", 300.0, 0.0, &[])];
    all.extend(more.iter().cloned());
    Page::new(json!({ "elements": all }))
}

fn arrow(page: &mut Page) -> Value {
    page.elements().into_iter().find(|one| one["type"] == "arrow").unwrap()
}

fn one(page: &mut Page, id: &str) -> Value {
    page.elements().into_iter().find(|one| one["id"] == id).unwrap()
}

/// Its last point, in the sketch.
fn end(arrow: &Value) -> (f64, f64) {
    let last = arrow["points"].as_array().unwrap().last().unwrap().clone();
    let at = |name: &str, n: usize| arrow[name].as_f64().unwrap() + last[n].as_f64().unwrap();
    (at("x", 0), at("y", 1))
}

#[test]
fn an_arrow_holds_on_to_the_shapes_that_it_leads_to() {
    let mut page = two(&[]);
    page.key("A");
    page.drag((505.0, 450.0), (695.0, 450.0));
    let own = arrow(&mut page);
    assert_eq!((&own["startBinding"]["elementId"], &own["endBinding"]["elementId"]), (&json!("a"), &json!("b")));
    assert_eq!(one(&mut page, "b")["boundElements"], json!([{ "id": own["id"], "type": "arrow" }]));
    // It goes along with the shape, and keeps a little away from it.
    page.key("Escape");
    page.drag((750.0, 450.0), (750.0, 650.0));
    let own = arrow(&mut page);
    let (x, y) = end(&own);
    assert!(y > 120.0 && y < 300.0 && x < 400.0, "{x} {y}");
    assert_eq!(page.sketch().edits(), 2);
    page.key("Mod+Z");
    assert!((end(&arrow(&mut page)).1 - 50.0).abs() < 8.0);
}

#[test]
fn an_arrow_drawn_with_ctrl_holds_on_to_nothing() {
    let mut page = two(&[]);
    page.key("A");
    page.hold(false, true, false);
    page.drag((505.0, 450.0), (695.0, 450.0));
    let own = arrow(&mut page);
    assert_eq!((&own["startBinding"], &own["endBinding"]), (&Value::Null, &Value::Null));
}

#[test]
fn an_arrow_is_let_go_by_a_shape_that_is_deleted() {
    let mut page = two(&[]);
    page.key("A");
    page.drag((505.0, 450.0), (695.0, 450.0));
    page.key("Escape");
    page.click(750.0, 450.0);
    page.key("Delete");
    let own = arrow(&mut page);
    assert_eq!((&own["startBinding"]["elementId"], &own["endBinding"]), (&json!("a"), &Value::Null));
    page.key("Mod+Z");
    assert_eq!(arrow(&mut page)["endBinding"]["elementId"], json!("b"));
}

#[test]
fn an_arrow_with_corners_finds_its_way() {
    let mut page = two(&[]);
    page.key("A");
    page.key("A");
    page.drag((505.0, 450.0), (695.0, 450.0));
    page.key("Escape");
    page.drag((750.0, 450.0), (750.0, 700.0));
    let own = arrow(&mut page);
    let points: Vec<[f64; 2]> = serde_json::from_value(own["points"].clone()).unwrap();
    assert!(points.len() >= 3, "{points:?}");
    for pair in points.windows(2) {
        let level = (pair[0][0] - pair[1][0]).abs() < 0.01 || (pair[0][1] - pair[1][1]).abs() < 0.01;
        assert!(level, "{points:?}");
    }
    // Its middle piece can be moved, and stays there.
    page.click(950.0, 200.0);
    let middle = (0..points.len() - 1)
        .map(|at| [(points[at][0] + points[at + 1][0]) / 2.0, (points[at][1] + points[at + 1][1]) / 2.0])
        .nth(points.len() / 2 - 1)
        .unwrap();
    let at = (own["x"].as_f64().unwrap() + middle[0], own["y"].as_f64().unwrap() + middle[1]);
    page.pointer(&[at]);
    page.pointer(&[at, (at.0 + 20.0, at.1 + 20.0), (at.0 + 40.0, at.1 + 40.0)]);
    let moved = arrow(&mut page);
    assert!(moved["fixedSegments"].as_array().is_some_and(|all| all.len() == 1), "{moved}");
}

fn line() -> Page {
    let line = json!({ "id": "l", "type": "line", "x": 0, "y": 0, "points": [[0, 0], [200, 0], [200, 200]], "strokeWidth": 2 });
    Page::new(json!({ "elements": [line] }))
}

fn points(page: &mut Page) -> Value {
    page.elements()[0]["points"].clone()
}

#[test]
fn points_of_a_line_are_moved() {
    // It begins at (500, 350).
    let mut page = line();
    page.click(600.0, 350.0);
    page.drag((700.0, 350.0), (740.0, 330.0));
    assert_eq!(points(&mut page), json!([[0, 0], [240, -20], [200, 200]]));
    // The first one stays the beginning.
    page.drag((500.0, 350.0), (480.0, 340.0));
    let all = page.elements();
    assert_eq!((&all[0]["x"], &all[0]["points"]), (&json!(-20), &json!([[0, 0], [260, -10], [220, 210]])));
}

#[test]
fn a_line_gets_a_point_in_its_middle() {
    let mut page = Page::empty();
    page.key("L");
    page.drag((400.0, 300.0), (600.0, 300.0));
    page.drag((500.0, 300.0), (510.0, 250.0));
    assert_eq!(points(&mut page), json!([[0, 0], [110, -50], [200, 0]]));
    // One with more points has to be open for that.
    page.drag((455.0, 275.0), (455.0, 285.0));
    assert_eq!(points(&mut page).as_array().unwrap().len(), 3);
    page.key("Mod+Enter");
    let (x, y) = page.at(455.0, 285.0);
    page.drag((x, y), (x, y + 60.0));
    assert_eq!(points(&mut page).as_array().unwrap().len(), 4);
}

#[test]
fn an_open_line_gets_and_loses_points() {
    let mut page = line();
    page.click(600.0, 350.0);
    page.key("Mod+Enter");
    assert!(page.sketch().line.as_ref().unwrap().open);
    page.click(700.0, 350.0);
    page.key("Mod+D");
    assert_eq!(points(&mut page).as_array().unwrap().len(), 4);
    page.key("Delete");
    assert_eq!(points(&mut page).as_array().unwrap().len(), 3);
    // With Alt the line goes on to where the pointer is pressed.
    page.hold(false, false, true);
    page.pointer(&[(300.0, 250.0)]);
    page.hold(false, false, false);
    page.key("Escape");
    page.key("Escape");
    let all: Vec<[f64; 2]> = serde_json::from_value(points(&mut page)).unwrap();
    assert_eq!(all[..3], [[0.0, 0.0], [200.0, 0.0], [200.0, 200.0]]);
    assert!((all[3][0] - 300.0).abs() < 0.01 && (all[3][1] - 250.0).abs() < 0.01 && all.len() == 4, "{all:?}");
    assert!(page.sketch().line.as_ref().is_none_or(|line| !line.open));
}

#[test]
fn a_line_of_two_points_is_turned_and_sized_by_its_ends() {
    let mut page = Page::empty();
    page.key("L");
    page.drag((400.0, 300.0), (600.0, 300.0));
    page.drag((600.0, 300.0), (600.0, 500.0));
    assert_eq!(points(&mut page), json!([[0, 0], [200, 200]]));
    assert_eq!(frame_of(&page.elements()[0]), [400.0, 300.0, 200.0, 200.0]);
}

#[test]
fn a_chart_grows_by_the_keyboard() {
    let mut page = Page::new(json!({ "elements": [shape("a", 0.0, 0.0, &[])] }));
    page.click(600.0, 450.0);
    page.hold(false, true, false);
    page.key("Mod+ArrowRight");
    page.hold(false, false, false);
    let all = page.elements();
    assert_eq!(
        all.iter().map(|one| one["type"].as_str().unwrap()).collect::<Vec<_>>(),
        ["rectangle", "rectangle", "arrow"],
        "{all:?}"
    );
    let new = frame_of(all.iter().find(|one| one["type"] == "rectangle" && one["id"] != "a").unwrap());
    assert_eq!(new, [200.0, 0.0, 100.0, 100.0]);
    let own = arrow(&mut page);
    assert_eq!((&own["startBinding"]["elementId"], &own["elbowed"]), (&json!("a"), &json!(true)));
    // The new one is selected, and Alt goes back along the arrow.
    assert_ne!(page.picked(), ["a"]);
    page.key("Alt+ArrowLeft");
    assert_eq!(page.picked(), ["a"]);
    assert_eq!(page.sketch().edits(), 1);
}
