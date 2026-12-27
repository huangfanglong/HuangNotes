//! Frames, drawn and moved with the pointer. These are the cases of
//! `ui/src/lib/sketch/frames.page.test.ts`.

use huangnotes_base::testing;
use serde_json::{Value, json};

use super::{Page, frame_of};

fn picture(id: &str, at: [f64; 4]) -> Value {
    let [x, y, w, h] = at;
    json!({ "id": id, "type": "image", "x": x, "y": y, "width": w, "height": h, "fileId": "photo", "status": "saved", "version": 2 })
}

fn text(id: &str, words: &str, at: [f64; 4]) -> Value {
    let [x, y, w, h] = at;
    json!({ "id": id, "type": "text", "x": x, "y": y, "width": w, "height": h, "text": words, "originalText": words, "fontSize": 20,
        "fontFamily": 5, "lineHeight": 1.25, "version": 2 })
}

fn shape(id: &str, at: [f64; 4]) -> Value {
    let [x, y, w, h] = at;
    json!({ "id": id, "type": "rectangle", "x": x, "y": y, "width": w, "height": h, "version": 2 })
}

fn open(elements: &[Value]) -> Page {
    Page::new(json!({ "type": "sketch", "elements": elements }))
}

fn of(page: &mut Page, kind: &str) -> Vec<Value> {
    page.elements().into_iter().filter(|one| one["type"] == kind).collect()
}

fn frames(page: &mut Page) -> Vec<[f64; 4]> {
    of(page, "frame").iter().map(frame_of).collect()
}

fn frame(page: &mut Page) -> Value {
    of(page, "frame").remove(0)
}

fn draw(page: &mut Page, places: &[(f64, f64)]) {
    page.key("F");
    page.pointer(places);
}

/// A new frame is selected. A click beside everything ends that.
fn beside(page: &mut Page) {
    page.pointer(&[(-150.0, -150.0)]);
}

#[test]
fn a_frame_fits_exactly_around_a_picture_that_it_was_only_roughly_drawn_around() {
    let mut page = open(&[picture("a", [0.0, 0.0, 480.0, 320.0])]);
    draw(&mut page, &[(-12.0, 9.0), (200.0, 200.0), (470.0, 333.0)]);
    assert_eq!(frames(&mut page), [[0.0, 0.0, 480.0, 320.0]]);
    let frame = frame(&mut page);
    assert_eq!(frame["customData"], json!({ "fit": true }));
    assert_eq!(of(&mut page, "image")[0]["frameId"], frame["id"]);
}

#[test]
fn a_frame_needs_no_more_than_a_click_on_a_picture_or_a_text() {
    let mut page = open(&[picture("a", [0.0, 0.0, 200.0, 100.0]), text("t", "Harbour", [300.0, 0.0, 70.0, 25.0])]);
    draw(&mut page, &[(90.0, 40.0)]);
    draw(&mut page, &[(330.0, 12.0)]);
    // A text has a margin and half of the line.
    assert_eq!(frames(&mut page), [[0.0, 0.0, 200.0, 100.0], [287.0, -13.0, 96.0, 51.0]]);
}

#[test]
fn a_frame_stays_as_it_is_drawn_around_nothing_or_a_part_of_a_picture() {
    let mut page = open(&[picture("a", [0.0, 0.0, 480.0, 320.0])]);
    draw(&mut page, &[(100.0, 100.0), (300.0, 200.0)]);
    draw(&mut page, &[(500.0, 0.0), (560.0, 80.0)]);
    assert_eq!(frames(&mut page), [[100.0, 100.0, 200.0, 100.0], [500.0, 0.0, 60.0, 80.0]]);
    assert_eq!(of(&mut page, "image")[0]["frameId"], Value::Null);
}

#[test]
fn a_frame_goes_along_with_the_picture_that_fills_it() {
    let mut page = open(&[picture("a", [0.0, 0.0, 200.0, 100.0])]);
    draw(&mut page, &[(90.0, 40.0)]);
    beside(&mut page);
    page.pointer(&[(60.0, 50.0), (90.0, 60.0), (360.0, 250.0)]);
    let image = |page: &mut Page| frame_of(&of(page, "image")[0]);
    assert_eq!((frames(&mut page)[0], image(&mut page)), ([300.0, 200.0, 200.0, 100.0], [300.0, 200.0, 200.0, 100.0]));
    // By its corner, which keeps the proportions. The picture is what is still selected.
    page.pointer(&[(501.0, 301.0), (480.0, 290.0), (451.0, 276.0)]);
    let [_, _, width, height] = image(&mut page);
    assert!((width / height - 2.0).abs() < 0.01 && width < 160.0, "{width} {height}");
    assert_eq!(frames(&mut page)[0], [300.0, 200.0, width, height]);
}

#[test]
fn a_frame_keeps_the_size_that_it_is_given_by_hand() {
    let mut page = open(&[picture("a", [0.0, 0.0, 200.0, 100.0]), picture("b", [300.0, 0.0, 200.0, 100.0])]);
    draw(&mut page, &[(90.0, 40.0)]);
    page.pointer(&[(204.0, 104.0), (220.0, 120.0), (234.0, 144.0)]);
    assert_eq!(frames(&mut page), [[0.0, 0.0, 230.0, 140.0]]);
    assert_eq!(frame(&mut page)["customData"], json!({ "fit": false }));
    // Until it is to fit again.
    page.button("frame-fit");
    assert_eq!(frames(&mut page), [[0.0, 0.0, 200.0, 100.0]]);
    // Over another picture it fits around both.
    page.pointer(&[(204.0, 104.0), (300.0, 110.0), (510.0, 112.0)]);
    assert_eq!(frames(&mut page), [[0.0, 0.0, 500.0, 100.0]]);
    let own = frame(&mut page)["id"].clone();
    assert!(of(&mut page, "image").iter().all(|one| one["frameId"] == own));
}

#[test]
fn a_frame_lets_one_of_several_things_go_and_closes_around_the_rest() {
    let mut page = open(&[shape("a", [0.0, 0.0, 100.0, 60.0]), picture("b", [200.0, 0.0, 200.0, 60.0])]);
    draw(&mut page, &[(-20.0, -20.0), (200.0, 40.0), (410.0, 70.0)]);
    // The box has a margin, the picture has none.
    assert_eq!(frames(&mut page), [[-13.0, -13.0, 413.0, 86.0]]);
    beside(&mut page);
    page.pointer(&[(300.0, 30.0), (330.0, 120.0), (340.0, 330.0)]);
    assert_eq!(frames(&mut page), [[-13.0, -13.0, 126.0, 86.0]]);
    let image = &of(&mut page, "image")[0];
    assert_eq!((&image["y"], &image["frameId"]), (&json!(300), &Value::Null));
}

#[test]
fn a_frame_does_not_cut_off_what_leads_out_of_it() {
    let mut page = open(&[picture("a", [0.0, 0.0, 200.0, 100.0]), picture("b", [400.0, 0.0, 200.0, 100.0])]);
    draw(&mut page, &[(90.0, 40.0)]);
    // An arrow to something else, a stroke across the edge, and one on the picture.
    page.key("A");
    page.pointer(&[(150.0, 50.0), (250.0, 50.0), (390.0, 50.0)]);
    page.key("P");
    page.pointer(&[(50.0, 80.0), (60.0, 110.0), (70.0, 140.0)]);
    page.pointer(&[(20.0, 20.0), (30.0, 30.0), (40.0, 40.0)]);
    assert_eq!(of(&mut page, "arrow")[0]["frameId"], Value::Null);
    let own = frame(&mut page)["id"].clone();
    let strokes: Vec<Value> = of(&mut page, "freedraw").iter().map(|one| one["frameId"].clone()).collect();
    assert_eq!(strokes, [Value::Null, own]);
    assert_eq!(frames(&mut page), [[0.0, 0.0, 200.0, 100.0]]);
}

#[test]
fn a_frame_keeps_an_arrow_that_was_framed_with_the_rest() {
    let mut page = open(&[picture("a", [0.0, 0.0, 200.0, 100.0]), shape("b", [400.0, 20.0, 100.0, 60.0])]);
    page.key("A");
    page.pointer(&[(340.0, 50.0), (300.0, 50.0), (230.0, 50.0)]);
    draw(&mut page, &[(-5.0, -5.0), (200.0, 60.0), (370.0, 110.0)]);
    beside(&mut page);
    assert_eq!(of(&mut page, "arrow")[0]["frameId"], frame(&mut page)["id"]);
    assert!(frames(&mut page)[0][2] > 340.0);
}

#[test]
fn a_frame_fits_from_the_menu_too() {
    let mut page = open(&[picture("a", [0.0, 0.0, 200.0, 100.0])]);
    page.pointer(&[(90.0, 40.0)]);
    let (x, y) = page.at(90.0, 40.0);
    page.menu(x, y);
    page.choose("Wrap selection in frame");
    assert_eq!(frames(&mut page), [[0.0, 0.0, 200.0, 100.0]]);
    let frame = frame(&mut page);
    assert_eq!((&frame["strokeColor"], &frame["customData"]), (&json!("#bbb"), &json!({ "fit": true })));
}

#[test]
fn a_frame_is_one_step_for_undo() {
    let mut page = open(&[picture("a", [0.0, 0.0, 480.0, 320.0])]);
    draw(&mut page, &[(-12.0, 9.0), (200.0, 200.0), (470.0, 333.0)]);
    page.key("Mod+Z");
    assert!(frames(&mut page).is_empty());
    assert_eq!(of(&mut page, "image")[0]["frameId"], Value::Null);
    page.key("Mod+Shift+Z");
    assert_eq!(frames(&mut page), [[0.0, 0.0, 480.0, 320.0]]);
}

/// Moves the slider for the thickness to a number, with some on the way.
fn thickness(page: &mut Page, width: f32) {
    let [x, y, w, _] = page.rect("frame-width");
    let at = |width: f32| x + 8.0 + (width - 1.0) / 19.0 * (w - 16.0);
    page.rt.pointer_down(at(3.0), y + 10.0);
    for on_the_way in [4.0, 6.0, width] {
        page.rt.pointer_move(at(on_the_way), y + 10.0);
        page.rt.frame(0.016);
    }
    page.rt.pointer_up(at(width), y + 10.0);
    testing::settle(&mut page.rt);
}

#[test]
fn the_line_of_a_frame_has_the_colour_and_the_thickness_that_are_chosen() {
    let mut page = open(&[picture("a", [0.0, 0.0, 480.0, 320.0])]);
    draw(&mut page, &[(200.0, 150.0)]);
    let before = page.sketch().edits();
    page.button("stroke-#1971c2");
    thickness(&mut page, 9.0);
    let one = frame(&mut page);
    assert_eq!((&one["strokeColor"], &one["strokeWidth"]), (&json!("#1971c2"), &json!(9)));
    assert_eq!(one["customData"], json!({ "fit": true, "line": true }));
    // The way of the slider is one step.
    assert_eq!(page.sketch().edits(), before + 2);
    // Also where a note shows the sketch.
    let preview = page.sketch().read()["preview"].as_str().unwrap().to_owned();
    assert!(preview.contains("stroke=\"#1971c2\" stroke-width=\"9\""), "{preview}");
    page.key("Mod+Z");
    assert_eq!(frame(&mut page)["strokeWidth"], json!(2));
}

#[test]
fn the_line_of_a_frame_can_be_chosen_before_and_leaves_other_shapes_alone() {
    let mut page = open(&[picture("a", [0.0, 0.0, 480.0, 320.0]), shape("b", [600.0, 0.0, 100.0, 60.0])]);
    page.key("F");
    page.button("stroke-#e03131");
    page.pointer(&[(200.0, 150.0)]);
    let one = frame(&mut page);
    assert_eq!((&one["strokeColor"], &one["strokeWidth"]), (&json!("#e03131"), &json!(2)));
    page.key("R");
    page.pointer(&[(600.0, 100.0), (650.0, 130.0), (700.0, 160.0)]);
    let colours: Vec<Value> = of(&mut page, "rectangle").iter().map(|one| one["strokeColor"].clone()).collect();
    assert_eq!(colours, ["#1e1e1e", "#1e1e1e"]);
}

#[test]
fn the_line_of_a_frame_goes_with_the_colour_of_shapes_only_if_it_is_selected_with_them() {
    let mut page = open(&[picture("a", [0.0, 0.0, 480.0, 320.0]), shape("b", [600.0, 0.0, 100.0, 60.0])]);
    // The box alone, by its edge.
    page.pointer(&[(600.0, 30.0)]);
    page.button("stroke-#e03131");
    draw(&mut page, &[(200.0, 150.0)]);
    let one = frame(&mut page);
    assert_eq!(of(&mut page, "rectangle")[0]["strokeColor"], json!("#e03131"));
    assert_eq!((&one["strokeColor"], &one["customData"]), (&json!("#bbb"), &json!({ "fit": true })));
    // Everything.
    page.key("Mod+A");
    page.button("stroke-#2f9e44");
    assert_eq!(of(&mut page, "rectangle")[0]["strokeColor"], json!("#2f9e44"));
    assert_eq!(frame(&mut page)["strokeColor"], json!("#2f9e44"));
}

#[test]
fn the_line_of_a_frame_is_the_one_of_the_tool_as_long_as_none_is_chosen() {
    // As "Wrap selection in frame" made them before.
    let mut old = shape("f", [0.0, 0.0, 100.0, 60.0]);
    (old["type"], old["strokeColor"], old["strokeWidth"]) = ("frame".into(), "#1e1e1e".into(), 2.into());
    let mut page = open(&[old]);
    let one = frame(&mut page);
    assert_eq!((&one["strokeColor"], one.get("customData")), (&json!("#bbb"), None));
    assert_eq!(page.sketch().edits(), 0);
}

#[test]
fn a_frame_can_be_renamed_and_its_name_is_a_handle() {
    let mut page = open(&[shape("a", [0.0, 0.0, 100.0, 60.0])]);
    draw(&mut page, &[(-50.0, -50.0), (200.0, 40.0), (210.0, 170.0)]);
    page.key("Enter");
    page.write("Quay");
    page.key("Enter");
    assert_eq!(frame(&mut page)["name"], json!("Quay"));
    page.key("Escape");
    assert!(page.picked().is_empty());
    // The name above it selects the frame.
    let [x, y, _, _] = frames(&mut page)[0];
    page.pointer(&[(x + 10.0, y - 10.0)]);
    assert_eq!(page.picked().len(), 1);
}

#[test]
fn what_is_in_a_frame_is_selected_or_taken_out() {
    let mut page = open(&[shape("a", [0.0, 0.0, 100.0, 60.0]), shape("b", [150.0, 0.0, 100.0, 60.0])]);
    draw(&mut page, &[(-20.0, -20.0), (200.0, 40.0), (270.0, 80.0)]);
    let [x, y, _, _] = frames(&mut page)[0];
    let (x, y) = page.at(x + 10.0, y - 10.0);
    page.menu(x, y);
    page.choose("Select what is in the frame");
    assert_eq!(page.picked(), ["a", "b"]);
    page.menu(x, y);
    page.choose("Take everything out of the frame");
    assert!(of(&mut page, "rectangle").iter().all(|one| one["frameId"].is_null()));
}
