//! Everything that can be chosen in the panel.

use huangnotes_base::testing;
use serde_json::{Value, json};

use super::Page;

fn shape(kind: &str) -> Page {
    let one = json!({ "id": "a", "type": kind, "x": 0, "y": 0, "width": 200, "height": 100, "backgroundColor": "#a5d8ff",
        "points": [[0, 0], [200, 100]] });
    let mut page = Page::new(json!({ "elements": [one] }));
    page.key("Mod+A");
    page
}

fn first(page: &mut Page, name: &str) -> Value {
    page.elements()[0][name].clone()
}

#[test]
fn a_shape_looks_as_it_was_chosen() {
    let mut page = shape("rectangle");
    for (button, name, value) in [
        ("stroke-#e03131", "strokeColor", json!("#e03131")),
        ("background-#b2f2bb", "backgroundColor", json!("#b2f2bb")),
        ("Fill-Lines", "fillStyle", json!("hachure")),
        ("Fill-Crossed lines", "fillStyle", json!("cross-hatch")),
        ("Fill-Zigzag", "fillStyle", json!("zigzag")),
        ("Fill-Solid", "fillStyle", json!("solid")),
        ("Stroke width-Extra bold", "strokeWidth", json!(4)),
        ("Stroke width-Thin", "strokeWidth", json!(1)),
        ("Stroke style-Dashed", "strokeStyle", json!("dashed")),
        ("Stroke style-Dotted", "strokeStyle", json!("dotted")),
        ("Sloppiness-Cartoonist", "roughness", json!(2)),
        ("Sloppiness-Architect", "roughness", json!(0)),
        ("Edges-Round", "roundness", json!({ "type": 3 })),
        ("Edges-Sharp", "roundness", Value::Null),
    ] {
        page.button(button);
        assert_eq!(first(&mut page, name), value, "{button}");
    }
    // The next one looks the same.
    page.key("O");
    page.drag((800.0, 600.0), (900.0, 700.0));
    let one = page.elements().pop().unwrap();
    assert_eq!(
        (&one["strokeColor"], &one["backgroundColor"], &one["strokeStyle"]),
        (&json!("#e03131"), &json!("#b2f2bb"), &json!("dotted"))
    );
    // Every choice was a step.
    assert_eq!(page.sketch().edits(), 15);
    page.key("Mod+Z");
    page.key("Mod+Z");
    assert_eq!(first(&mut page, "roundness"), json!({ "type": 3 }));
}

#[test]
fn opacity_is_one_step_however_the_slider_goes() {
    let mut page = shape("ellipse");
    let [x, y, w, _] = page.rect("opacity");
    page.rt.pointer_down(x + w - 8.0, y + 10.0);
    for part in [0.9, 0.7, 0.5] {
        page.rt.pointer_move(x + 8.0 + (w - 16.0) * part, y + 10.0);
        page.rt.frame(0.016);
    }
    page.rt.pointer_up(x + 8.0 + (w - 16.0) * 0.5, y + 10.0);
    testing::settle(&mut page.rt);
    assert_eq!((first(&mut page, "opacity"), page.sketch().edits()), (json!(50), 1));
}

#[test]
fn a_colour_is_taken_out_of_a_picture() {
    // It is red on the left and blue on the right.
    let photo_of = |hash: &str, more: Value| {
        let mut one = json!({ "id": "p", "type": "image", "x": 0, "y": 200, "width": 240, "height": 160, "fileId": "f", "status": "saved" });
        more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
        let square = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100 });
        Page::new(json!({ "elements": [square, one], "images": { "f": { "hash": hash, "mime": "image/png" } } }))
    };
    let photo = |more: Value| photo_of("halves", more);
    let take = |page: &mut Page, at: (f64, f64)| {
        page.pointer(&[(0.0, 50.0)]);
        page.button("stroke-colour");
        page.button("take-colour");
        let (x, y) = page.at(at.0, at.1);
        testing::wait(&mut page.rt, 1.0);
        page.go(x, y);
        page.click(x, y);
        let colour = first(page, "strokeColor");
        page.key("Escape");
        colour
    };
    let mut page = photo(json!({}));
    assert_eq!(take(&mut page, (30.0, 280.0)), json!("#dc2828"));
    assert_eq!(take(&mut page, (200.0, 280.0)), json!("#283cdc"));
    // Mirrored, turned by a quarter, and with only its right side left.
    let mut page = photo(json!({ "scale": [-1, 1] }));
    assert_eq!(take(&mut page, (30.0, 280.0)), json!("#283cdc"));
    let mut page = photo(json!({ "angle": std::f64::consts::FRAC_PI_2 }));
    assert_eq!(take(&mut page, (120.0, 200.0)), json!("#dc2828"));
    let crop = json!({ "x": 60, "y": 0, "width": 60, "height": 80, "naturalWidth": 120, "naturalHeight": 80 });
    let mut page = photo(json!({ "crop": crop }));
    assert_eq!(take(&mut page, (30.0, 280.0)), json!("#283cdc"));
    // In the dark, elements show other colours than they have, but pictures don't.
    let mut page = photo_of("240x160.png", json!({}));
    page.dark();
    let taken = take(&mut page, (200.0, 280.0));
    let shown = crate::colour::shown(taken.as_str().unwrap(), true).0;
    for (part, seen) in shown.iter().zip([120.0, 150.0, 180.0]) {
        assert!((part * 255.0 - seen).abs() < 2.0, "{taken} {shown:?}");
    }
}

#[test]
fn an_arrow_goes_as_it_was_chosen() {
    let mut page = shape("arrow");
    page.button("Arrow type-Curved");
    assert_eq!(first(&mut page, "roundness"), json!({ "type": 2 }));
    page.button("Arrow type-With corners");
    assert_eq!((first(&mut page, "elbowed"), first(&mut page, "roundness")), (json!(true), Value::Null));
    assert_eq!(first(&mut page, "points").as_array().unwrap().len(), 4);
    page.button("Arrow type-Straight");
    assert_eq!((first(&mut page, "elbowed"), first(&mut page, "points")), (json!(false), json!([[0, 0], [200, 100]])));
    page.button("Arrowhead at the end");
    page.choose("Triangle");
    page.button("Arrowhead at the start");
    page.choose("Bar");
    assert_eq!(
        (first(&mut page, "endArrowhead"), first(&mut page, "startArrowhead")),
        (json!("triangle"), json!("bar"))
    );
    page.button("Arrowhead at the end");
    page.choose("None");
    assert_eq!(first(&mut page, "endArrowhead"), Value::Null);
}

#[test]
fn letters_look_as_they_were_chosen() {
    let words = json!({ "id": "a", "type": "text", "x": 0, "y": 0, "width": 200, "height": 25, "text": "The quay", "originalText": "The quay", "fontSize": 20, "fontFamily": 5 });
    let mut page = Page::new(json!({ "elements": [words] }));
    page.key("Mod+A");
    page.button("Font size-Large");
    assert_eq!((first(&mut page, "fontSize"), first(&mut page, "height")), (json!(28), json!(35)));
    page.button("Text align-Right");
    assert_eq!(first(&mut page, "textAlign"), json!("right"));
    page.key("Mod+Shift+>");
    assert_eq!(first(&mut page, "fontSize"), json!(31));
    page.key("Mod+Shift+<");
    assert_eq!(first(&mut page, "fontSize"), json!(28));
}

#[test]
fn a_text_in_a_shape_goes_up_and_down() {
    let mut page = shape("rectangle");
    page.key("Enter");
    page.write("Quay");
    page.key("Escape");
    let y = |page: &mut Page| page.elements()[1]["y"].as_f64().unwrap();
    let middle = y(&mut page);
    page.button("Height in the shape-Top");
    assert!(y(&mut page) < middle);
    page.button("Height in the shape-Bottom");
    assert!(y(&mut page) > middle);
}

#[test]
fn the_colour_of_a_text_can_be_chosen_while_it_is_written() {
    let mut page = Page::empty();
    page.double_click(400.0, 300.0);
    page.write("Quay");
    page.button("stroke-#1971c2");
    page.write("s");
    page.key("Escape");
    assert_eq!((first(&mut page, "strokeColor"), first(&mut page, "text")), (json!("#1971c2"), json!("Quays")));
}

#[test]
fn all_colours_are_in_a_sheet() {
    let mut page = shape("rectangle");
    page.key("S");
    assert!(page.has("colours"));
    testing::click(&mut page.rt, "Violet");
    testing::settle(&mut page.rt);
    assert_eq!(first(&mut page, "strokeColor"), json!("#6741d9"));
    testing::click(&mut page.rt, "shade-1");
    testing::settle(&mut page.rt);
    assert_eq!(first(&mut page, "strokeColor"), json!("#d0bfff"));
    page.button("colour-number");
    page.key("Mod+A");
    page.write("123456");
    page.key("Enter");
    assert_eq!(first(&mut page, "strokeColor"), json!("#123456"));
    assert!(!page.has("colours"));
}

#[test]
fn a_colour_is_taken_from_the_canvas() {
    let other = json!({ "id": "b", "type": "ellipse", "x": 300, "y": 0, "width": 100, "height": 100, "backgroundColor": "#ffec99" });
    let one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 100, "backgroundColor": "#a5d8ff" });
    let mut page = Page::new(json!({ "elements": [one, other] }));
    page.pointer(&[(100.0, 50.0)]);
    page.key("I");
    page.pointer(&[(350.0, 50.0)]);
    assert_eq!((first(&mut page, "backgroundColor"), page.picked()), (json!("#ffec99"), vec!["a".to_owned()]));
}

#[test]
fn a_style_is_copied() {
    let one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100, "backgroundColor": "#a5d8ff", "strokeColor": "#e03131", "strokeWidth": 4, "opacity": 60 });
    let other = json!({ "id": "b", "type": "ellipse", "x": 200, "y": 0, "width": 100, "height": 100, "backgroundColor": "#ffec99" });
    let mut page = Page::new(json!({ "elements": [one, other] }));
    page.pointer(&[(50.0, 50.0)]);
    page.key("Mod+Alt+C");
    page.pointer(&[(250.0, 50.0)]);
    page.key("Mod+Alt+V");
    let all = page.elements();
    for name in ["backgroundColor", "strokeColor", "strokeWidth", "opacity"] {
        assert_eq!(all[1][name], all[0][name], "{name}");
    }
}

fn words(id: &str, words: &str, font: Value) -> Value {
    json!({ "id": id, "type": "text", "x": 0, "y": 0, "width": 200, "height": 25, "text": words, "originalText": words, "fontSize": 20, "fontFamily": font })
}

#[test]
fn a_font_of_this_computer_goes_along_with_the_sketch() {
    let mut page = Page::new(json!({ "elements": [words("a", "Harbour", json!(5))] }));
    page.key("Mod+A");
    page.button("face");
    page.write("georg");
    page.key("Enter");
    testing::wait(&mut page.rt, 0.5);
    let content = page.sketch().read();
    assert_eq!(content["elements"][0]["fontFamily"], json!("Georgia"));
    assert_eq!((&content["fonts"][0]["name"], &content["fonts"][0]["scale"]), (&json!("Georgia"), &json!(1.02)));
    assert_eq!(
        content["fonts"][0]["files"],
        json!([{ "file": "a".repeat(64), "weight": [400, 400], "italic": false }])
    );
    assert_eq!(content["files"], json!(["a".repeat(64)]));
}

#[test]
fn fonts_are_found_again_if_only_their_names_came_along() {
    // An older version of the app keeps the names and drops the rest.
    let elements = [
        words("a", "Quay", json!("Candara")),
        words("b", "Sea", json!("garamond")),
        words("c", "Fog", json!("Nowhere")),
    ];
    let mut page = Page::new(json!({ "elements": elements }));
    testing::wait(&mut page.rt, 0.5);
    assert_eq!(page.sketch().edits(), 0);
    page.key("Mod+A");
    assert!(!page.sketch().has_one_font() && testing::words(&page.rt).contains("Several"));
    page.key("ArrowRight");
    let content = page.sketch().read();
    let families: Vec<&Value> = content["elements"].as_array().unwrap().iter().map(|one| &one["fontFamily"]).collect();
    assert_eq!(families, ["Candara", "garamond", "Nowhere"]);
    assert_eq!(content["fonts"][0]["files"][0]["file"], json!("a".repeat(64)));
    assert_eq!(
        content["fonts"][1],
        json!({ "name": "Nowhere", "scale": 1, "sans": false, "loose": false, "files": [] })
    );
}

#[test]
fn a_font_is_tried_and_chosen() {
    let words = json!({ "id": "a", "type": "text", "x": 0, "y": 0, "width": 200, "height": 25, "text": "The quay", "originalText": "The quay", "fontSize": 20, "fontFamily": 5 });
    let mut page = Page::new(json!({ "elements": [words] }));
    page.key("Mod+A");
    assert!(page.sketch().has_one_font());
    page.button("face");
    assert!(page.has("face-list"));
    // Going down shows the next one, which isn't saved.
    page.key("ArrowDown");
    testing::wait(&mut page.rt, 0.3);
    let shown = page.sketch().scene.all()[0].text().unwrap().font.clone();
    assert_eq!(shown, crate::element::Font::Own(6));
    assert_eq!((first(&mut page, "fontFamily"), page.sketch().edits()), (json!(5), 0));
    page.key("Escape");
    assert_eq!(page.sketch().scene.all()[0].text().unwrap().font, crate::element::Font::Own(5));
    page.key("Shift+F");
    page.write("garam");
    page.key("Enter");
    testing::wait(&mut page.rt, 0.3);
    assert_eq!((first(&mut page, "fontFamily"), page.sketch().edits()), (json!("garamond"), 1));
    assert!(!page.has("face-list"));
}

#[test]
fn a_panel_without_enough_room_has_a_bar() {
    let one = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 100, "backgroundColor": "#a5d8ff" });
    let mut page = Page::with(json!({ "elements": [one] }), false, (1200.0, 600.0));
    page.key("Mod+A");
    // It ends above the bar for zooming, and what is further down can be scrolled to.
    let [_, y, _, h] = page.rect("panel");
    assert!(y + h <= page.rect("zoom-out")[1], "{y} {h}");
    let thumb = |page: &Page| {
        let bar = page
            .rt
            .elements()
            .into_iter()
            .find(|one| one.path.contains("panel-rows-bar") && one.key.as_deref() == Some("thumb"));
        bar.unwrap().rect
    };
    assert!(thumb(&page)[3] > 24.0, "{:?}", thumb(&page));
    page.rt.wheel_event(rune::WheelEvent::new(0.0, -2000.0).at(100.0, 300.0));
    testing::settle(&mut page.rt);
    page.button("Duplicate");
    assert_eq!(page.elements().len(), 2);
}

#[test]
fn the_field_above_the_fonts_stays_as_high_as_it_is() {
    let mut page = Page::new(json!({ "elements": [words("a", "Quay", json!(5))] }));
    page.key("Mod+A");
    page.button("face");
    assert!(page.rect("face-query")[3] >= 40.0, "{:?}", page.rect("face-query"));
}
