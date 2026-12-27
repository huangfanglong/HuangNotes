//! Copying, pasting, dropping, and files.

use std::path::PathBuf;

use huangnotes_base::testing;
use rune::{ClipboardContent, ClipboardImage};
use serde_json::{Value, json};

use super::{Page, frame_of, png};
use crate::{Export, embed};

fn shape(id: &str, x: f64, more: Value) -> Value {
    let mut one = json!({ "id": id, "type": "rectangle", "x": x, "y": 0, "width": 100, "height": 100, "backgroundColor": "#a5d8ff" });
    more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
    one
}

/// A square with a text in it, an arrow to another square, and nothing else.
fn chart() -> Page {
    let words = json!({ "id": "t", "type": "text", "x": 30, "y": 37, "width": 40, "height": 25, "text": "Quay", "originalText": "Quay",
        "fontSize": 20, "fontFamily": 5, "containerId": "a", "textAlign": "center", "verticalAlign": "middle" });
    let arrow = json!({ "id": "l", "type": "arrow", "x": 105, "y": 50, "points": [[0, 0], [190, 0]],
        "startBinding": { "elementId": "a", "focus": 0, "gap": 5 }, "endBinding": { "elementId": "b", "focus": 0, "gap": 5 } });
    let both =
        json!({ "groupIds": ["g"], "boundElements": [{ "id": "t", "type": "text" }, { "id": "l", "type": "arrow" }] });
    Page::new(
        json!({ "elements": [shape("a", 0.0, both), words, shape("b", 300.0, json!({ "boundElements": [{ "id": "l", "type": "arrow" }] })), arrow] }),
    )
}

fn copied(page: &mut Page) -> ClipboardContent {
    testing::settle(&mut page.rt);
    page.rt.take_copy_request().expect("something was copied").content().clone()
}

fn paste(page: &mut Page, content: ClipboardContent) {
    page.rt.paste_content(content);
    testing::settle(&mut page.rt);
}

#[test]
fn elements_are_copied_as_the_old_version_does() {
    let mut page = chart();
    page.pointer(&[(50.0, 20.0)]);
    page.key("Mod+C");
    let content: Value = serde_json::from_str(copied(&mut page).text()).unwrap();
    assert_eq!(content["type"], json!("excalidraw/clipboard"));
    let ids: Vec<&Value> = content["elements"].as_array().unwrap().iter().map(|one| &one["id"]).collect();
    assert_eq!(ids, ["a", "t"]);
}

#[test]
fn copies_belong_together_and_to_nothing_else() {
    let mut page = chart();
    page.key("Mod+A");
    page.key("Mod+C");
    let content = copied(&mut page);
    page.go(600.0, 700.0);
    paste(&mut page, content);
    let all = page.elements();
    assert_eq!(all.len(), 8);
    let new = &all[4..];
    let of = |kind: &str| new.iter().find(|one| one["type"] == kind).unwrap();
    assert_eq!(of("text")["containerId"], new[0]["id"]);
    assert_eq!(
        (&of("arrow")["startBinding"]["elementId"], &of("arrow")["endBinding"]["elementId"]),
        (&new[0]["id"], &new[2]["id"])
    );
    assert_ne!((&new[0]["id"], &new[0]["groupIds"]), (&all[0]["id"], &all[0]["groupIds"]));
    assert_eq!(new[0]["groupIds"].as_array().unwrap().len(), 1);
    // Their middle is where the pointer is.
    let at = page.sketch().eye.to_sketch(crate::math::pt(600.0, 700.0));
    let (a, b) = (frame_of(&new[0]), frame_of(&new[2]));
    assert!(((a[0] + b[0] + b[2]) / 2.0 - at.x).abs() < 1.0 && (a[1] + 50.0 - at.y).abs() < 1.0, "{a:?} {b:?}");
    assert_eq!((page.picked().len(), page.sketch().edits()), (3, 1));
}

#[test]
fn elements_are_cut_out() {
    let mut page = chart();
    page.pointer(&[(350.0, 50.0)]);
    page.key("Mod+X");
    let content = copied(&mut page);
    assert_eq!(page.elements().len(), 3);
    assert_eq!(page.elements().iter().find(|one| one["type"] == "arrow").unwrap()["endBinding"], Value::Null);
    paste(&mut page, content);
    assert_eq!(page.elements().len(), 4);
}

#[test]
fn words_are_pasted_line_by_line_or_as_one() {
    let mut page = Page::empty();
    page.go(600.0, 300.0);
    paste(&mut page, ClipboardContent::new("The quay\nat night"));
    let all = page.elements();
    assert_eq!(all.iter().map(|one| one["text"].as_str().unwrap()).collect::<Vec<_>>(), ["The quay", "at night"]);
    let [x, y, w, _] = frame_of(&all[0]);
    assert!((x + w / 2.0 - 600.0).abs() < 0.1 && y < 300.0, "{all:?}");
    assert!(testing::words(&page.rt).contains("keeps the lines together"));
    let board = rune::clipboard::memory();
    board.set_text("The quay\nat night");
    page.rt.use_clipboard(&board);
    page.key("Mod+Shift+V");
    assert_eq!(page.elements().last().unwrap()["text"], json!("The quay\nat night"));
}

#[test]
fn long_words_are_broken() {
    let mut page = Page::empty();
    paste(&mut page, ClipboardContent::new("The harbour lay still that night. ".repeat(12)));
    let one = &page.elements()[0];
    assert_eq!(one["autoResize"], json!(false));
    assert!(frame_of(one)[2] <= 600.0 && one["text"].as_str().unwrap().lines().count() > 3, "{one}");
}

#[test]
fn a_picture_is_pasted_and_stored() {
    let mut page = Page::empty();
    page.go(600.0, 300.0);
    let image = ClipboardImage::from_png(png(200, 100, [200, 60, 40, 255])).unwrap();
    paste(&mut page, ClipboardContent::default().with_image(image));
    let one = &page.elements()[0];
    assert_eq!((&one["type"], frame_of(one)), (&json!("image"), [500.0, 250.0, 200.0, 100.0]));
    let content = page.sketch().read();
    let file = one["fileId"].as_str().unwrap();
    let hash = content["images"][file]["hash"].as_str().unwrap();
    assert_eq!((hash.len(), &content["images"][file]["mime"]), (64, &json!("image/png")));
    assert_eq!(content["files"], json!([hash]));
    // It is in no picture that a note shows of the sketch, as before.
    assert!(!content["preview"].as_str().unwrap().contains("<image"));
}

#[test]
fn a_large_picture_gets_half_of_the_height() {
    let mut page = Page::empty();
    let image = ClipboardImage::from_png(png(1000, 2000, [200, 60, 40, 255])).unwrap();
    paste(&mut page, ClipboardContent::default().with_image(image));
    assert_eq!(frame_of(&page.elements()[0])[2..], [225.0, 450.0]);
}

/// Answers the question for a file.
fn chosen(page: &mut Page, name: &str) {
    assert!(page.rt.file_dialog().is_some(), "it asks for a file");
    page.rt.resolve_file_dialog(Some(PathBuf::from(name))).unwrap();
    testing::settle(&mut page.rt);
}

#[test]
fn a_picture_is_chosen_and_put_down() {
    let mut page = Page::empty();
    page.key("9");
    chosen(&mut page, "300x200.png");
    assert!(page.elements().is_empty() && page.sketch().in_hand.is_some());
    page.go(400.0, 300.0);
    page.click(400.0, 300.0);
    let all = page.elements();
    assert_eq!((all.len(), frame_of(&all[0])), (1, [250.0, 200.0, 300.0, 200.0]));
    assert_eq!(page.sketch().edits(), 1);
    // The next one gets its size by hand, and keeps its sides.
    page.key("9");
    chosen(&mut page, "300x200.png");
    page.drag((700.0, 300.0), (850.0, 500.0));
    let [_, _, w, h] = frame_of(&page.elements()[1]);
    assert!((w / h - 1.5).abs() < 0.01 && w > 100.0, "{w} {h}");
}

#[test]
fn a_part_of_a_picture_can_be_cut_off() {
    let one = json!({ "id": "a", "type": "image", "x": 0, "y": 0, "width": 300, "height": 200, "fileId": "f", "status": "saved" });
    let mut page =
        Page::new(json!({ "elements": [one], "images": { "f": { "hash": "600x400.png", "mime": "image/png" } } }));
    page.double_click(600.0, 450.0);
    assert!(page.sketch().cropping.is_some());
    // The left third goes away.
    page.pointer(&[(0.0, 100.0), (50.0, 100.0), (100.0, 100.0)]);
    let one = page.elements().remove(0);
    let crop: [f64; 4] = ["x", "y", "width", "height"].map(|name| one["crop"][name].as_f64().unwrap().round());
    assert_eq!((frame_of(&one).map(f64::round), crop), ([100.0, 0.0, 200.0, 200.0], [200.0, 0.0, 400.0, 400.0]));
    // Then another part of it is moved into the frame.
    page.pointer(&[(200.0, 100.0), (230.0, 100.0), (250.0, 100.0)]);
    assert_eq!(page.elements()[0]["crop"]["x"].as_f64().unwrap().round(), 100.0);
    page.key("Enter");
    assert!(page.sketch().cropping.is_none());
}

#[test]
fn numbers_become_a_chart() {
    let mut page = Page::empty();
    page.go(600.0, 450.0);
    paste(&mut page, ClipboardContent::new("Month\tRain\nMay\t4\nJune\t8"));
    assert!(page.elements().is_empty());
    page.button("chart-bars");
    let all = page.elements();
    assert_eq!(all.iter().filter(|one| one["type"] == "rectangle").count(), 2);
    assert!(all.iter().all(|one| one["groupIds"] == all[0]["groupIds"]));
    page.key("Mod+Z");
    paste(&mut page, ClipboardContent::new("May\t4\nJune\t8"));
    page.button("chart-text");
    assert_eq!(page.elements()[0]["text"].as_str().unwrap().lines().count(), 2);
}

#[test]
fn pictures_and_drawings_are_dropped() {
    let mut page = Page::new(json!({ "elements": [shape("a", 0.0, json!({}))] }));
    page.rt.drop_files(vec!["480x320.png".into(), "100x100.png".into()], Some((900.0, 300.0)));
    testing::settle(&mut page.rt);
    let all = page.elements();
    assert_eq!(all.iter().filter(|one| one["type"] == "image").count(), 2);
    let ([x, y, w, h], next) = (frame_of(&all[1]), frame_of(&all[2]));
    assert_eq!((x + w / 2.0, y + h / 2.0), (850.0 - 500.0 + 0.0, -100.0));
    assert!(next[1] >= y + h, "below each other");
    page.rt.drop_files(vec!["words.txt".into()], Some((900.0, 300.0)));
    testing::settle(&mut page.rt);
    assert!(testing::words(&page.rt).contains("Only pictures and drawings"));
    // A file of Excalidraw takes the place of everything, and that can be undone.
    let path = std::env::temp_dir().join(format!("huangnotes-sketch-{}.excalidraw", std::process::id()));
    let file = json!({ "type": "excalidraw", "version": 2, "elements": [shape("z", 0.0, json!({}))], "appState": { "viewBackgroundColor": "#f5faff" } });
    std::fs::write(&path, file.to_string()).unwrap();
    page.rt.drop_files(vec![path.clone()], Some((900.0, 300.0)));
    testing::settle(&mut page.rt);
    std::fs::remove_file(path).unwrap();
    let content = page.sketch().read();
    assert_eq!((content["elements"].as_array().unwrap().len(), &content["background"]), (1, &json!("#f5faff")));
    page.key("Mod+Z");
    assert_eq!(page.elements().len(), 3);
}

#[test]
fn a_selection_is_copied_as_a_picture_as_svg_and_as_words() {
    let mut page = chart();
    page.pointer(&[(50.0, 20.0)]);
    page.key("Shift+Alt+C");
    let content = copied(&mut page);
    // The square, half of its line, and 10 around it.
    let (w, h) = content.image().unwrap().size();
    assert!((120..=126).contains(&w) && (120..=126).contains(&h), "{w} {h}");
    let (x, y) = page.at(50.0, 20.0);
    page.menu(x, y);
    page.choose("Copy as");
    page.choose("Copy as SVG");
    let svg = copied(&mut page).text().to_owned();
    assert!(svg.starts_with("<svg") && svg.contains(">Quay</text>") && svg.contains("@font-face"), "{}", &svg[..300]);
    page.menu(x, y);
    page.choose("Copy as");
    page.choose("Copy the words");
    assert_eq!(copied(&mut page).text(), "Quay");
}

/// Answers the question where to save with a file that is read and removed again.
fn saved(page: &mut Page, button: &str) -> Vec<u8> {
    page.button(button);
    let name = page.rt.file_dialog().expect("it asks where to save").1.file_name.clone().unwrap();
    let path = std::env::temp_dir().join(format!("huangnotes-{}-{name}", std::process::id()));
    page.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    testing::settle(&mut page.rt);
    let file = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    file
}

#[test]
fn a_sketch_is_saved_as_a_picture_with_the_drawing_in_it() {
    let mut page = chart();
    page.button("menu");
    page.choose("Save as a picture…");
    page.button("save-drawing");
    let file = saved(&mut page, "save-png");
    let scene = embed::scene_of(&file).unwrap();
    assert_eq!(scene["elements"].as_array().unwrap().len(), 4);
    page.key("Mod+Shift+E");
    let file = saved(&mut page, "save-svg");
    assert_eq!(embed::scene_of(&file).unwrap()["elements"], scene["elements"]);
}

/// The colour of a pixel.
fn pixel(file: &[u8], x: u32, y: u32) -> [u8; 4] {
    image::load_from_memory(file).unwrap().to_rgba8().get_pixel(x, y).0
}

#[test]
fn a_picture_shows_what_the_sketch_shows() {
    use huangnotes_base::tasks;
    use std::cell::RefCell;
    use std::rc::Rc;
    let made: Rc<RefCell<Vec<Vec<u8>>>> = Rc::default();
    let mut page = Page::empty();
    let own = made.clone();
    tasks::spawn(async move {
        let square = |colour: &str| json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 60, "backgroundColor": colour, "fillStyle": "solid", "strokeColor": "transparent" });
        let photo = json!({ "id": "p", "type": "image", "x": 200, "y": 0, "width": 100, "height": 60, "fileId": "f" });
        let content = json!({ "elements": [square("#ff0000"), photo], "background": "#00ff00", "images": { "f": { "hash": "100x60.png", "mime": "image/png" } } });
        for how in [
            Export::default(),
            Export { background: false, scale: 2.0, ..Export::default() },
            Export { dark: true, ..Export::default() },
        ] {
            let png = crate::to_png(&content, &how).await.unwrap();
            own.borrow_mut().push(png);
        }
        let svg = crate::to_svg(&content, &Export::default()).await;
        own.borrow_mut().push(svg.into_bytes());
    });
    testing::settle(&mut page.rt);
    let made = made.borrow();
    assert_eq!((pixel(&made[0], 60, 40), pixel(&made[0], 160, 40)), ([255, 0, 0, 255], [0, 255, 0, 255]));
    assert_eq!(pixel(&made[0], 260, 40), [120, 150, 180, 255], "the photo is in it");
    assert_eq!((pixel(&made[1], 120, 80), pixel(&made[1], 320, 80)), ([255, 0, 0, 255], [0, 0, 0, 0]));
    // A picture keeps its colours in the dark.
    assert_eq!(pixel(&made[2], 260, 40), [120, 150, 180, 255]);
    assert_ne!(pixel(&made[2], 60, 40), [255, 0, 0, 255]);
    let svg = String::from_utf8(made[3].clone()).unwrap();
    assert!(svg.contains("data:image/png;base64,") && svg.contains("fill=\"#00ff00\""));
}

/// A drawing with everything that a picture could have trouble with, 700 by 400.
fn turned() -> Value {
    let words = |id: &str, x: i32, y: i32, more: Value| {
        let mut one = json!({ "id": id, "type": "text", "x": x, "y": y, "width": 170, "height": 35, "text": "Quay at night", "originalText": "Quay at night", "fontSize": 28, "fontFamily": 5 });
        more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
        one
    };
    let photo = |id: &str, x: i32, more: Value| {
        let mut one = json!({ "id": id, "type": "image", "x": x, "y": 250, "width": 120, "height": 80, "fileId": "f", "status": "saved" });
        more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
        one
    };
    let square = json!({ "id": "s", "type": "rectangle", "x": 250, "y": 20, "width": 200, "height": 120, "angle": 0.4, "backgroundColor": "#a5d8ff",
        "opacity": 60, "seed": 3, "boundElements": [{ "id": "in", "type": "text" }] });
    json!({ "background": "#ffffff", "images": { "f": { "hash": "halves", "mime": "image/png" } }, "elements": [
        words("level", 0, 0, json!({})),
        words("turned", 0, 90, json!({ "angle": 0.5, "strokeColor": "#e03131" })),
        square,
        words("in", 265, 62, json!({ "angle": 0.4, "containerId": "s", "textAlign": "center", "verticalAlign": "middle" })),
        { "id": "above", "type": "ellipse", "x": 330, "y": 60, "width": 60, "height": 40, "backgroundColor": "#ffec99", "seed": 4 },
        photo("plain", 0, json!({})),
        photo("upright", 170, json!({ "angle": std::f64::consts::FRAC_PI_2 })),
        photo("mirrored", 340, json!({ "scale": [-1, 1] })),
        { "id": "plan", "type": "frame", "x": 500, "y": 200, "width": 150, "height": 150, "name": "Plan" },
        photo("cut", 580, json!({ "angle": 0.6, "frameId": "plan" })),
    ] })
}

/// Lets a sketch be made into a picture.
fn pictured(content: Value, how: Export) -> Vec<u8> {
    use std::cell::RefCell;
    use std::rc::Rc;
    let mut page = Page::empty();
    let made: Rc<RefCell<Vec<u8>>> = Rc::default();
    let own = made.clone();
    huangnotes_base::tasks::spawn(async move {
        *own.borrow_mut() = crate::to_png(&content, &how).await.unwrap_or_else(|error| panic!("{error:?}"));
    });
    testing::settle(&mut page.rt);
    made.take()
}

#[test]
fn turned_words_and_pictures_are_in_a_picture_too() {
    for (name, how) in
        [("turned", Export::default()), ("turned-dark", Export { dark: true, scale: 2.0, ..Export::default() })]
    {
        let png = pictured(turned(), how);
        if let Ok(folder) = std::env::var("SNAP") {
            std::fs::write(std::path::Path::new(&folder).join(format!("{name}.png")), &png).unwrap();
        }
        if name == "turned" {
            let shown = image::load_from_memory(&png).unwrap().to_rgba8();
            // The left half of the photo is red, the right one blue. The turned square begins at -14.
            let at = |x: i32, y: i32| shown.get_pixel((x + 10) as u32, (y + 24) as u32).0;
            let (red, blue) = ([220, 40, 40, 255], [40, 60, 220, 255]);
            assert_eq!((at(30, 290), at(90, 290)), (red, blue));
            assert_eq!((at(230, 260), at(230, 320)), (red, blue), "turned to the right, the left half is above");
            assert_eq!((at(370, 290), at(430, 290)), (blue, red), "mirrored");
            assert_eq!((at(640, 260), at(644, 298)), (red, blue), "in the frame");
            assert_eq!(at(655, 280), [255, 255, 255, 255], "cut off by it");
            // The yellow ellipse lies above the turned text of the square.
            assert_eq!(at(360, 80), [255, 236, 153, 255]);
            // Red letters, all over where the turned text is.
            let red_ink = |x: i32, y: i32| {
                let [r, g, _, _] = at(x, y);
                r > 180 && g < 120
            };
            let count = (0..170).flat_map(|x| (30..190).map(move |y| (x, y))).filter(|(x, y)| red_ink(*x, *y)).count();
            assert!(count > 300, "{count}");
        }
    }
}

#[test]
fn drawings_and_pictures_come_from_other_programs() {
    let mut page = Page::empty();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect width="80" height="40" fill="teal"/></svg>"#;
    paste(&mut page, ClipboardContent::new(svg));
    let content = page.sketch().read();
    let one = &content["elements"][0];
    assert_eq!((&one["type"], &frame_of(one)[2..]), (&json!("image"), &[80.0, 40.0][..]));
    assert_eq!(content["images"][one["fileId"].as_str().unwrap()]["mime"], json!("image/svg+xml"));
    // A part of a web page with a picture in it. The library fetches that.
    let html = r#"<p>The quay</p><img src="https://example.com/quay.png">"#;
    paste(&mut page, ClipboardContent::new("The quay").with_html(html));
    let all = page.elements();
    assert_eq!((all.len(), &all[1]["type"], &frame_of(&all[1])[2..]), (2, &json!("image"), &[200.0, 100.0][..]));
}

#[test]
fn a_picture_goes_from_one_sketch_to_another() {
    let one = json!({ "id": "a", "type": "image", "x": 0, "y": 0, "width": 300, "height": 200, "fileId": "f", "status": "saved",
        "crop": { "x": 0, "y": 0, "width": 300, "height": 200, "naturalWidth": 600, "naturalHeight": 400 } });
    let mut page =
        Page::new(json!({ "elements": [one], "images": { "f": { "hash": "600x400.png", "mime": "image/png" } } }));
    page.key("Mod+A");
    page.key("Mod+C");
    let content = copied(&mut page);
    let words: Value = serde_json::from_str(content.text()).unwrap();
    // As other programs take it, and with the name that the library has for it.
    assert!(words["files"]["f"]["dataURL"].as_str().unwrap().starts_with("data:image/png;base64,"));
    assert_eq!(words["files"]["f"]["hash"], json!("600x400.png"));
    let mut other = Page::empty();
    paste(&mut other, content);
    let content = other.sketch().read();
    let new = &content["elements"][0];
    assert_eq!((&new["fileId"], &new["crop"]["naturalWidth"]), (&json!("f"), &json!(600)));
    assert_eq!(content["images"]["f"]["hash"].as_str().unwrap().len(), 64, "stored in the library of the other one");
}

#[test]
fn a_link_to_an_element_is_copied() {
    let mut page = Page::new(json!({ "elements": [shape("a", 0.0, json!({})), shape("b", 300.0, json!({}))] }));
    let (x, y) = page.at(50.0, 50.0);
    page.menu(x, y);
    page.choose("Copy a link to it");
    let link = copied(&mut page).text().to_owned();
    assert_eq!(link, "http://tauri.localhost/?element=a");
    page.pointer(&[(350.0, 50.0)]);
    page.key("Mod+K");
    page.write(&link);
    page.key("Enter");
    assert_eq!(page.elements()[1]["link"], json!(link));
    assert!(testing::words(&page.rt).contains("Another element of this sketch"));
    page.button("link-open");
    assert_eq!(page.picked(), ["a"]);
    // A group has a name of its own.
    page.key("Mod+A");
    page.key("Mod+G");
    let (x, y) = page.at(50.0, 50.0);
    page.menu(x, y);
    page.choose("Copy a link to it");
    let group = page.elements()[0]["groupIds"][0].as_str().unwrap().to_owned();
    assert_eq!(copied(&mut page).text(), format!("http://tauri.localhost/?element={group}"));
}

#[test]
fn a_shape_is_kept_for_all_sketches() {
    let mut page = chart();
    page.pointer(&[(50.0, 20.0)]);
    let (x, y) = page.at(50.0, 20.0);
    page.menu(x, y);
    page.choose("Keep for all sketches");
    assert!(testing::words(&page.rt).contains("Kept."));
    // Another sketch has it, too: with a press in its middle, with a drag where it is let go.
    let other = page.rt.state.add(crate::Sketch::new(&json!({ "elements": [] }), false));
    page.show(Some(other));
    page.id = other;
    page.button("show-shapes");
    page.button("shape-0");
    let new = page.elements();
    assert_eq!((new.len(), &new[1]["text"], &new[1]["containerId"]), (2, &json!("Quay"), &new[0]["id"]));
    let around = frame_of(&new[0]);
    let middle = page.sketch().sight().center();
    assert!((around[0] + 50.0 - middle.x).abs() < 1.0 && (around[1] + 50.0 - middle.y).abs() < 1.0, "{around:?}");
    testing::wait(&mut page.rt, 1.0);
    let [x, y, w, h] = page.rect("shape-0").map(f64::from);
    page.drag((x + w / 2.0, y + h / 2.0), (300.0, 700.0));
    let at = page.sketch().eye.to_sketch(crate::math::pt(300.0, 700.0));
    let around = frame_of(&page.elements()[2]);
    assert!((around[0] + 50.0 - at.x).abs() < 1.0 && (around[1] + 50.0 - at.y).abs() < 1.0, "{around:?} {at:?}");
    assert_eq!(page.sketch().edits(), 2);

    // What is taken out of the panel can be taken back.
    page.menu(x + w / 2.0, y + h / 2.0);
    page.choose("Remove from the shapes");
    assert!(!page.has("shape-0") && testing::words(&page.rt).contains("Nothing is kept yet."));
    let undo = testing::keys(&page.rt).into_iter().rfind(|key| key.starts_with("toast-") && key.ends_with("-act"));
    testing::click(&mut page.rt, &undo.unwrap());
    testing::settle(&mut page.rt);
    assert!(page.has("shape-0"));

    // Another device keeps one.
    let value = json!({ "created": 1, "elements": [shape("z", 0.0, json!({}))] });
    page.change(move |w| {
        huangnotes_base::tasks::spawn(async move {
            let args = json!({ "key": "shape:far", "value": value });
            huangnotes_base::api::call::<Value>("setting.set", args).await.unwrap();
        });
        crate::follow_shapes(w, &["shape:far".into()], false);
    });
    page.change(|w| crate::follow_shapes(w, &["shape:far".into()], false));
    assert!(page.has("shape-1"));
}

#[test]
fn shapes_of_excalidraw_are_taken_out_of_their_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("boats.excalidrawlib");
    let picture = json!({ "id": "p", "type": "image", "x": 0, "y": 0, "width": 10, "height": 10, "fileId": "f" });
    let all = json!({ "type": "excalidrawlib", "version": 2, "libraryItems": [
        { "id": "1", "elements": [shape("a", 0.0, json!({}))] }, { "id": "2", "elements": [picture] },
        { "id": "3", "elements": [shape("b", 0.0, json!({})), shape("c", 200.0, json!({}))] }] });
    std::fs::write(&path, all.to_string()).unwrap();
    let mut page = Page::empty();
    page.rt.drop_files(vec![path.clone()], Some((600.0, 450.0)));
    testing::settle(&mut page.rt);
    let words = testing::words(&page.rt);
    assert!(words.contains("2 shapes were added. 1 with pictures were left out."), "{words}");
    assert!(page.has("shape-1") && !page.has("shape-2") && page.elements().is_empty());
    page.button("shape-1");
    assert_eq!(page.elements().len(), 2, "they are in the order of the file");
    std::fs::write(&path, "nothing").unwrap();
    page.rt.drop_files(vec![path], Some((600.0, 450.0)));
    testing::settle(&mut page.rt);
    assert!(testing::words(&page.rt).contains("There are no shapes in this file."));
}

#[test]
fn an_address_of_an_element_leads_to_it() {
    let linked = shape("a", 0.0, json!({ "link": "https://example.com/?element=b" }));
    let mut page = Page::new(json!({ "elements": [linked, shape("b", 5000.0, json!({}))] }));
    page.pointer(&[(50.0, 50.0)]);
    page.button("link-open");
    assert_eq!(page.picked(), ["b"]);
    let (x, y) = page.at(5050.0, 50.0);
    assert!((x - 600.0).abs() < 1.0 && (y - 450.0).abs() < 1.0, "{x} {y}");
    assert!(page.rt.take_url_requests().is_empty());
}
