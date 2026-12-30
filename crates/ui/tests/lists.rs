//! Lists of notes: the last ones, the trash, the switcher, and the dialogs that ask for
//! files or notes.
mod common;

use common::*;
use huangnotes_ui::state::workspace::{View, workspace};
use serde_json::json;

fn note(desk: &Desk) -> Option<String> {
    workspace(desk.state()).note().map(str::to_owned)
}

#[test]
fn an_empty_library_shows_how_to_begin() {
    let mut desk = Desk::new(|_| {});
    assert!(desk.shows("No notes yet") && desk.shows("Bring in what you have"));
    desk.click("begin-import");
    assert!(desk.has("import"));
    desk.press("Escape");
    desk.click("begin-sync");
    assert!(desk.shows("Choose where your notes meet."));
    desk.press("Mod+W");
    desk.click("begin-note");
    assert_eq!(desk.core.inside("root").len(), 1);
}

#[test]
fn the_last_notes_are_a_key_away() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        ids = ["Mai", "Harbour", "Tides"].map(|title| core.text("root", title, &["Words."])).to_vec();
    });
    assert!(desk.shows("Today"));
    // The caret is in the field already.
    desk.write("har");
    assert!(desk.shows("Notes with this in the title"), "{}", desk.words());
    desk.press("Enter");
    assert_eq!(note(&desk), Some(ids[1].clone()));
    desk.press("Mod+T");
    desk.press("ArrowDown");
    desk.press("ArrowDown");
    desk.press("ArrowUp");
    desk.press("Enter");
    // The last one that was written is the first.
    assert_eq!(note(&desk), Some(ids[2].clone()));
    desk.press("Mod+T");
    desk.write("whale");
    assert!(desk.shows("No note has that title."), "{}", desk.words());
}

#[test]
fn the_trash_says_how_long_a_note_stays() {
    const DAY: i64 = 86_400_000;
    let mut desk = Desk::new(|core| {
        core.answer("trash.list", |_| {
            let now = huangnotes_base::time::now();
            let note = |id: &str, days: f64| {
                let at = now - (days * DAY as f64) as i64;
                json!({ "id": id, "title": format!("Note {id}"), "kind": "text", "locked": false, "inside": 0, "words": 12, "trashedAt": at, "goesAt": at + 15 * DAY })
            };
            Ok(json!([note("a", 2.5), note("b", 14.5), note("c", 20.0)]))
        });
    });
    desk.click("trash");
    assert!(desk.shows("Notes you delete stay here for 15 days."));
    assert!(["13 days left", "1 day left", "Goes soon"].iter().all(|words| desk.shows(words)), "{}", desk.words());
    // As long as another device may have taken it out, it waits.
    let remote = json!({ "id": 1, "kind": "onedrive", "name": "", "state": "offline" });
    desk.core.tell(huangnotes_base::types::Event::Sync { remotes: vec![serde_json::from_value(remote).unwrap()] });
    desk.settle();
    assert!(desk.shows("Goes after the next sync") && !desk.shows("Goes soon"));
}

#[test]
fn notes_leave_the_trash_either_way() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        ids = ["Mai", "Harbour", "Tides"].map(|title| core.text("root", title, &["Words."])).to_vec();
        core.text(&ids[1], "Inside", &["More."]);
        for id in &ids {
            core.run("note.remove", json!({ "id": id, "parent": "root" })).unwrap();
        }
    });
    desk.click("trash");
    assert!(desk.shows("with 1 note inside"), "{}", desk.words());
    desk.click(&format!("restore-{}", ids[0]));
    assert!(desk.shows("“Mai” is back."));
    desk.choose("button", "Open it");
    assert_eq!(note(&desk), Some(ids[0].clone()));
    desk.click("trash");
    desk.click(&format!("purge-{}", ids[1]));
    assert!(
        desk.shows("Delete “Harbour” for good?") && desk.shows("It goes with 1 note inside it and its whole history")
    );
    desk.click("question-no");
    assert_eq!(desk.core.run("trash.list", json!({})).unwrap().as_array().unwrap().len(), 2);
    desk.click(&format!("purge-{}", ids[1]));
    desk.click("question-yes");
    desk.click("empty-trash");
    assert!(desk.shows("1 note and their whole history"), "{}", desk.words());
    desk.click("question-yes");
    assert!(desk.shows("The trash is empty."), "{}", desk.words());
    assert_eq!(desk.core.inside("root"), ["Mai"]);
}

#[test]
fn the_switcher_goes_to_notes_and_runs_commands() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        ids = ["Mai", "Harbour"].map(|title| core.text("root", title, &["Words."])).to_vec();
    });
    desk.press("Mod+K");
    desk.write("mai");
    desk.press("Mod+Enter");
    assert_eq!((note(&desk), desk.tabs().len()), (Some(ids[0].clone()), 2));
    // The note that is open isn't offered until somebody looks for it.
    desk.press("Mod+K");
    assert!(!desk.has(&format!("switcher-{}", ids[0])) && desk.has(&format!("switcher-{}", ids[1])));
    desk.write("dark");
    desk.press("Enter");
    assert!(desk.state().theme.dark);
    desk.press("Mod+K");
    desk.write("A thought");
    desk.press("ArrowUp");
    desk.press("Enter");
    assert_eq!((desk.core.inside("root").len(), desk.tabs()[1].clone()), (3, "A thought*".into()));
}

#[test]
fn enter_waits_for_the_list_that_belongs_to_the_words() {
    let mut ids = Vec::new();
    let mut desk = Desk::new(|core| {
        ids = ["The harbour", "The ledger"].map(|title| core.text("root", title, &["Words."])).to_vec();
    });
    desk.press("Mod+K");
    desk.write("The");
    let first = desk.rt.elements().into_iter().find(|one| one.role == "option").unwrap().label;
    let wanted =
        if first.as_deref() == Some("The harbour") { ("The ledger", &ids[1]) } else { ("The harbour", &ids[0]) };
    // Whoever types fast presses Enter while the list still belongs to the first letters.
    desk.core.hold("search.titles");
    desk.write(&wanted.0[3..]);
    desk.press("Enter");
    assert_eq!((note(&desk), desk.has("switcher")), (None, true));
    desk.core.release("search.titles");
    desk.wait(0.5);
    assert_eq!((note(&desk).as_ref(), desk.has("switcher")), (Some(wanted.1), false));

    // Words typed after it mean something else again.
    desk.press("Mod+K");
    desk.core.hold("search.titles");
    desk.write("The");
    desk.press("Enter");
    desk.write(" h");
    desk.core.release("search.titles");
    desk.wait(0.5);
    assert!(desk.has("switcher"));
}

#[test]
fn a_pointer_that_rests_chooses_nothing_while_somebody_types() {
    let mut ids = Vec::new();
    let titles = ["Mai", "Harbour", "Tides", "Ropes", "Lamps", "Salt", "Snow", "Pines"];
    let mut desk = Desk::new(|core| ids = titles.map(|title| core.text("root", title, &["Words."])).to_vec());
    desk.press("Mod+K");
    desk.wait(0.3);
    let (x, y) = desk.middle(&format!("switcher-{}", ids[2]));
    desk.press("Escape");
    // It lies where a line of the list appears next.
    desk.rt.pointer_move(x, y);
    desk.wait(0.5);
    desk.press("Mod+K");
    desk.wait(0.3);
    desk.write("s");
    desk.wait(0.3);
    let lines: Vec<_> = desk.rt.elements().into_iter().filter(|one| one.role == "option").collect();
    let under = lines.iter().position(|one| (one.rect[1]..one.rect[1] + one.rect[3]).contains(&y));
    assert!(under.is_some_and(|at| at > 0), "the pointer has to be on one of the lines");
    desk.press("Enter");
    desk.wait(0.3);
    assert_eq!(desk.tabs(), [format!("{}*", lines[0].label.clone().unwrap())]);
    // One that moves does choose.
    desk.press("Mod+K");
    desk.wait(0.3);
    let (x, y) = desk.middle(&format!("switcher-{}", ids[4]));
    desk.rt.pointer_move(x - 5.0, y);
    desk.rt.pointer_move(x, y + 1.0);
    desk.settle();
    desk.press("Enter");
    desk.wait(0.3);
    assert_eq!(note(&desk).as_ref(), Some(&ids[4]));
}

#[test]
fn every_kind_of_note_is_a_command() {
    let mut desk = Desk::new(|_| {});
    for name in ["New spreadsheet", "New mind map", "New sketch", "New relation map"] {
        desk.press("Mod+K");
        desk.write(name);
        desk.press("Enter");
    }
    assert_eq!(desk.core.inside("root").len(), 4, "{:?}", desk.core.inside("root"));
    let mut made = desk.core.inside("root");
    made.sort();
    assert_eq!(made, ["Untitled map", "Untitled mind map", "Untitled sheet", "Untitled sketch"]);
}

#[test]
fn documents_are_imported() {
    let mut desk = Desk::new(|_| {});
    let file = desk.dir.path().join("Harbour.md");
    std::fs::write(&file, "The ferry left.").unwrap();
    desk.press("Mod+K");
    desk.write("Import");
    desk.press("Enter");
    desk.click("import-files");
    assert!(desk.rt.file_dialog_multiple());
    // Whoever thinks better of it is back in the dialog.
    desk.rt.resolve_file_dialog_files(None).unwrap();
    desk.settle();
    assert!(desk.has("import") && desk.core.calls("import.paths").is_empty());
    desk.click("import-files");
    desk.rt.resolve_file_dialog_files(Some(vec![file])).unwrap();
    desk.settle();
    assert!(!desk.has("import"));
    assert_eq!(desk.tabs(), ["Harbour*"]);
    assert_eq!(plain(&desk.core.get(&note(&desk).unwrap())), "The ferry left.");
}

#[test]
fn an_import_says_what_it_left_out() {
    let mut desk = Desk::new(|core| {
        core.answer("import.paths", |args| {
            assert_eq!(args["asBook"], true);
            Ok(json!({ "created": ["x"], "notes": 2, "words": 1200, "skipped": ["old.doc: too old"] }))
        });
    });
    desk.click("begin-import");
    desk.click("as-books");
    assert!(!desk.has("import-folder"));
    desk.click("import-files");
    desk.rt.resolve_file_dialog_files(Some(vec!["C:/old.doc".into()])).unwrap();
    desk.settle();
    assert!(desk.shows("2 notes with 1,200 words came in.") && desk.shows("old.doc: too old"), "{}", desk.words());
    desk.click("import-done");
    assert!(!desk.has("import"));
}

#[test]
fn a_note_is_exported() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.text("root", "Harbour: notes", &["The ferry left."]));
    desk.right_click(&format!("line-root/{id}"));
    desk.pick("Export");
    desk.click("export-markdown");
    let path = desk.dir.path().join("Harbour.md");
    desk.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    desk.settle();
    assert!(desk.shows("Exported.") && !desk.has("export"), "{}", desk.words());
    assert!(std::fs::read_to_string(path).unwrap().contains("The ferry left."));
    // For paper it leads to the reading view.
    desk.right_click(&format!("line-root/{id}"));
    desk.pick("Export");
    desk.click("export-pdf");
    assert_eq!(workspace(desk.state()).pane().view, View::Read(id));
}

#[test]
fn a_book_is_exported_as_one() {
    let mut book = String::new();
    let mut desk = Desk::new(|core| {
        book = core.note("root", "book", "The Salt Road", json!({}));
        core.text(&book, "Chapter 1", &["The river was low."]);
    });
    desk.open(&book);
    desk.click("export-book");
    assert!(desk.has("export-manuscript"));
    desk.click("export-epub");
    let path = desk.dir.path().join("book.epub");
    desk.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    desk.settle();
    assert!(std::fs::read(path).unwrap().starts_with(b"PK"));
}

#[test]
fn an_export_asks_before_it_leaves_a_text_out() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.text("root", "Harbour", &["Words."]));
    desk.core.answer("book.underway", |_| Ok(json!(["Harbour"])));
    desk.right_click(&format!("line-root/{id}"));
    desk.pick("Export");
    desk.click("export-html");
    assert!(desk.shows("Export without the text of “Harbour”?"), "{}", desk.words());
    desk.click("question-no");
    assert!(desk.has("export") && desk.core.calls("export.path").is_empty());
    desk.click("export-html");
    desk.click("question-yes");
    let path = desk.dir.path().join("Harbour.html");
    desk.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    desk.settle();
    assert!(desk.shows("Exported.") && path.exists(), "{}", desk.words());
}

#[test]
fn an_export_that_fails_says_why_and_the_dialog_stays() {
    let mut id = String::new();
    let mut desk = Desk::new(|core| id = core.text("root", "Harbour", &["Words."]));
    desk.core.fail("export.path", "The disk is full.");
    desk.right_click(&format!("line-root/{id}"));
    desk.pick("Export");
    desk.click("export-html");
    let path = desk.dir.path().join("x.html");
    desk.rt.resolve_file_dialog(Some(path)).unwrap();
    desk.settle();
    assert!(desk.shows("The disk is full.") && desk.has("export"), "{}", desk.words());
}
