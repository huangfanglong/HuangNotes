//! What is written gets to the library, and nothing of it is ever lost.
mod common;

use common::*;
use huangnotes_base::types::{Changes, Event};
use huangnotes_ui::state::session;
use serde_json::json;

fn desk(paragraphs: &[&str]) -> (Desk, String) {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.text("root", "Harbour", paragraphs));
    desk.open(&id);
    (desk, id)
}

/// Puts the caret at the end of the text.
fn enter_text(desk: &mut Desk, id: &str) {
    desk.enter_text(id);
}

fn text(desk: &Desk, id: &str) -> String {
    desk.text(id)
}

fn stored(desk: &Desk, id: &str) -> String {
    plain(&desk.core.get(id))
}

fn session<'a>(desk: &'a Desk, id: &str) -> &'a session::Session {
    session::find(desk.state(), id).expect("the note is open")
}

#[test]
fn a_text_is_saved_a_moment_after_the_last_letter() {
    let (mut desk, id) = desk(&["Old."]);
    let base = desk.core.get(&id)["hash"].clone();
    enter_text(&mut desk, &id);
    desk.write(" N");
    desk.wait(0.4);
    desk.write("ew.");
    desk.wait(0.4);
    assert!(desk.core.calls("note.save").is_empty());
    desk.wait(0.4);
    let saves = desk.core.calls("note.save");
    assert_eq!((saves.len(), &saves[0]["base"]), (1, &base));
    assert_eq!(stored(&desk, &id), "Old. New.");
    assert!(!session(&desk, &id).dirty());
}

#[test]
fn writing_without_a_pause_is_saved_as_well() {
    let (mut desk, id) = desk(&[""]);
    enter_text(&mut desk, &id);
    for _ in 0..16 {
        desk.write("a");
        desk.wait(0.25);
    }
    let saves = desk.core.calls("note.save").len();
    assert!((1..=2).contains(&saves), "{saves}");
}

#[test]
fn what_could_not_be_saved_is_kept_and_tried_again() {
    let (mut desk, id) = desk(&["Old."]);
    desk.core.fail("note.save", "The disk is full.");
    enter_text(&mut desk, &id);
    desk.write(" Precious.");
    desk.wait(1.0);
    assert!(desk.shows("Not saved yet: The disk is full. Trying again."), "{}", desk.words());
    assert!(session(&desk, &id).dirty());
    assert_eq!(plain(&desk.core.draft(&id).unwrap()), "Old. Precious.");

    desk.core.heal("note.save");
    desk.wait(5.2);
    assert_eq!(stored(&desk, &id), "Old. Precious.");
    assert!(desk.core.draft(&id).is_none());
    assert!(!desk.shows("Not saved yet"));
}

#[test]
fn what_could_not_be_saved_survives_a_closed_window() {
    let (mut desk, id) = desk(&["Old."]);
    desk.core.fail("note.save", "The disk is full.");
    enter_text(&mut desk, &id);
    desk.write(" Precious.");
    desk.wait(1.0);
    desk.core.heal("note.save");
    let desk = desk.again();
    assert_eq!(text(&desk, &id), "Old. Precious.");
    assert_eq!(stored(&desk, &id), "Old. Precious.");
    assert!(desk.core.draft(&id).is_none());
}

#[test]
fn no_plain_copy_of_a_protected_note_stays_behind() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| {
        id = core.text("root", "Diary", &["Old."]);
        core.run("protect.set", json!({ "password": "eight letters" })).unwrap();
        core.run("protect.note", json!({ "id": id, "on": true })).unwrap();
    });
    desk.open(&id);
    desk.core.fail("note.save", "The disk is full.");
    enter_text(&mut desk, &id);
    desk.write(" Secret.");
    desk.wait(1.0);
    assert!(session(&desk, &id).dirty());
    assert!(desk.core.calls("draft.set").is_empty() && desk.core.draft(&id).is_none());
}

#[test]
fn both_texts_are_kept_when_another_device_wrote_meanwhile() {
    let (mut desk, id) = desk(&["Mine to write.", "Theirs to write."]);
    enter_text(&mut desk, &id);
    desk.press("Mod+Home");
    desk.write("Now ");
    // It arrives while the letters are still unsaved.
    desk.core.save(&id, doc(&["Mine to write.", "Theirs to write. They did."]));
    desk.settle();
    desk.wait(1.0);
    assert_eq!(stored(&desk, &id), "Now Mine to write.\nTheirs to write. They did.");
    assert_eq!(text(&desk, &id), "Now Mine to write.\nTheirs to write. They did.");
    assert!(!session(&desk, &id).dirty());
}

#[test]
fn what_another_device_writes_shows_at_once() {
    let (mut desk, id) = desk(&["One line."]);
    let before = session(&desk, &id).version;
    desk.core.save(&id, doc(&["One line.", "From another device."]));
    desk.settle();
    assert_eq!(text(&desk, &id), "One line.\nFrom another device.");
    assert_eq!(session(&desk, &id).version, before + 1);
}

#[test]
fn the_echo_of_a_save_changes_nothing() {
    let (mut desk, id) = desk(&["One line."]);
    enter_text(&mut desk, &id);
    desk.write(" Mine.");
    let before = session(&desk, &id).version;
    desk.wait(1.0);
    assert_eq!(session(&desk, &id).version, before);
    // So everything can still be undone.
    desk.press("Mod+Z");
    assert_ne!(text(&desk, &id), "One line. Mine.");
}

#[test]
fn two_devices_with_the_same_words_are_said_so() {
    let (mut desk, id) = desk(&["The sea was calm."]);
    enter_text(&mut desk, &id);
    desk.press("Mod+Shift+Home");
    desk.write("The sea was wild.");
    desk.core.save(&id, doc(&["The sea was green."]));
    desk.settle();
    desk.wait(1.0);
    assert!(desk.shows("Another device changed the same words. Its version is in the history."), "{}", desk.words());
}

#[test]
fn what_is_typed_after_the_title_of_a_new_note_stays() {
    let mut desk = Desk::new(|_| {});
    desk.press("Mod+N");
    let title = desk.here("title");
    assert_eq!(desk.focused().as_deref(), Some(&title[..]));
    // The title is saved, and the note read again, while the text is being typed.
    desk.core.hold("note.rename");
    desk.core.hold("note.get");
    desk.write("A new title");
    desk.press("Enter");
    desk.write("The first words");
    desk.wait(0.8);
    desk.core.release("note.rename");
    desk.settle();
    desk.core.release("note.get");
    desk.settle();
    desk.write(" are written at once.");
    desk.wait(1.0);
    let id = desk.core.calls("note.save")[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(text(&desk, &id), "The first words are written at once.");
    let note = desk.core.get(&id);
    assert_eq!((plain(&note), &note["title"]), ("The first words are written at once.".into(), &json!("A new title")));
    assert_eq!((desk.value(&title), desk.tabs()), ("A new title".into(), vec!["A new title*".to_owned()]));
}

#[test]
fn what_is_typed_stays_when_a_property_changes() {
    let (mut desk, id) = desk(&["One line."]);
    enter_text(&mut desk, &id);
    desk.write(" Typed before.");
    let sign = desk.here("sign");
    desk.click(&sign);
    desk.click("icon-house");
    enter_text(&mut desk, &id);
    desk.write(" And after.");
    assert_eq!(text(&desk, &id), "One line. Typed before. And after.");
    desk.wait(1.0);
    assert_eq!(stored(&desk, &id), "One line. Typed before. And after.");
    assert_eq!(desk.core.get(&id)["meta"]["icon"], "house");
    (0..20).for_each(|_| desk.press("Mod+Z"));
    assert_eq!(text(&desk, &id), "One line.");
}

#[test]
fn two_pages_with_the_same_note_stay_the_same() {
    let (mut desk, id) = desk(&["One line."]);
    let beside = desk.here("beside");
    desk.click(&beside);
    let keys: Vec<String> = desk.texts(&id).iter().map(|text| text.key()).collect();
    assert_eq!(keys.len(), 2);
    let mut write = |at: usize, words: &str| {
        desk.click(&keys[at]);
        desk.press("Mod+End");
        desk.write(words);
    };
    write(0, " Left.");
    write(1, " Right.");
    desk.wait(1.0);
    assert_eq!(stored(&desk, &id), "One line. Left. Right.");
    let read = |text: &huangnotes_editor::page::Text| plain(&json!({ "content": text.read() }));
    assert!(desk.texts(&id).into_iter().all(|text| read(text) == "One line. Left. Right."));
}

#[test]
fn leaving_the_window_or_the_title_saves_at_once() {
    let (mut desk, id) = desk(&["Old."]);
    enter_text(&mut desk, &id);
    desk.write(" New");
    assert_eq!(stored(&desk, &id), "Old.");
    desk.rt.window_focus(false);
    desk.settle();
    assert_eq!(stored(&desk, &id), "Old. New");
    desk.rt.window_focus(true);
    let title = desk.here("title");
    desk.click(&title);
    desk.press("End");
    desk.write("!");
    let kept = |desk: &Desk| desk.core.get(&id)["title"].as_str().unwrap().ends_with('!');
    assert!(!kept(&desk));
    enter_text(&mut desk, &id);
    assert!(kept(&desk));
}

#[test]
fn everything_is_saved_before_the_window_closes() {
    let (mut desk, id) = desk(&["Old."]);
    enter_text(&mut desk, &id);
    desk.write(" Last words.");
    desk.click("close");
    assert_eq!(stored(&desk, &id), "Old. Last words.");
    let calls = desk.core.calls("app.close");
    assert_eq!(calls.len(), 1);
    assert!(desk.core.calls("local.set").iter().any(|args| args["value"]["tabs"] == json!([id])));
}

#[test]
fn a_note_that_is_gone_is_said_to_be() {
    let (mut desk, id) = desk(&["Old."]);
    desk.core.run("note.remove", json!({ "id": id, "parent": "root" })).unwrap();
    desk.settle();
    assert!(desk.shows("This note is in the trash, 15 days left."), "{}", desk.words());
    desk.click("restore");
    assert!(!desk.shows("in the trash"));
    desk.core.run("note.remove", json!({ "id": id, "parent": "root" })).unwrap();
    desk.core.run("trash.purge", json!({ "id": id })).unwrap();
    desk.settle();
    assert!(desk.shows("This note is no longer in the library"), "{}", desk.words());
}

#[test]
fn events_are_taken_in_after_a_pause_too() {
    let (mut desk, id) = desk(&["Old."]);
    // As after a lost connection: something changed, and nobody knows what.
    desk.core.answer("note.save", |_| Err(huangnotes_base::CallError::new("test", "unused")));
    desk.core.tell(Event::Changes(Changes { everything: true, synced: true, ..Changes::default() }));
    desk.settle();
    assert_eq!((text(&desk, &id), desk.tree()), ("Old.".into(), vec!["Harbour".to_owned()]));
}
