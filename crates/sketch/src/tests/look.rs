//! Pictures of the whole tool, to be looked at: `SNAP=<folder> cargo test -p huangnotes-sketch look`.

use serde_json::{Value, json};

use super::Page;

/// A bit of everything, 700 by 400.
fn scene() -> Value {
    json!({ "type": "sketch", "elements": [
        { "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 180, "height": 100, "backgroundColor": "#a5d8ff", "fillStyle": "solid", "roundness": { "type": 3 }, "seed": 3,
          "boundElements": [{ "id": "words", "type": "text" }, { "id": "leads", "type": "arrow" }] },
        { "id": "words", "type": "text", "x": 50, "y": 37, "width": 80, "height": 25, "text": "Harbour", "originalText": "Harbour", "fontSize": 20, "fontFamily": 5, "containerId": "a", "textAlign": "center", "verticalAlign": "middle" },
        { "id": "b", "type": "diamond", "x": 340, "y": -20, "width": 160, "height": 140, "backgroundColor": "#b2f2bb", "fillStyle": "hachure", "seed": 4, "boundElements": [{ "id": "leads", "type": "arrow" }] },
        { "id": "leads", "type": "arrow", "x": 186, "y": 50, "points": [[0, 0], [150, 0]], "roundness": { "type": 2 }, "seed": 5,
          "startBinding": { "elementId": "a", "focus": 0, "gap": 6 }, "endBinding": { "elementId": "b", "focus": 0, "gap": 6 }, "endArrowhead": "arrow" },
        { "id": "c", "type": "ellipse", "x": 0, "y": 200, "width": 160, "height": 110, "strokeColor": "#e03131", "seed": 6 },
        { "id": "d", "type": "line", "x": 240, "y": 220, "points": [[0, 0], [90, 60], [180, 0], [270, 80]], "strokeStyle": "dashed", "strokeColor": "#1971c2", "seed": 7 },
        { "id": "t", "type": "text", "x": 240, "y": 340, "width": 270, "height": 35, "text": "The quay at night", "originalText": "The quay at night", "fontSize": 28, "fontFamily": 5 },
    ] })
}

#[test]
fn shapes() {
    let mut page = Page::empty();
    page.key("R");
    page.snap("tool");
    page.drag((400.0, 300.0), (620.0, 420.0));
    page.snap("rectangle");
    page.dark();
    page.snap("rectangle-dark");
}

#[test]
fn writing() {
    let mut page = Page::new(scene());
    page.double_click(400.0, 520.0);
    page.write("At the quay");
    page.snap("writing");
}

#[test]
fn several_selected() {
    let mut page = Page::new(scene());
    page.key("Mod+A");
    page.snap("several");
    page.dark();
    page.snap("several-dark");
}

#[test]
fn a_line_and_its_points() {
    let mut page = Page::new(scene());
    // The points of the dashed line are shown, then its handles.
    page.click(630.0, 521.0);
    page.snap("line");
    page.key("Mod+Enter");
    page.snap("line-open");
}

#[test]
fn colours() {
    let mut page = Page::new(scene());
    page.click(430.0, 290.0);
    page.key("G");
    page.snap("colours");
    page.dark();
    page.snap("colours-dark");
}

#[test]
fn menus_and_dialogs() {
    for dark in [false, true] {
        menus_and_dialogs_in(dark);
    }
}

fn menus_and_dialogs_in(dark: bool) {
    let mut page = Page::new(scene());
    if dark {
        page.dark();
    }
    let name = |name: &str| if dark { format!("{name}-dark") } else { name.to_owned() };
    page.menu(430.0, 290.0);
    page.snap(&name("menu"));
    page.key("Escape");
    page.button("menu");
    page.snap(&name("main-menu"));
    page.key("Escape");
    page.key("Mod+Shift+E");
    page.snap(&name("save"));
    page.key("Escape");
    page.key("?");
    page.snap(&name("help"));
    page.key("Escape");
    page.key("Mod+F");
    page.write("the");
    page.snap(&name("find"));
}

#[test]
fn shapes_and_numbers() {
    for dark in [false, true] {
        let mut page = Page::new(scene());
        if dark {
            page.dark();
        }
        let name = |name: &str| if dark { format!("{name}-dark") } else { name.to_owned() };
        for place in [(80.0, 60.0), (430.0, 60.0), (80.0, 200.0)] {
            page.pointer(&[place]);
            page.change(|_| {});
            let (x, y) = page.at(place.0, place.1);
            page.menu(x, y);
            if page.rt.state.menu.as_ref().is_some_and(|menu| menu.labels().contains(&"Keep for all sketches")) {
                page.choose("Keep for all sketches");
            } else {
                page.key("Escape");
            }
        }
        page.key("Mod+'");
        page.key("Alt+/");
        page.key("Mod+A");
        page.button("show-shapes");
        page.snap(&name("shapes"));
        let mut page = Page::with(scene(), false, (420.0, 640.0));
        if dark {
            page.dark();
        }
        page.key("Mod+A");
        page.button("show-panel");
        page.snap(&name("narrow"));
    }
}

#[test]
fn writing_in_a_turned_shape() {
    let mut page = Page::new(json!({ "elements": [
        { "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 220, "height": 120, "backgroundColor": "#a5d8ff", "seed": 3, "angle": 0.5 },
    ] }));
    page.key("Mod+=");
    page.key("Mod+=");
    page.key("Mod+=");
    page.double_click(600.0, 450.0);
    page.write("The harbour lay still that night");
    page.snap("turned-writing");
    page.key("Escape");
    page.snap("turned-written");
}

#[test]
fn a_picture_that_is_cropped_in_a_frame() {
    let photo = json!({ "id": "p", "type": "image", "x": 0, "y": 0, "width": 300, "height": 200, "fileId": "f", "status": "saved", "frameId": "plan" });
    let frame = json!({ "id": "plan", "type": "frame", "x": -20, "y": -20, "width": 260, "height": 260, "name": "Harbour", "strokeColor": "#1971c2", "strokeWidth": 5, "customData": { "line": true, "fit": false } });
    let mut page = Page::new(
        json!({ "elements": [photo, frame], "images": { "f": { "hash": "600x400.png", "mime": "image/png" } } }),
    );
    page.pointer(&[(-10.0, -28.0)]);
    page.snap("frame");
    page.key("Escape");
    page.key("Mod+'");
    let (x, y) = page.at(100.0, 100.0);
    page.double_click(x, y);
    page.pointer(&[(0.0, 100.0), (50.0, 100.0), (100.0, 100.0)]);
    page.snap("cropping");
}

#[test]
fn an_arrow_on_its_way() {
    let mut page = Page::new(scene());
    page.key("Alt+S");
    page.key("A");
    let (from, to) = (page.at(80.0, 200.0), page.at(150.0, 104.0));
    page.press(from.0, from.1);
    page.go(to.0 - 30.0, to.1 + 40.0);
    page.go(to.0, to.1);
    page.snap("arrow");
    page.release(to.0, to.1);
    page.key("Escape");
    page.key("Alt+/");
    let (x, y) = page.at(420.0, 50.0);
    page.press(x, y);
    page.go(x - 100.0, y + 100.0);
    page.go(x - 100.0, y + 204.0);
    page.snap("snapping");
    page.release(x - 100.0, y + 204.0);
    page.key("Mod+K");
    page.write("example.com/harbour");
    page.key("Enter");
    page.snap("link");
}

#[test]
fn a_chart_and_fonts() {
    let mut page = Page::new(scene());
    page.rt.paste("Month\tRain\nMay\t4\nJune\t8\nJuly\t5\nAugust\t7");
    huangnotes_base::testing::settle(&mut page.rt);
    page.snap("chart");
    page.button("chart-bars");
    page.snap("chart-made");
    page.key("Mod+Z");
    page.key("Mod+A");
    page.key("Shift+F");
    page.snap("fonts");
    page.dark();
    page.snap("fonts-dark");
}
