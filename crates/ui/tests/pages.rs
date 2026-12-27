//! The page of a note with everything around its text: properties, links, history,
//! comments, how it is set, and what is inside.
mod common;

use common::*;
use huangnotes_base::face::{Face, FontFile, OwnFace};
use huangnotes_base::fonts;
use huangnotes_base::look::{Measure, Paragraphs};
use huangnotes_ui::state::session::{self, Session};
use huangnotes_ui::state::settings::{AsideTab, Indent, settings};
use huangnotes_ui::state::workspace::{View, workspace};
use rune::PointerButton;
use serde_json::{Value, json};

fn desk(title: &str, paragraphs: &[&str], meta: Value) -> (Desk, String) {
    let mut id = String::new();
    let mut desk = Desk::new(|core| {
        id = core.note("root", "text", title, meta);
        core.save(&id, doc(paragraphs));
    });
    desk.open(&id);
    (desk, id)
}

fn session<'a>(desk: &'a Desk, id: &str) -> &'a Session {
    session::find(desk.state(), id).expect("the note is open")
}

fn meta(desk: &Desk, id: &str) -> Value {
    desk.core.get(id)["meta"].clone()
}

/// Opens a tab of the panel at the side.
fn aside(desk: &mut Desk, tab: &str) {
    if !desk.has("aside") {
        desk.press("Mod+Alt+B");
    }
    desk.click(tab);
}

/// Writes into a field and goes on to the next one.
fn fill(desk: &mut Desk, key: &str, words: &str) {
    desk.click(key);
    desk.press("Mod+A");
    if words.is_empty() {
        desk.press("Delete");
    } else {
        desk.write(words);
    }
    desk.press("Tab");
}

#[test]
fn the_title_is_a_field_with_the_letters_of_the_text() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    let title = desk.here("title");
    desk.click(&title);
    desk.press("End");
    desk.write(" at dawn");
    // The tab has it at once, the library a moment later.
    assert_eq!((desk.tabs(), desk.core.get(&id)["title"].clone()), (vec!["Harbour at dawn*".into()], json!("Harbour")));
    desk.wait(0.7);
    assert_eq!(
        (desk.core.get(&id)["title"].clone(), desk.tree()),
        (json!("Harbour at dawn"), vec!["Harbour at dawn".into()])
    );
    // What was pasted with several lines becomes one.
    desk.press("Mod+A");
    desk.rt.paste("Two\nlines");
    desk.settle();
    assert_eq!(desk.value(&title), "Two lines");
    desk.press("Enter");
    assert_eq!(desk.focused(), Some(desk.page_of(&id)));
    assert_eq!(desk.core.get(&id)["title"], "Two lines");
}

#[test]
fn a_note_gets_an_icon_and_loses_it_again() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    let sign = desk.here("sign");
    desk.click(&sign);
    desk.click("icon-castle-turret");
    assert!(!desk.has("icons"));
    assert_eq!(meta(&desk, &id)["icon"], "castle-turret");
    desk.right_click(&format!("line-root/{id}"));
    desk.pick("Icon");
    desk.click("icon-none");
    assert!(meta(&desk, &id).get("icon").is_none());
}

#[test]
fn the_details_of_a_note_are_kept() {
    let (mut desk, id) = desk("Harbour", &["Some words here."], json!({}));
    aside(&mut desk, "aside-details");
    fill(&mut desk, "synopsis", "Where it begins.");
    fill(&mut desk, "aliases", "Port, Quay, Port");
    fill(&mut desk, "tags", "sea, facts");
    let kept = meta(&desk, &id);
    assert_eq!(
        (&kept["synopsis"], &kept["aliases"], &kept["tags"]),
        (&json!("Where it begins."), &json!(["Port", "Quay"]), &json!(["sea", "facts"]))
    );
    assert!(desk.shows("Characters") && desk.shows("Last edited"));
    fill(&mut desk, "tags", "");
    assert!(meta(&desk, &id).get("tags").is_none());
    // Another device changes one while nobody types there.
    desk.core.run("note.meta", json!({ "id": id, "changes": { "synopsis": "Changed." } })).unwrap();
    desk.settle();
    assert_eq!(desk.value("synopsis"), "Changed.");
}

#[test]
fn a_note_says_where_it_came_from_and_where_it_is() {
    let mut ids = [String::new(), String::new()];
    let mut desk = Desk::new(|core| {
        ids[0] = core.note("root", "text", "Clipping", json!({ "url": "https://example.com/salt" }));
        ids[1] = core.text("root", "Research", &["Notes"]);
        core.run("note.place", json!({ "id": ids[0], "parent": ids[1], "place": "last" })).unwrap();
    });
    desk.open(&ids[0]);
    aside(&mut desk, "aside-details");
    desk.click("source");
    assert_eq!(desk.rt.take_url_requests(), ["https://example.com/salt"]);
    assert!(desk.shows("Places") && desk.shows("Top level"));
    desk.click("place-1");
    assert_eq!(workspace(desk.state()).note(), Some(&ids[1][..]));
}

#[test]
fn links_lead_both_ways() {
    let mut ids = [String::new(), String::new(), String::new()];
    let mut desk = Desk::new(|core| {
        ids[0] = core.text("root", "Harbour", &["Stones."]);
        ids[1] = core.note("root", "text", "Mai", json!({}));
        let link = json!({ "type": "text", "text": "the quay", "marks": [{ "type": "link", "attrs": { "href": format!("note:{}", ids[0]) } }] });
        core.save(&ids[1], json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [link] }] }));
        ids[2] = core.text("root", "Letters", &["She waited at the Harbour all night."]);
    });
    desk.open(&ids[0]);
    aside(&mut desk, "aside-links");
    assert!(desk.shows("Linked from") && desk.shows("Mentioned in"), "{}", desk.words());
    desk.click(&format!("mentioned-in-{}", ids[2]));
    assert_eq!(workspace(desk.state()).note(), Some(&ids[2][..]));
    // The text goes to the word it was found by, with the bar for finding open.
    assert_eq!(desk.focused(), Some(format!("{}-find", desk.page_of(&ids[2]))));
    assert!(desk.shows("1 of 1"), "{}", desk.words());
    desk.open(&ids[1]);
    assert!(desk.shows("Links to"), "{}", desk.words());
    desk.click("map");
    assert_eq!(workspace(desk.state()).pane().view, View::Graph(ids[1].clone()));
}

#[test]
fn relations_read_as_sentences_from_either_end() {
    let mut ids = [String::new(), String::new()];
    let mut desk = Desk::new(|core| {
        ids = ["Mai", "Tuấn"].map(|name| core.text("root", name, &["Somebody."]));
    });
    desk.open(&ids[0]);
    aside(&mut desk, "aside-links");
    assert!(desk.shows("Nothing links here yet."));
    desk.click("relate");
    desk.write("Tuấn");
    desk.press("Enter");
    assert!(desk.shows("How are they related?"));
    desk.write("travels with");
    desk.press("Enter");
    assert!(desk.shows("Relations") && desk.shows("travels with"), "{}", desk.words());
    let relations = |desk: &Desk| {
        desk.core.run("note.connections", json!({ "id": ids[0], "mentions": false })).unwrap()["relations"].clone()
    };
    let id = relations(&desk)[0]["id"].as_str().unwrap().to_owned();
    desk.menu(&format!("relation-more-{id}"), &["Rename"]);
    desk.press("Mod+A");
    desk.write("owes money to");
    desk.press("Enter");
    assert_eq!(relations(&desk)[0]["label"], "owes money to");
    desk.click(&format!("relation-{id}"));
    assert_eq!(workspace(desk.state()).note(), Some(&ids[1][..]));
    desk.menu(&format!("relation-more-{id}"), &["Remove"]);
    assert_eq!(relations(&desk), json!([]));
}

#[test]
fn versions_are_kept_shown_and_brought_back() {
    let (mut desk, id) = desk("Harbour", &["The sea was calm.", "Nothing moved."], json!({}));
    desk.press("Mod+S");
    assert!(desk.shows("Version kept."));
    desk.choose("button", "Name it");
    assert_eq!(settings(desk.state()).aside_tab, AsideTab::History);
    let list = |desk: &Desk| desk.core.run("history.list", json!({ "id": id })).unwrap();
    let version = list(&desk)[0]["id"].as_str().unwrap().to_owned();
    desk.menu(&format!("version-more-{version}"), &["Give it a name"]);
    desk.write("First draft");
    desk.press("Enter");
    assert!(desk.shows("First draft"));

    desk.core.save(&id, doc(&["The sea was wild.", "Nothing moved.", "Then it rained."]));
    desk.settle();
    desk.click(&format!("version-{version}"));
    assert!(desk.shows("Changes since then") && desk.shows("Then it rained."), "{}", desk.words());
    desk.click("show-text");
    assert!(desk.shows("The sea was calm.") && !desk.shows("Then it rained."), "{}", desk.words());
    desk.click("bring-back");
    assert_eq!(plain(&desk.core.get(&id)), "The sea was calm.\nNothing moved.");
    assert!(desk.shows("The older version is back.") && !desk.has("bring-back"));

    desk.click(&format!("version-{version}"));
    desk.click("close-version");
    assert!(!desk.has("bring-back"));
    desk.click(&format!("version-{version}"));
    desk.menu(&format!("version-more-{version}"), &["Delete this version"]);
    assert!(!desk.has("bring-back"));
    assert!(!list(&desk).as_array().unwrap().iter().any(|one| one["id"] == version.as_str()));
    // One can also be kept from the panel, with a name at once.
    desk.click("keep-version");
    desk.write("Before the storm");
    desk.press("Enter");
    assert_eq!(list(&desk)[0]["label"], "Before the storm");
}

#[test]
fn an_earlier_version_plays_its_sound() {
    let (mut desk, id) = desk("Harbour", &["The sea was calm."], json!({}));
    let sound = desk.core.store_now("sea.ogg", b"OggS not really".to_vec()).hash;
    let figure = json!({ "type": "figure", "attrs": { "file": sound, "media": "audio" } });
    let words = |text: &str| json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] });
    desk.core.save(&id, json!({ "type": "doc", "content": [words("The sea was calm."), figure] }));
    desk.settle();
    desk.press("Mod+S");
    desk.core.save(&id, doc(&["The sea was wild."]));
    desk.settle();
    aside(&mut desk, "aside-history");
    let list = desk.core.run("history.list", json!({ "id": id })).unwrap();
    let version = list[0]["id"].as_str().unwrap().to_owned();
    desk.click(&format!("version-{version}"));
    desk.wait(0.5);
    let has = |desk: &Desk, end: &str| {
        desk.rt.elements().into_iter().any(|one| one.key.is_some_and(|key| key.ends_with(end)))
    };
    // What has changed since is marked in the words, and what is gone has its controls as well.
    assert!(desk.shows("The sea was calmwild.") && has(&desk, "controls"), "{}", desk.words());
    desk.click("show-text");
    desk.wait(0.5);
    assert!(desk.shows("The sea was calm.") && has(&desk, "controls"), "{}", desk.words());
}

#[test]
fn a_text_without_comments_says_how_to_write_one() {
    let (mut desk, _) = desk("Harbour", &["Some words."], json!({}));
    aside(&mut desk, "aside-comments");
    assert!(desk.shows("Select some text and press Ctrl+Alt+M to leave yourself a comment."), "{}", desk.words());
}

#[test]
fn only_a_text_has_comments() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.note("root", "sheet", "Budget", json!({})));
    desk.open(&id);
    aside(&mut desk, "aside-details");
    assert!(!desk.has("aside-comments") && desk.has("aside-history"));
}

#[test]
fn a_text_is_set_as_in_the_settings_until_it_has_its_own() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    let usual = session(&desk, &id).look(desk.state());
    assert_eq!(
        (usual.size, usual.leading, usual.measure, usual.paragraphs),
        (19.0, 1.7, Measure::Characters(66.0), Paragraphs::Space)
    );
    let text = desk.here("text");
    desk.click(&text);
    assert!(desk.shows("What you don't change here follows the defaults for all notes."));
    desk.rt.focus_by_role("slider", "Size");
    desk.press("ArrowRight");
    desk.press("ArrowRight");
    desk.click("look-justify");
    assert_eq!(meta(&desk, &id)["look"], json!({ "size": 21, "justify": true }));
    // One thing is as usual again, then all of it.
    desk.click("look-size-back");
    assert_eq!(meta(&desk, &id)["look"], json!({ "justify": true }));
    desk.click("look-spelling");
    assert_eq!(meta(&desk, &id)["look"], json!({ "justify": true, "spelling": false }));
    assert!(!session(&desk, &id).spelling(desk.state()).on && settings(desk.state()).spelling);
    desk.click("look-spelling-back");
    assert_eq!(meta(&desk, &id)["look"], json!({ "justify": true }));
    desk.click("look-reset");
    assert!(meta(&desk, &id).get("look").is_none());
    desk.click("look-defaults");
    assert_eq!(desk.tabs(), ["Harbour", "Settings*"]);
    assert!(!desk.has("text-panel"));
}

#[test]
fn a_text_follows_the_nearest_note_above_that_has_a_say() {
    let mut ids = [String::new(), String::new(), String::new()];
    let mut desk = Desk::new(|core| {
        ids[0] = core.note(
            "root",
            "book",
            "Book",
            json!({ "look": { "size": 21, "face": "garamond", "paragraphs": "space", "spelling": false }, "language": "vi" }),
        );
        ids[1] = core.note(&ids[0], "text", "Part", json!({ "look": { "size": 17, "inside": true } }));
        ids[2] = core.note(&ids[1], "text", "Chapter", json!({ "look": { "leading": 1.4 } }));
        core.save(&ids[2], doc(&["Words."]));
    });
    desk.press("Mod+K");
    desk.write("Chapter");
    desk.press("Enter");
    let look = session(&desk, &ids[2]).look(desk.state());
    assert_eq!(
        (look.face.name(), look.size, look.leading, look.paragraphs),
        ("EB Garamond", 17.0, 1.4, Paragraphs::Space)
    );
    let spelling = session(&desk, &ids[2]).spelling(desk.state());
    assert_eq!((spelling.on, spelling.language.as_deref()), (false, Some("vi")));
    let text = desk.here("text");
    desk.click(&text);
    assert!(desk.shows("What you don't change here follows “Part”."), "{}", desk.words());
    // Once the part keeps its settings to itself, the book has the next say.
    desk.press("Escape");
    desk.press("Mod+K");
    desk.write("Part");
    desk.press("Enter");
    let text = desk.here("text");
    desk.click(&text);
    desk.click("look-inside");
    desk.press("Escape");
    assert_eq!(desk.core.get(&ids[1])["meta"]["look"], json!({ "size": 17 }));
    desk.press("Alt+ArrowLeft");
    assert_eq!(session(&desk, &ids[2]).look(desk.state()).size, 21.0);
}

#[test]
fn texts_in_a_book_are_indented_but_not_what_is_beside_it() {
    let mut ids = [String::new(), String::new()];
    let mut desk = Desk::new(|core| {
        let book = core.note("root", "book", "Book", json!({}));
        ids[0] = core.text(&book, "Chapter", &["Words."]);
        ids[1] = core.note(&book, "text", "People", json!({ "include": false }));
    });
    for (id, title, paragraphs) in [(&ids[0], "Chapter", Paragraphs::Indent), (&ids[1], "People", Paragraphs::Space)] {
        desk.press("Mod+K");
        desk.write(title);
        desk.press("Enter");
        assert_eq!(session(&desk, id).look(desk.state()).paragraphs, paragraphs, "{title}");
    }
    assert_eq!(settings(desk.state()).indent, Indent::Books);
}

#[test]
fn the_edge_of_a_page_is_dragged_to_another_width() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    let look = session(&desk, &id).look(desk.state());
    let page = 1320.0 - 48.0 - 276.0;
    let edge = 324.0 + (page - look.text_width(page)) / 2.0 - 18.0;
    desk.rt.pointer_move(edge - 60.0, 300.0);
    desk.rt.pointer_move(edge, 300.0);
    desk.wait(0.1);
    let grip = look.text_size() * 0.468;
    // Both edges move, so five characters are ten.
    desk.drag((edge, 300.0), (edge - 5.0 * grip, 300.0));
    assert_eq!(meta(&desk, &id)["look"], json!({ "measure": 76 }));
    // The first time it can go on to all others.
    assert!(desk.shows("Only this note has the new page width."), "{}", desk.words());
    desk.choose("button", "Use it for all notes");
    assert_eq!(settings(desk.state()).measure, Measure::Characters(76.0));
    assert!(meta(&desk, &id).get("look").is_none());
    // Escape gives the old width back, and so does a double click.
    let (from, to) = ((edge - 5.0 * grip, 300.0), (edge + 60.0, 300.0));
    desk.rt.pointer_move(from.0, from.1);
    desk.wait(0.1);
    desk.rt.pointer_down(from.0, from.1);
    desk.rt.pointer_move(to.0, to.1);
    desk.rt.frame(0.02);
    assert_ne!(session(&desk, &id).look(desk.state()).measure, Measure::Characters(76.0));
    desk.press("Escape");
    desk.rt.pointer_up(to.0, to.1);
    desk.settle();
    assert_eq!(session(&desk, &id).look(desk.state()).measure, Measure::Characters(76.0));
    let before = (from.0 + 3.0 * grip, 300.0);
    desk.rt.pointer_move(from.0, from.1);
    desk.wait(0.5);
    desk.drag(from, before);
    assert_eq!(meta(&desk, &id)["look"], json!({ "measure": 70 }));
    desk.wait(1.0);
    for _ in 0..2 {
        desk.rt.pointer_down(before.0, before.1);
        desk.rt.pointer_up(before.0, before.1);
    }
    desk.settle();
    assert!(meta(&desk, &id).get("look").is_none(), "{}", meta(&desk, &id));
}

fn georgia() -> OwnFace {
    let file = FontFile { file: "ab".repeat(32), weight: [400.0, 400.0], italic: false };
    OwnFace { name: "Georgia".into(), scale: 1.02, sans: false, loose: true, files: vec![file] }
}

#[test]
fn a_typeface_is_tried_out_and_chosen() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    let here = json!([{ "name": "Georgia", "scale": 1.02, "loose": true }, { "name": "Cambria", "scale": 1 }]);
    desk.core.answer("font.list", move |_| Ok(here.clone()));
    // Its maker doesn't allow a copy, so it stays on this computer.
    desk.core.answer("font.take", |_| Ok(json!([])));
    let text = desk.here("text");
    desk.click(&text);
    desk.click("look-face");
    assert!(desk.shows("Included") && desk.shows("On this computer") && desk.shows("Cambria"), "{}", desk.words());
    desk.press("ArrowDown");
    desk.wait(0.1);
    assert_eq!(session(&desk, &id).look(desk.state()).face.name(), "Source Serif");
    assert!(meta(&desk, &id).get("look").is_none());
    // The pointer does the same after a moment, so that nothing flickers on its way.
    let elements = desk.rt.elements();
    let garamond = elements.iter().find(|e| e.role == "option" && e.label.as_deref() == Some("EB Garamond"));
    let [x, y, width, height] = garamond.unwrap().rect;
    desk.rt.pointer_move(x + width / 2.0, y + height / 2.0);
    desk.wait(0.05);
    assert_eq!(session(&desk, &id).look(desk.state()).face.name(), "Source Serif");
    desk.wait(0.2);
    assert_eq!(session(&desk, &id).look(desk.state()).face.name(), "EB Garamond");
    // Without a choice everything is as before.
    desk.press("Escape");
    assert_eq!(session(&desk, &id).look(desk.state()).face.name(), "Literata");
    desk.click("look-face");
    desk.write("geor");
    desk.press("Enter");
    let kept = meta(&desk, &id)["look"]["face"].clone();
    assert_eq!((&kept["name"], &kept["files"], &kept["loose"]), (&json!("Georgia"), &json!([]), &json!(true)));
    assert!(desk.shows("Georgia can't be copied, so it stays on this computer."), "{}", desk.words());
}

#[test]
fn a_typeface_goes_into_the_library_only_if_all_of_it_can_be_read() {
    let own: Vec<&[u8]> = fonts::files("Vollkorn").map(|style| style.bytes).take(2).collect();
    for (second, goes) in [(own[1], 2), (&b"no font"[..], 0)] {
        let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
        let files = [own[0], second].map(|bytes| desk.core.store_now("font.woff2", bytes.to_vec()).hash);
        let files = json!(files.map(|hash| json!({ "file": hash, "weight": [400, 400], "italic": false })));
        desk.core.answer("font.list", |_| Ok(json!([{ "name": "Georgia", "scale": 1 }])));
        desk.core.answer("font.take", move |_| Ok(files.clone()));
        let text = desk.here("text");
        desk.click(&text);
        desk.click("look-face");
        desk.write("geor");
        desk.press("Enter");
        desk.wait(3.0);
        let face = &meta(&desk, &id)["look"]["face"];
        assert_eq!((&face["name"], face["files"].as_array().unwrap().len()), (&json!("Georgia"), goes));
    }
}

#[test]
fn the_typeface_of_all_notes_goes_along_to_other_devices() {
    let mut desk = Desk::new(|core| {
        core.run("local.set", json!({ "key": "interface", "value": { "face": "garamond", "size": 23, "gone": 1 } }))
            .unwrap();
    });
    assert_eq!((settings(desk.state()).face.name(), settings(desk.state()).size), ("EB Garamond", 23.0));
    // Another device has chosen one.
    let own = Face::Own(georgia());
    desk.core.run("setting.set", json!({ "key": "typeface", "value": own.write() })).unwrap();
    desk.settle();
    assert_eq!(settings(desk.state()).face, own);
    // A newer version may know typefaces that this one doesn't.
    desk.core.run("setting.set", json!({ "key": "typeface", "value": "baskerville" })).unwrap();
    desk.settle();
    assert_eq!(settings(desk.state()).face, own);
}

#[test]
fn notes_inside_are_listed_below_the_text() {
    let mut ids = [String::new(), String::new()];
    let mut desk = Desk::new(|core| {
        ids[0] = core.text("root", "Research", &["About salt."]);
        ids[1] = core.text(&ids[0], "Letters", &["Dear Mai"]);
        core.note(&ids[0], "sheet", "Prices", json!({}));
    });
    desk.open(&ids[0]);
    assert!(desk.shows("2 notes inside"), "{}", desk.words());
    desk.menu("new-inside", &["Note"]);
    assert_eq!(desk.core.inside(&ids[0]).len(), 3);
    desk.open(&ids[0]);
    desk.click(&format!("inside-{}", ids[1]));
    assert_eq!(workspace(desk.state()).note(), Some(&ids[1][..]));
    // The way back is above the text.
    let crumb = format!("{}-{}", desk.here("crumb"), ids[0]);
    desk.click(&crumb);
    assert_eq!(workspace(desk.state()).note(), Some(&ids[0][..]));
}

#[test]
fn a_page_has_a_menu_for_its_note() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    let more = desk.here("more");
    desk.click(&more);
    let labels: Vec<String> =
        desk.state().menu.as_ref().unwrap().labels().iter().map(|label| (*label).to_owned()).collect();
    assert_eq!(labels[..2], ["Show connections", "Keep a version"]);
    assert!(
        ["Rename", "Icon", "Move to", "Export", "Move to trash"]
            .iter()
            .all(|label| labels.iter().any(|one| one == label)),
        "{labels:?}"
    );
    desk.pick("Rename");
    assert_eq!(desk.focused(), Some(desk.here("title")));
    desk.menu(&more, &["Move to trash"]);
    assert_eq!(desk.core.get(&id)["trashed"], true);
}

#[test]
fn the_line_below_a_text_counts() {
    let (mut desk, id) = desk("Harbour", &["Some words here."], json!({ "goal": 1200 }));
    assert!(desk.shows("3 words") && desk.shows(" / 1,200"), "{}", desk.words());
    let page = desk.page_of(&id);
    desk.click(&page);
    desk.press("Mod+Home");
    desk.press("Mod+Shift+ArrowRight");
    desk.wait(0.3);
    assert!(desk.shows("1 of 3 words"), "{}", desk.words());
}

#[test]
fn what_an_older_version_can_not_edit_is_said() {
    let (mut desk, id) = desk("Harbour", &["Some words."], json!({}));
    desk.core.run("note.remove", json!({ "id": id, "parent": "root" })).unwrap();
    desk.settle();
    // What is in the trash can be read, not written.
    let page = desk.page_of(&id);
    desk.click(&page);
    desk.write("More");
    desk.wait(1.0);
    assert!(desk.core.calls("note.save").is_empty());
    let (x, y) = desk.middle(&desk.page_of(&id));
    desk.rt.button_down(x, y, PointerButton::Middle);
    desk.rt.button_up(x, y, PointerButton::Middle);
    desk.settle();
    assert_eq!(plain(&desk.core.get(&id)), "Some words.");
}
