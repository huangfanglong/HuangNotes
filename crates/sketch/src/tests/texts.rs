//! Writing on the canvas, in shapes and at arrows.

use serde_json::{Value, json};

use super::{Page, frame_of};

fn shape(more: Value) -> Page {
    let mut one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 100, "backgroundColor": "#a5d8ff" });
    more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
    Page::new(json!({ "elements": [one] }))
}

fn text(page: &mut Page) -> Value {
    page.elements().into_iter().find(|one| one["type"] == "text").unwrap()
}

#[test]
fn a_text_is_written_where_the_tool_is_pressed() {
    let mut page = Page::empty();
    page.key("T");
    page.click(400.0, 300.0);
    page.write("The quay\nat night");
    page.key("Escape");
    let own = text(&mut page);
    assert_eq!((&own["text"], &own["originalText"]), (&json!("The quay\nat night"), &json!("The quay\nat night")));
    assert_eq!((&own["fontFamily"], &own["fontSize"], &own["lineHeight"]), (&json!(5), &json!(20), &json!(1.25)));
    let [x, _, w, h] = frame_of(&own);
    assert_eq!((x, h), (400.0, 50.0));
    assert!(w > 60.0 && w < 110.0, "{w}");
    assert_eq!(page.picked().len(), 1);
    // All of it is one step.
    page.key("Mod+Z");
    assert!(page.elements().is_empty());
}

#[test]
fn a_text_without_a_letter_is_no_text() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.key("Escape");
    assert!(page.elements().is_empty());
    assert_eq!(page.sketch().edits(), 0);
}

#[test]
fn a_click_elsewhere_ends_writing() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    assert_eq!(page.sketch().edits(), 0);
    page.write("Quay");
    // What was written so far is stored already.
    assert!(page.sketch().edits() > 0);
    page.click(800.0, 600.0);
    assert!(page.sketch().writing.is_none());
    assert_eq!(text(&mut page)["text"], json!("Quay"));
}

#[test]
fn a_kept_tool_writes_one_text_after_another() {
    let mut page = Page::empty();
    page.key("Q");
    page.key("T");
    page.click(400.0, 300.0);
    page.write("Quay");
    // This press ends the first text, and the next one begins another.
    page.click(400.0, 500.0);
    assert!(page.sketch().writing.is_none());
    page.click(400.0, 500.0);
    page.write("Sea");
    page.key("Escape");
    assert_eq!(page.elements().iter().map(|one| one["text"].as_str().unwrap()).collect::<Vec<_>>(), ["Quay", "Sea"]);
}

#[test]
fn a_text_is_changed_by_a_double_click_or_enter() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.write("Quay");
    page.key("Mod+Enter");
    page.key("Enter");
    page.key("End");
    page.write("s");
    page.key("Escape");
    assert_eq!(text(&mut page)["text"], json!("Quays"));
    page.key("Escape");
    page.double_click(410.0, 300.0);
    page.key("Mod+A");
    page.write("Sea");
    page.key("Escape");
    assert_eq!((text(&mut page)["text"].clone(), page.elements().len()), (json!("Sea"), 1));
    // Each time was a step.
    page.key("Mod+Z");
    assert_eq!(text(&mut page)["text"], json!("Quays"));
}

#[test]
fn a_text_that_loses_all_letters_goes_away() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.write("Quay");
    page.key("Escape");
    page.key("Enter");
    page.key("Mod+A");
    page.key("Delete");
    page.key("Escape");
    assert!(page.elements().is_empty());
}

#[test]
fn a_shape_has_its_text_in_the_middle_and_grows_with_it() {
    let mut page = shape(json!({}));
    page.double_click(600.0, 450.0);
    page.write("Quay");
    page.key("Escape");
    let own = text(&mut page);
    assert_eq!(
        (&own["containerId"], &own["textAlign"], &own["verticalAlign"]),
        (&json!("a"), &json!("center"), &json!("middle"))
    );
    let [x, y, w, h] = frame_of(&own);
    assert!((x + w / 2.0 - 100.0).abs() < 0.5 && (y + h / 2.0 - 50.0).abs() < 0.5, "{x} {y} {w} {h}");
    assert_eq!(page.elements()[0]["boundElements"], json!([{ "id": own["id"], "type": "text" }]));
    // Several lines need more room than there is.
    page.key("Enter");
    page.key("End");
    page.write("\nand\nmore\nand\nmore");
    page.key("Escape");
    assert!(frame_of(&page.elements()[0])[3] > 125.0);
}

#[test]
fn words_are_broken_into_lines_in_a_shape() {
    let mut page = shape(json!({}));
    page.click(600.0, 450.0);
    page.key("Enter");
    page.write("The harbour lay still that night");
    page.key("Escape");
    let own = text(&mut page);
    assert_eq!(own["originalText"], json!("The harbour lay still that night"));
    assert!(own["text"].as_str().unwrap().lines().count() >= 2, "{own}");
    // A wider shape needs fewer lines.
    page.drag((706.0, 506.0), (1000.0, 506.0));
    assert_eq!(text(&mut page)["text"].as_str().unwrap().lines().count(), 1);
}

#[test]
fn an_arrow_has_its_text_at_its_middle() {
    let mut page = Page::empty();
    page.key("A");
    page.drag((400.0, 300.0), (700.0, 300.0));
    page.key("Enter");
    page.write("leads to");
    page.key("Escape");
    let own = text(&mut page);
    let [x, y, w, h] = frame_of(&own);
    assert!((x + w / 2.0 - 550.0).abs() < 1.0 && (y + h / 2.0 - 300.0).abs() < 1.0, "{own}");
    let arrow = &page.elements()[0]["id"].clone();
    assert_eq!(&own["containerId"], arrow);
}

#[test]
fn tab_moves_lines_in_and_out() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.write("Quay");
    page.key("Tab");
    page.key("Escape");
    assert_eq!(text(&mut page)["text"], json!("    Quay"));
}

#[test]
fn a_text_can_go_into_a_shape_and_out_again() {
    let shape = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 100, "backgroundColor": "#a5d8ff" });
    let words = json!({ "id": "t", "type": "text", "x": 300, "y": 40, "width": 40, "height": 25, "text": "Quay", "originalText": "Quay", "fontSize": 20, "fontFamily": 5 });
    let mut page = Page::new(json!({ "elements": [shape, words] }));
    page.key("Mod+A");
    let (x, y) = page.at(100.0, 50.0);
    page.menu(x, y);
    page.choose("Put the text into the shape");
    assert_eq!((text(&mut page)["containerId"].clone(), page.picked()), (json!("a"), vec!["a".to_owned()]));
    page.menu(x, y);
    page.choose("Take the text out of the shape");
    assert_eq!((&text(&mut page)["containerId"], &page.elements()[0]["boundElements"]), (&Value::Null, &json!([])));
}

#[test]
fn a_shape_can_be_put_around_a_text() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.write("Quay");
    page.key("Escape");
    let [x, y, w, _] = frame_of(&text(&mut page));
    page.menu(405.0, 300.0);
    page.choose("Put a shape around the text");
    let all = page.elements();
    assert_eq!(all.iter().map(|one| one["type"].as_str().unwrap()).collect::<Vec<_>>(), ["rectangle", "text"]);
    assert_eq!(all[1]["containerId"], all[0]["id"]);
    let around = frame_of(&all[0]);
    assert!(
        (around[0] - x + 5.0).abs() < 0.1 && (around[1] - y + 5.0).abs() < 0.1 && around[2] >= w + 10.0,
        "{around:?}"
    );
}

#[test]
fn a_text_gets_a_width_by_its_edge_and_loses_it_again() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.write("The harbour lay still");
    page.key("Escape");
    let [x, y, w, h] = frame_of(&text(&mut page));
    page.drag((x + w + 4.0, y + h / 2.0), (x + w / 2.0, y + h / 2.0));
    let own = text(&mut page);
    assert_eq!(own["autoResize"], json!(false));
    assert!(own["text"].as_str().unwrap().contains('\n'), "{own}");
    page.menu(x + 10.0, y + 10.0);
    page.choose("Text as wide as it needs");
    let own = text(&mut page);
    assert_eq!((&own["autoResize"], &own["text"]), (&json!(true), &json!("The harbour lay still")));
}
