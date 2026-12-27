//! The editors in the window: what is written in them gets to the library, and notes show
//! and find each other.
mod common;

use common::*;
use huangnotes_base::spelling::pretend;
use huangnotes_base::testing::keys;
use huangnotes_ui::state::settings::change;
use huangnotes_ui::state::workspace::{View, workspace};
use rune::spell::with_test_misspelled;
use serde_json::{Value, json};

fn note(desk: &Desk) -> Option<String> {
    workspace(desk.state()).note().map(str::to_owned)
}

fn marked(text: &str, kind: &str, attrs: Value) -> Value {
    json!({ "type": "text", "text": text, "marks": [{ "type": kind, "attrs": attrs }] })
}

fn paragraph(content: Vec<Value>) -> Value {
    json!({ "type": "paragraph", "content": content })
}

fn words(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn whole(blocks: Vec<Value>) -> Value {
    json!({ "type": "doc", "content": blocks })
}

#[test]
fn markdown_becomes_what_it_means_and_is_stored_like_that() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.text("root", "Harbour", &[""]));
    desk.open(&id);
    desk.enter_text(&id);
    desk.write("## Boats");
    desk.press("Enter");
    desk.write("- an **old** one");
    desk.wait(1.0);
    let content = desk.core.get(&id)["content"]["content"].clone();
    assert_eq!((&content[0]["type"], &content[0]["attrs"]["level"]), (&json!("heading"), &json!(2)));
    let item = &content[1]["content"][0]["content"][0]["content"];
    assert_eq!((&item[1]["text"], &item[1]["marks"][0]["type"]), (&json!("old"), &json!("bold")));
}

#[test]
fn a_sheet_is_made_inside_a_text_and_shown_there() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.text("root", "Harbour", &["Costs"]));
    desk.open(&id);
    desk.enter_text(&id);
    desk.press("Enter");
    desk.write("/spread");
    desk.press("Enter");
    desk.wait(1.0);
    assert_eq!(desk.core.inside(&id), ["Sheet"]);
    let sheet = desk.core.run("tree.children", json!({ "parent": id })).unwrap()[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(desk.core.get(&id)["content"]["content"][1]["attrs"]["note"], json!(sheet));
    assert!(!desk.core.get(&sheet)["meta"]["include"].as_bool().unwrap(), "it isn't part of the manuscript");
    // It opens beside the text, and what is written there shows in the text.
    desk.click("embed-open");
    assert_eq!(note(&desk).as_ref(), Some(&sheet));
    let canvas = desk.middle_of("canvas", 1);
    desk.click_at(canvas);
    desk.press("Mod+Home");
    desk.write("Rope");
    desk.press("Enter");
    desk.wait(1.0);
    assert!(desk.core.get(&sheet)["content"].to_string().contains("Rope"));
    let shown = desk.rt.elements().into_iter().filter(|e| e.text.as_deref() == Some("Rope")).count();
    assert!(shown >= 2, "in the sheet and in the text: {}", desk.words());
}

#[test]
fn every_kind_of_note_opens_in_its_editor_and_is_saved() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        for kind in ["sheet", "mindmap", "map", "sketch"] {
            ids.push(core.note("root", kind, &format!("A {kind}"), json!({})));
        }
    });
    for (id, kind) in ids.iter().zip(["sheet", "mindmap", "map", "sketch"]) {
        desk.open(id);
        desk.wait(0.3);
        let canvas = desk.middle("canvas");
        match kind {
            "sheet" => {
                desk.click_at(canvas);
                desk.write("12");
                desk.press("Enter");
            }
            "mindmap" => {
                desk.click_at(canvas);
                desk.write("The ferry");
                desk.press("Enter");
            }
            "map" => {
                desk.double_click_at((canvas.0 + 120.0, canvas.1 + 80.0));
                desk.write("A thought");
                desk.click_at((canvas.0 - 200.0, canvas.1 - 150.0));
            }
            _ => {
                desk.click_at(canvas);
                desk.press("r");
                desk.drag(canvas, (canvas.0 + 120.0, canvas.1 + 90.0));
            }
        }
        desk.wait(1.5);
        let content = desk.core.get(id)["content"].to_string();
        let wanted = match kind {
            "sheet" => "12",
            "mindmap" => "The ferry",
            "map" => "A thought",
            _ => "rectangle",
        };
        assert!(content.contains(wanted), "{kind}: {content}");
    }
}

/// Whether a word is marked in what is being written into a new note of this kind.
fn marks_words(desk: &mut Desk, parent: &str, kind: &str, words: &str) -> bool {
    let id = desk.core.note(parent, kind, &format!("{kind} {words}"), json!({}));
    desk.go(&id);
    desk.wait(0.3);
    let canvas = desk.middle("canvas");
    if kind == "map" {
        desk.double_click_at((canvas.0 + 120.0, canvas.1 + 80.0));
    } else {
        desk.click_at(canvas);
    }
    desk.write(words);
    assert!(desk.rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|text| text.contains(words))), "{kind}");
    let marked = desk.rt.accessibility_tree().nodes.iter().any(|(_, node)| node.is_spelling_error());
    desk.press("Enter");
    marked
}

#[test]
fn misspelled_words_are_marked_in_every_kind_of_note() {
    // On a computer with an English dictionary, in which the first word never is.
    pretend(&["en-US"]);
    let _guard = with_test_misspelled(|text| text.find(' ').map(|end| (0, end)).into_iter().collect());
    let (mut quiet, wrong, other) = (String::new(), "Recieved leters", "Những lá thư cuối cùng");
    let mut desk = Desk::new(|core| {
        quiet = core.note("root", "book", "Book", json!({ "look": { "spelling": false } }));
    });
    for kind in ["sheet", "mindmap", "map"] {
        assert!(marks_words(&mut desk, "root", kind, wrong), "{kind}");
        assert!(!marks_words(&mut desk, "root", kind, other), "{kind}: there is no dictionary for it");
        assert!(!marks_words(&mut desk, "root", kind, "Hương recieved it"), "{kind}: a name isn't a mistake");
        assert!(!marks_words(&mut desk, &quiet, kind, wrong), "{kind}: the book doesn't want it");
        change(&mut desk.rt.state, |all| all.spelling = false);
        assert!(!marks_words(&mut desk, "root", kind, wrong), "{kind}: nobody wants it");
        change(&mut desk.rt.state, |all| all.spelling = true);
    }
}

#[test]
fn a_note_is_linked_and_followed() {
    let (mut id, mut other) = (String::new(), String::new());
    let mut desk = Desk::new(|core| {
        other = core.text("root", "Inês", &["She came by sea."]);
        id = core.text("root", "Harbour", &["Ask "]);
    });
    desk.open(&id);
    desk.enter_text(&id);
    desk.write("@inê");
    desk.press("Enter");
    desk.wait(1.0);
    let link = desk.core.get(&id)["content"]["content"][0]["content"][1].clone();
    assert_eq!((&link["text"], &link["marks"][0]["attrs"]["href"]), (&json!("Inês"), &json!(format!("note:{other}"))));
    // The pointer on it shows what it leads to, a press with Control goes there.
    let place = desk.letter(&id, 6);
    desk.rt.pointer_move(place.0, place.1);
    desk.wait(0.6);
    assert!(desk.shows("She came by sea."), "{}", desk.words());
    desk.hold("Mod");
    desk.click_at(place);
    desk.hold("");
    assert_eq!(note(&desk), Some(other));
}

#[test]
fn a_new_person_is_made_while_writing() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        let book = core.note("root", "book", "The Ferry", json!({}));
        let chapter = core.text(&book, "One", &[""]);
        let shelf = core.note(&book, "text", "People", json!({ "include": false }));
        core.text(&shelf, "Mai", &["x"]);
        ids = vec![book, chapter, shelf];
    });
    desk.core.run("tree.children", json!({ "parent": ids[0] })).unwrap();
    desk.open(&ids[0]);
    desk.wait(0.5);
    desk.go(&ids[1]);
    desk.enter_text(&ids[1]);
    desk.write("@Old Tom");
    desk.press("Enter");
    desk.write(" waited.");
    desk.wait(1.0);
    assert_eq!(desk.core.inside(&ids[2]), ["Mai", "Old Tom"]);
    assert_eq!(plain(&desk.core.get(&ids[1])), "Old Tom waited.");
}

#[test]
fn a_line_of_the_tree_is_dropped_into_a_text() {
    let (mut id, mut other) = (String::new(), String::new());
    let mut desk = Desk::new(|core| {
        other = core.text("root", "Inês", &["x"]);
        id = core.text("root", "Harbour", &["Ask her."]);
    });
    desk.open(&id);
    let (from, to) = (desk.middle(&format!("line-root/{other}")), desk.letter(&id, 5));
    desk.drag(from, to);
    desk.wait(1.0);
    let content = &desk.core.get(&id)["content"]["content"][0]["content"];
    assert_eq!(content[1]["marks"][0]["attrs"]["href"], json!(format!("note:{other}")));
    assert_eq!(plain(&desk.core.get(&id)), "Ask Inêsher.");
}

#[test]
fn a_search_goes_to_the_words() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| {
        let long: Vec<String> = (0..80).map(|i| format!("Line {i} of many.")).collect();
        let mut all: Vec<&str> = long.iter().map(String::as_str).collect();
        all.push("Nobody had lit the lighthouse.");
        id = core.text("root", "Harbour", &all);
        core.text("root", "Other", &["Nothing."]);
    });
    desk.press("Mod+Shift+F");
    desk.write("lighthouse");
    desk.wait(0.5);
    desk.click(&format!("found-{id}"));
    desk.wait(0.5);
    assert_eq!(note(&desk), Some(id));
    assert!(desk.shows("1 of 1"), "{}", desk.words());
    assert!(desk.shows("Nobody had lit the lighthouse."), "it is in sight: {}", desk.words());
}

#[test]
fn comments_and_headings_lead_to_their_place() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| {
        id = core.note("root", "text", "Harbour", json!({}));
        let mut blocks: Vec<Value> = (0..60).map(|i| paragraph(vec![words(&format!("Line {i}."))])).collect();
        blocks.push(json!({ "type": "heading", "attrs": { "level": 2 }, "content": [words("The pier")] }));
        blocks.push(paragraph(vec![
            marked("Which boat", "comment", json!({ "id": "c1", "text": "The old one", "at": 1 })),
            words("?"),
        ]));
        core.save(&id, whole(blocks));
    });
    desk.open(&id);
    desk.press("Mod+Alt+B");
    desk.click("aside-comments");
    assert!(desk.shows("The old one") && !desk.shows("Line 59."));
    desk.click("comment-c1");
    desk.wait(0.3);
    assert!(desk.shows("Line 59.") || desk.shows("Which boat"), "{}", desk.words());
}

#[test]
fn quotes_are_printed_as_the_settings_say() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| {
        core.run("local.set", json!({ "key": "interface", "value": { "quotes": "german", "dashes": false } })).unwrap();
        id = core.text("root", "Hafen", &[""]);
    });
    desk.open(&id);
    desk.enter_text(&id);
    desk.write("Er sagte \"gut\" -- mehr nicht.");
    assert_eq!(desk.text(&id), "Er sagte „gut“ -- mehr nicht.");
}

#[test]
fn connections_are_a_graph_that_can_be_walked() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        let a = core.text("root", "Harbour", &["x"]);
        let b = core.text("root", "Inês", &["y"]);
        core.run("relation.add", json!({ "from": b, "to": a, "label": "lives at" })).unwrap();
        ids = vec![a, b];
    });
    desk.open(&ids[0]);
    desk.press("Mod+Alt+B");
    desk.click("aside-links");
    desk.click("map");
    desk.wait(1.0);
    assert!(matches!(&workspace(desk.state()).pane().view, View::Graph(id) if *id == ids[0]), "{}", desk.words());
    assert!(desk.shows("Inês") && desk.shows("lives at"), "{}", desk.words());
}

#[test]
fn a_sketch_takes_the_keyboard_and_can_only_be_looked_at_in_the_trash() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.note("root", "sketch", "The harbour", json!({})));
    desk.open(&id);
    desk.wait(0.3);
    let (x, y) = desk.middle("canvas");
    // From the title it goes on into the sketch, which has a key for each of its tools.
    let title = desk.here("title");
    desk.click(&title);
    desk.press("Enter");
    desk.press("r");
    desk.drag((x, y), (x + 120.0, y + 90.0));
    desk.wait(1.5);
    let shapes = |desk: &Desk| desk.core.get(&id)["content"]["elements"].as_array().map_or(0, Vec::len);
    assert_eq!(shapes(&desk), 1, "{}", desk.core.get(&id)["content"]);

    desk.core.run("note.remove", json!({ "id": id, "parent": "root" })).unwrap();
    desk.wait(0.5);
    assert!(desk.shows("This note is in the trash, 15 days left."), "{}", desk.words());
    let (x, y) = desk.middle("canvas");
    desk.click_at((x + 40.0, y + 40.0));
    desk.press("Mod+a");
    desk.press("Delete");
    desk.wait(1.5);
    assert_eq!(shapes(&desk), 1);
}

#[test]
fn a_shape_is_kept_for_every_sketch_on_every_device() {
    let square = json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 160, "backgroundColor": "#a5d8ff" });
    let (mut first, mut second) = (String::new(), String::new());
    let mut desk = Desk::new(|core| {
        first = core.note("root", "sketch", "The harbour", json!({}));
        core.save(&first, json!({ "type": "sketch", "elements": [square] }));
        second = core.note("root", "sketch", "The quay", json!({}));
    });
    desk.open(&first);
    desk.wait(0.5);
    let (x, y) = desk.middle("canvas");
    desk.rt.pointer_move(x, y);
    desk.rt.secondary_down(x, y);
    desk.rt.secondary_up(x, y);
    desk.settle();
    desk.pick("Keep for all sketches");
    desk.wait(0.5);
    let kept = desk.core.run("setting.list", json!({ "begin": "shape:" })).unwrap();
    assert_eq!(kept.as_array().unwrap().len(), 1, "{kept}");

    desk.open(&second);
    desk.wait(0.5);
    let key = |desk: &Desk, end: &str| keys(&desk.rt).into_iter().rfind(|key| key.ends_with(end));
    let show = key(&desk, "-show-shapes").unwrap();
    desk.click(&show);
    let shape = key(&desk, "-shape-0").unwrap();
    desk.click(&shape);
    desk.wait(1.5);
    assert_eq!(desk.core.get(&second)["content"]["elements"].as_array().unwrap().len(), 1);
    // Another device has kept one.
    assert_eq!(key(&desk, "-shape-1"), None);
    let far = json!({ "created": 1, "elements": [square] });
    desk.core.run("setting.set", json!({ "key": "shape:far", "value": far })).unwrap();
    desk.wait(0.5);
    assert!(key(&desk, "-shape-1").is_some());
    // Not every setting is given away like this.
    for begin in ["protection:", "goal", ""] {
        assert!(desk.core.run("setting.list", json!({ "begin": begin })).is_err(), "{begin}");
    }
}
