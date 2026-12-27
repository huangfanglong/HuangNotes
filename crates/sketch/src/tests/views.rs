//! Looking at a sketch: moving, zooming, finding, reading only, and what others change.

use huangnotes_base::testing;
use rune::{MagnifyEvent, WheelEvent};
use serde_json::{Value, json};

use super::{Page, SIZE, frame_of};

fn shape(id: &str, x: f64, y: f64, more: Value) -> Value {
    let mut one = json!({ "id": id, "type": "rectangle", "x": x, "y": y, "width": 100, "height": 100, "backgroundColor": "#a5d8ff" });
    more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
    one
}

fn words(id: &str, x: f64, y: f64, words: &str) -> Value {
    json!({ "id": id, "type": "text", "x": x, "y": y, "width": 200, "height": 25, "text": words, "originalText": words, "fontSize": 20, "fontFamily": 5 })
}

fn one() -> Page {
    Page::new(json!({ "elements": [shape("a", 0.0, 0.0, json!({}))] }))
}

#[test]
fn a_sketch_opens_with_its_middle_in_the_middle() {
    let mut page = Page::new(json!({ "elements": [shape("a", 5000.0, 3000.0, json!({}))] }));
    assert_eq!(page.at(5050.0, 3050.0), (600.0, 450.0));
    assert_eq!((page.sketch().eye.zoom, page.sketch().edits()), (1.0, 0));
}

#[test]
fn the_view_is_moved_by_hand_wheel_and_keys() {
    let mut page = one();
    page.key("H");
    page.drag((300.0, 300.0), (350.0, 320.0));
    assert_eq!(page.at(50.0, 50.0), (650.0, 470.0));
    page.key("V");
    page.middle_drag((300.0, 300.0), (250.0, 280.0));
    assert_eq!(page.at(50.0, 50.0), (600.0, 450.0));
    page.rt.wheel_event(WheelEvent::new(0.0, -40.0).at(600.0, 450.0));
    testing::settle(&mut page.rt);
    assert_eq!(page.at(50.0, 50.0), (600.0, 410.0));
    page.key("PageUp");
    assert_eq!(page.at(50.0, 50.0).1, 410.0 + f64::from(SIZE.1));
    // Nothing of the drawing can be seen any more, but there is a way back.
    assert!(page.has("back"));
    page.button("back");
    assert_eq!(page.at(50.0, 50.0), (600.0, 450.0));
    assert_eq!(page.sketch().edits(), 0);
}

#[test]
fn bars_at_the_edges_move_the_view() {
    let mut page =
        Page::new(json!({ "elements": [shape("a", 0.0, 0.0, json!({})), shape("b", 0.0, 2000.0, json!({}))] }));
    page.key("Mod+0");
    assert!(page.has("scroll-y") && !page.has("scroll-x"));
    let [x, y, _, h] = page.rect("scroll-y").map(f64::from);
    let before = page.sketch().sight();
    page.drag((x + 3.0, y + h / 2.0), (x + 3.0, y + h / 2.0 + 90.0));
    let sight = page.sketch().sight();
    assert!(sight.y1 > before.y1 + 150.0 && sight.x1 == before.x1, "{before:?} {sight:?}");
    // The bar has gone along with the pointer.
    assert!((f64::from(page.rect("scroll-y")[1]) - y - 90.0).abs() < 6.0);
}

#[test]
fn space_moves_the_view_with_every_tool() {
    let mut page = one();
    page.key("R");
    page.key("Space");
    page.drag((300.0, 300.0), (350.0, 320.0));
    assert_eq!((page.at(50.0, 50.0), page.elements().len()), ((650.0, 470.0), 1));
}

#[test]
fn the_view_comes_closer() {
    let mut page = one();
    page.button("zoom-in");
    assert!((page.sketch().eye.zoom - 1.1).abs() < 1e-9);
    page.key("Mod+-");
    page.key("Mod+-");
    assert!((page.sketch().eye.zoom - 0.9).abs() < 1e-9);
    page.button("zoom-plain");
    assert_eq!(page.sketch().eye.zoom, 1.0);
    page.key("Mod+A");
    page.key("Shift+#");
    assert!(page.sketch().eye.zoom > 5.0, "{}", page.sketch().eye.zoom);
    page.key("Shift+!");
    assert_eq!(page.sketch().eye.zoom, 1.0);
}

#[test]
fn the_wheel_zooms_to_where_the_pointer_is() {
    let mut page = one();
    let before = page.sketch().eye.to_sketch(crate::math::pt(700.0, 500.0));
    page.rt.magnify_event(MagnifyEvent::new(0.2).at(700.0, 500.0).wheel(true).ticks(Some(1.0)));
    testing::settle(&mut page.rt);
    let eye = page.sketch().eye;
    assert!(eye.zoom > 1.05, "{}", eye.zoom);
    assert!(before.to(eye.to_sketch(crate::math::pt(700.0, 500.0))) < 0.01);
}

#[test]
fn words_are_found() {
    let mut page = Page::new(
        json!({ "elements": [words("a", 0.0, 0.0, "The quay at night"), words("b", 5000.0, 400.0, "Another Quay")] }),
    );
    page.key("Mod+F");
    page.write("quay");
    assert!(testing::words(&page.rt).contains("1 of 2"));
    page.key("Enter");
    assert!(testing::words(&page.rt).contains("2 of 2"));
    // It has come into view.
    let (x, _) = page.at(5000.0, 400.0);
    assert!((0.0..1200.0).contains(&x), "{x}");
    page.key("Escape");
    assert!(!page.has("search"));
}

#[test]
fn the_grid_takes_everything_to_its_lines() {
    let mut page = Page::empty();
    page.key("Mod+'");
    page.key("R");
    page.drag((403.0, 296.0), (627.0, 418.0));
    assert_eq!(frame_of(&page.elements()[0]), [400.0, 300.0, 220.0, 120.0]);
    page.key("Mod+'");
    assert!(!page.sketch().grid);
}

#[test]
fn elements_snap_to_others() {
    let mut page =
        Page::new(json!({ "elements": [shape("a", 0.0, 0.0, json!({})), shape("b", 200.0, 207.0, json!({}))] }));
    page.key("Alt+S");
    // Four pixels are missing to be in line with the first one.
    page.pointer(&[(250.0, 257.0), (250.0, 200.0), (250.0, 54.0)]);
    assert_eq!(frame_of(&page.elements()[1]), [200.0, 0.0, 100.0, 100.0]);
}

#[test]
fn a_link_is_added_opened_and_removed() {
    let mut page = one();
    page.click(600.0, 450.0);
    page.key("Mod+K");
    page.write("example.com/quay");
    page.key("Enter");
    assert_eq!(page.elements()[0]["link"], json!("https://example.com/quay"));
    page.button("link-open");
    assert_eq!(page.rt.take_url_requests(), ["https://example.com/quay"]);
    // A sign beside the shape shows it as well.
    page.click(900.0, 700.0);
    testing::click(&mut page.rt, "link-a");
    assert_eq!(page.rt.take_url_requests(), ["https://example.com/quay"]);
    page.click(600.0, 450.0);
    page.button("link-remove");
    assert_eq!(page.elements()[0]["link"], Value::Null);
}

#[test]
fn a_sketch_that_can_only_be_read_stays_as_it_is() {
    let linked = shape("a", 0.0, 0.0, json!({ "link": "https://example.com" }));
    let mut page = Page::with(json!({ "elements": [linked] }), true, SIZE);
    assert!(!page.has("tool-Rectangle") && !page.has("panel") && page.has("zoom-in"));
    page.drag((600.0, 450.0), (650.0, 470.0));
    assert_eq!(page.at(50.0, 50.0), (650.0, 470.0));
    for key in ["R", "Delete", "Mod+A", "Mod+D", "Mod+Z", "ArrowRight"] {
        page.key(key);
    }
    page.drag((300.0, 300.0), (350.0, 320.0));
    page.double_click(900.0, 700.0);
    assert_eq!((page.elements().len(), page.sketch().edits()), (1, 0));
    assert_eq!(frame_of(&page.elements()[0]), [0.0, 0.0, 100.0, 100.0]);
    // Links lead away from here, too.
    let (x, y) = page.at(50.0, 50.0);
    page.click(x, y);
    assert_eq!(page.rt.take_url_requests(), ["https://example.com"]);
    page.key("Mod+F");
    assert!(page.has("search"));
}

#[test]
fn the_canvas_gets_a_colour() {
    let mut page = one();
    page.button("menu");
    page.choose("Colour of the canvas…");
    testing::click(&mut page.rt, "White");
    testing::settle(&mut page.rt);
    assert_eq!(page.sketch().read()["background"], json!("#ffffff"));
    page.key("Escape");
    page.key("Mod+Z");
    assert_eq!(page.sketch().read()["background"], json!("transparent"));
}

#[test]
fn the_canvas_is_cleared_after_a_question() {
    let mut page = one();
    page.button("menu");
    page.choose("Clear the canvas…");
    assert_eq!(page.elements().len(), 1);
    testing::click(&mut page.rt, "question-yes");
    assert!(page.elements().is_empty());
    page.key("Mod+Z");
    assert_eq!(page.elements().len(), 1);
}

#[test]
fn another_device_changes_the_sketch() {
    let mut page = one();
    page.click(600.0, 450.0);
    page.key("ArrowRight");
    let next = json!({ "elements": [shape("a", 1.0, 0.0, json!({ "strokeColor": "#e03131", "version": 9 })), shape("b", 200.0, 0.0, json!({}))], "background": "#f8f9fa" });
    let id = page.id;
    page.change(move |w| w.get_mut(id).unwrap().replace(&next));
    assert_eq!((page.elements().len(), page.picked(), page.sketch().edits()), (2, vec!["a".to_owned()], 1));
    // Going back only takes back what was done here.
    page.key("Mod+Z");
    let all = page.elements();
    assert_eq!((&all[0]["x"], &all[0]["strokeColor"], all.len()), (&json!(0), &json!("#e03131"), 2));
}

#[test]
fn what_is_being_drawn_stays_when_another_device_changes_the_sketch() {
    let mut page = one();
    page.key("O");
    page.press(700.0, 300.0);
    page.go(750.0, 350.0);
    let id = page.id;
    page.change(move |w| w.get_mut(id).unwrap().replace(&json!({ "elements": [shape("b", 0.0, 0.0, json!({}))] })));
    page.go(800.0, 400.0);
    page.release(800.0, 400.0);
    let kinds: Vec<Value> = page.elements().iter().map(|one| one["type"].clone()).collect();
    assert_eq!(kinds, ["rectangle", "ellipse"]);
}

#[test]
fn the_canvas_gets_the_keyboard() {
    let mut page = one();
    // It is gone with the canvas, and nobody asks for it when that comes back.
    let id = page.id;
    page.show(None);
    page.show(Some(id));
    page.key("R");
    assert_eq!(page.sketch().tool.name(), "Select");
    page.enter();
    page.key("R");
    assert_eq!(page.sketch().tool.name(), "Rectangle");
}

#[test]
fn leaving_a_sketch_ends_what_was_begun() {
    let mut page = one();
    page.double_click(900.0, 700.0);
    page.write("Quay");
    let id = page.id;
    page.show(None);
    assert!(page.sketch().writing.is_none());
    assert_eq!((page.elements().len(), page.sketch().history.can_undo()), (2, true));
    page.show(Some(id));
    page.enter();
    page.key("Mod+Z");
    assert_eq!(page.elements().len(), 1);
}

#[test]
fn a_note_goes_into_the_trash_and_comes_back() {
    let mut page = one();
    page.double_click(600.0, 450.0);
    page.write("Quay");
    let id = page.id;
    page.change(move |w| w.get_mut(id).unwrap().set_readonly(true));
    assert_eq!((page.elements().len(), page.sketch().writing.is_none()), (2, true));
    let before = page.sketch().edits();
    page.key("Mod+A");
    page.key("Delete");
    assert_eq!((page.elements().len(), page.sketch().edits(), page.has("stay")), (2, before, false));
    page.change(move |w| w.get_mut(id).unwrap().set_readonly(false));
    page.key("Mod+A");
    page.key("Delete");
    assert!(page.elements().is_empty() && page.has("stay"));
}

#[test]
fn numbers_say_where_things_are() {
    let mut page = one();
    page.click(600.0, 450.0);
    page.key("Alt+/");
    page.button("number-Width");
    page.key("Mod+A");
    page.write("250");
    page.key("Enter");
    assert_eq!(frame_of(&page.elements()[0]), [0.0, 0.0, 250.0, 100.0]);
    page.button("number-Left");
    page.key("Mod+A");
    page.write("-40");
    page.key("Enter");
    page.button("number-Angle");
    page.key("Mod+A");
    page.write("90");
    page.key("Enter");
    let one = page.elements().remove(0);
    assert_eq!(frame_of(&one), [-40.0, 0.0, 250.0, 100.0]);
    assert!((one["angle"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert_eq!(page.sketch().edits(), 3);
}

#[test]
fn numbers_of_several_elements_are_set_at_once() {
    let words = |id: &str, y: f64, size: f64| {
        json!({ "id": id, "type": "text", "x": 200, "y": y, "width": 40, "height": 25, "text": "Quay", "originalText": "Quay",
            "fontSize": size, "fontFamily": 5 })
    };
    let turned = shape("b", 0.0, 200.0, json!({ "angle": 1.0 }));
    let all = json!({ "elements": [shape("a", 0.0, 0.0, json!({})), turned, words("t", 0.0, 20.0), words("u", 100.0, 28.0)] });
    let mut page = Page::new(all);
    page.key("Alt+/");
    page.key("Mod+A");
    assert!(testing::words(&page.rt).contains("Selected\n4"));
    for (field, value) in [("number-Angle", "30"), ("number-Letters", "36")] {
        page.button(field);
        page.key("Mod+A");
        page.write(value);
        page.key("Enter");
    }
    for one in page.elements() {
        assert!((one["angle"].as_f64().unwrap().to_degrees() - 30.0).abs() < 1e-6, "{one}");
        assert!(one["fontSize"].is_null() || one["fontSize"] == json!(36), "{one}");
    }
    assert_eq!(page.sketch().edits(), 2);
    page.key("Mod+Z");
    page.key("Mod+Z");
    let angles: Vec<f64> = page.elements().iter().map(|one| one["angle"].as_f64().unwrap()).collect();
    assert_eq!(angles, [0.0, 1.0, 0.0, 0.0]);
}

#[test]
fn a_number_is_changed_by_dragging_its_name() {
    let mut page = one();
    page.click(600.0, 450.0);
    page.key("Alt+/");
    let [x, y, w, h] = page.rect("pull-Width");
    let from = (f64::from(x + w / 2.0), f64::from(y + h / 2.0));
    page.drag(from, (from.0 + 37.0, from.1));
    assert_eq!(frame_of(&page.elements()[0]), [0.0, 0.0, 137.0, 100.0]);
    // It is one step, and with Shift held it goes to round numbers.
    assert_eq!(page.sketch().edits(), 1);
    testing::wait(&mut page.rt, 1.0);
    page.hold(true, false, false);
    page.drag(from, (from.0 + 37.0, from.1));
    page.hold(false, false, false);
    assert_eq!(frame_of(&page.elements()[0]), [0.0, 0.0, 170.0, 100.0]);
    page.key("Mod+Z");
    page.key("Mod+Z");
    assert_eq!(frame_of(&page.elements()[0]), [0.0, 0.0, 100.0, 100.0]);
    // The grid has a number as well, as long as it shows.
    assert!(!page.has("number-Strong line every"));
    page.key("Mod+'");
    page.button("number-Strong line every");
    page.key("Mod+A");
    page.write("4");
    page.key("Enter");
    assert_eq!((page.sketch().grid_step, page.sketch().can_go()), (4, true));
}

#[test]
fn a_narrow_canvas_shows_the_panel_when_it_is_wanted() {
    let mut page = Page::with(json!({ "elements": [shape("a", 0.0, 0.0, json!({}))] }), false, (420.0, 640.0));
    assert!(!page.has("show-panel"));
    page.key("Mod+A");
    assert!(!page.has("panel"));
    page.button("show-panel");
    let [x, y, w, h] = page.rect("panel");
    let [_, below, ..] = page.rect("show-panel");
    assert!(x >= 0.0 && x + w <= 420.0 && y > 200.0 && y + h < below, "{x} {y} {w} {h} {below}");
    page.button("stroke-#e03131");
    assert_eq!(page.elements()[0]["strokeColor"], json!("#e03131"));
    page.button("show-panel");
    assert!(!page.has("panel"));
    // The tools take two rows there. Nothing begins below them that they would cover.
    let [_, tool, _, high] = page.rect("tool-Text");
    page.button("show-shapes");
    let [_, shapes, ..] = page.rect("shapes");
    assert!(tool > 45.0 && shapes >= tool + high, "{tool} {high} {shapes}");
}

#[test]
fn only_the_canvas_shows_if_that_is_wanted() {
    let mut page = one();
    page.key("Alt+Z");
    assert!(!page.has("menu") && !page.has("tool-Rectangle"));
    page.button("zen");
    assert!(page.has("menu"));
}

#[test]
fn help_shows_all_keys() {
    let mut page = one();
    page.button("help");
    assert!(testing::words(&page.rt).contains("Keep the tool after drawing"));
    page.key("Escape");
    assert!(page.sketch().ui.open.is_none());
}
