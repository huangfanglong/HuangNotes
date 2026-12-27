//! The tree: getting around in it, changing it, and what the search shows in its place.
mod common;

use common::*;
use huangnotes_ui::state::library::library;
use huangnotes_ui::state::settings::settings;
use huangnotes_ui::state::workspace::{View, workspace};
use serde_json::json;

/// Three notes at the top. The first holds two, and one of those a third.
fn desk() -> (Desk, [String; 6]) {
    let mut ids: [String; 6] = Default::default();
    let desk = Desk::new(|core| {
        let research = core.text("root", "Research", &["About salt."]);
        let letters = core.text(&research, "Letters", &["Dear Mai"]);
        let tides = core.text(&research, "Tides", &["High water"]);
        let first = core.text(&letters, "First letter", &["The ferry left."]);
        let garden = core.text("root", "Garden", &["Roses"]);
        let shopping = core.text("root", "Shopping", &["Tea"]);
        ids = [research, letters, tides, first, garden, shopping];
    });
    (desk, ids)
}

fn line(ids: &[&String]) -> String {
    let way: Vec<&str> = ids.iter().map(|id| id.as_str()).collect();
    format!("line-root/{}", way.join("/"))
}

/// What is opened in the page in use.
fn note(desk: &Desk) -> Option<String> {
    workspace(desk.state()).note().map(str::to_owned)
}

#[test]
fn a_line_unfolds_and_folds_and_the_next_start_remembers() {
    let (mut desk, [research, letters, ..]) = desk();
    assert_eq!(desk.tree(), ["Research", "Garden", "Shopping"]);
    desk.click(&format!("fold-root/{research}"));
    assert_eq!(desk.tree(), ["Research", "Letters", "Tides", "Garden", "Shopping"]);
    desk.double_click(&line(&[&research, &letters]));
    assert_eq!(desk.tree()[1..4], ["Letters", "First letter", "Tides"]);
    let mut desk = desk.again();
    assert_eq!(desk.tree().len(), 6);
    // What was unfolded below goes with it.
    desk.click(&format!("fold-root/{research}"));
    assert_eq!(desk.tree(), ["Research", "Garden", "Shopping"]);
    assert!(settings(desk.state()).unfolded.is_empty());
}

#[test]
fn a_note_opens_where_the_keys_and_buttons_say() {
    let (mut desk, [research, .., garden, shopping]) = desk();
    desk.click(&line(&[&research]));
    assert_eq!((desk.tabs(), note(&desk)), (vec!["Research*".to_owned()], Some(research)));
    desk.click_with("Mod", &line(&[&garden]));
    assert_eq!(desk.tabs(), ["Research*", "Garden"]);
    desk.click_with("Mod+Shift", &line(&[&shopping]));
    // Tabs that were opened from the same note stay in their order.
    assert_eq!(desk.tabs(), ["Research", "Garden", "Shopping*"]);
    desk.middle_click(&line(&[&garden]));
    assert_eq!(desk.tabs(), ["Research", "Garden", "Shopping*", "Garden"]);
}

#[test]
fn the_keys_go_through_the_tree() {
    let (mut desk, [research, letters, _, _, garden, _]) = desk();
    desk.open(&garden);
    desk.press("ArrowUp");
    // It is only marked. Enter opens it.
    assert_eq!(note(&desk), Some(garden.clone()));
    desk.press("ArrowRight");
    assert_eq!(desk.tree().len(), 5);
    desk.press("ArrowRight");
    desk.press("Enter");
    assert_eq!(note(&desk), Some(letters));
    // From a line that holds nothing open, to the one above it, and then that folds.
    desk.press("ArrowLeft");
    desk.press("ArrowLeft");
    assert_eq!(desk.tree().len(), 3);
    desk.press("End");
    desk.press("Mod+Enter");
    assert_eq!(desk.tabs(), ["Letters", "Shopping*"]);
    // Letters jump to the next title that begins with them.
    desk.press("G");
    desk.press("Enter");
    assert_eq!(note(&desk), Some(garden));
    desk.press("Home");
    desk.press("Enter");
    assert_eq!(note(&desk), Some(research));
}

#[test]
fn a_note_is_renamed_in_its_line() {
    let (mut desk, [.., garden, _]) = desk();
    desk.open(&garden);
    desk.press("F2");
    assert_eq!(desk.focused().as_deref(), Some("tree-name"));
    desk.write("Roof garden");
    desk.press("Enter");
    assert_eq!(desk.core.get(&garden)["title"], "Roof garden");
    assert_eq!((desk.tree()[1].clone(), desk.tabs()), ("Roof garden".into(), vec!["Roof garden*".to_owned()]));
    // The keys are in the tree again.
    desk.press("F2");
    desk.write("Nothing");
    desk.press("Escape");
    assert_eq!(desk.core.get(&garden)["title"], "Roof garden");
    assert!(!desk.has("tree-name"));
}

#[test]
fn notes_are_dragged_to_another_place() {
    let (mut desk, [research, _, _, _, garden, shopping]) = desk();
    let height = |desk: &Desk, id: &String| desk.middle(&line(&[id]));
    // The upper part of a line puts it before that one.
    let (from, (x, y)) = (height(&desk, &shopping), height(&desk, &research));
    desk.drag(from, (x, y - 11.0));
    assert_eq!(desk.core.inside("root"), ["Shopping", "Research", "Garden"]);
    // The middle puts it inside, and the line unfolds to show it.
    let (from, to) = (height(&desk, &shopping), height(&desk, &garden));
    desk.drag(from, to);
    assert_eq!((desk.core.inside("root").len(), desk.core.inside(&garden)), (2, vec!["Shopping".to_owned()]));
    assert_eq!(desk.tree(), ["Research", "Garden", "Shopping"]);
    // The lower part puts it after.
    let inside = desk.middle(&line(&[&garden, &shopping]));
    let (x, y) = height(&desk, &research);
    desk.drag(inside, (x, y + 11.0));
    assert_eq!(desk.core.inside("root"), ["Research", "Shopping", "Garden"]);
    // Nothing goes into itself.
    let (from, to) = (height(&desk, &research), height(&desk, &research));
    desk.drag((from.0, from.1 - 5.0), to);
    assert_eq!(desk.core.inside("root").len(), 3);
}

#[test]
fn with_control_held_a_dragged_note_gets_a_second_place() {
    let (mut desk, [research, _, _, _, garden, _]) = desk();
    let (from, to) = (desk.middle(&line(&[&garden])), desk.middle(&line(&[&research])));
    desk.hold("Mod");
    desk.drag(from, to);
    desk.hold("");
    assert_eq!(desk.core.inside("root").len(), 3);
    assert_eq!(desk.core.inside(&research), ["Letters", "Tides", "Garden"]);
    assert_eq!(desk.core.get(&garden)["places"].as_array().unwrap().len(), 2);
}

#[test]
fn a_line_unfolds_when_something_is_held_on_it() {
    let (mut desk, [research, _, _, _, garden, _]) = desk();
    let ((x, y), to) = (desk.middle(&line(&[&garden])), desk.middle(&line(&[&research])));
    desk.rt.pointer_move(x, y);
    desk.rt.pointer_down(x, y);
    for part in [0.3, 0.6, 1.0] {
        desk.rt.pointer_move(x, y + (to.1 - y) * part);
        desk.rt.frame(1.0 / 60.0);
    }
    assert_eq!(desk.tree().len(), 3);
    desk.wait(0.8);
    assert_eq!(desk.tree().len(), 5);
    desk.rt.pointer_up(x, y);
    desk.settle();
}

#[test]
fn a_note_goes_to_the_trash_and_comes_back() {
    let (mut desk, [research, .., garden, _]) = desk();
    desk.open(&garden);
    desk.press("Delete");
    assert_eq!(desk.tree(), ["Research", "Shopping"]);
    assert!(desk.shows("“Garden” is in the trash."), "{}", desk.words());
    // The page doesn't stay with a note that is gone.
    assert_eq!(workspace(desk.state()).pane().view, View::Recent);
    desk.choose("button", "Undo");
    assert_eq!(desk.tree(), ["Research", "Garden", "Shopping"]);
    // What holds others takes them along, and says so.
    desk.right_click(&line(&[&research]));
    desk.pick("Move to trash");
    assert!(desk.shows("3 notes inside"), "{}", desk.words());
}

#[test]
fn new_notes_go_where_the_menu_was_opened() {
    let (mut desk, [research, .., garden, _]) = desk();
    desk.right_click(&line(&[&garden]));
    desk.pick("New below");
    desk.pick("Spreadsheet");
    assert_eq!(desk.core.inside("root"), ["Research", "Garden", "Untitled sheet", "Shopping"]);
    desk.right_click(&line(&[&research]));
    desk.pick("New inside");
    desk.pick("Note");
    assert_eq!(desk.core.inside(&research), ["Letters", "Tides", ""]);
    assert_eq!(desk.focused(), Some(desk.here("title")));
    // The button beside the search adds at the top.
    desk.menu("add", &["Mind map"]);
    assert_eq!(desk.core.inside("root").last().unwrap(), "Untitled mind map");
}

#[test]
fn a_line_has_buttons_for_its_menus() {
    let (mut desk, [research, ..]) = desk();
    desk.click(&line(&[&research]));
    desk.click(&format!("inside-root/{research}"));
    desk.pick("Sketch");
    assert_eq!(desk.core.inside(&research).last().unwrap(), "Untitled sketch");
    desk.click(&format!("more-root/{research}"));
    desk.pick("Duplicate");
    assert_eq!(desk.core.inside("root").len(), 4);
}

#[test]
fn the_tree_can_show_one_branch() {
    let (mut desk, [research, letters, _, first, garden, _]) = desk();
    desk.right_click(&line(&[&research]));
    desk.pick("Show only this branch");
    assert_eq!(desk.tree(), ["Letters", "Tides"]);
    assert_eq!(settings(desk.state()).shelf, research);
    // The next start shows it again.
    let mut desk = desk.again();
    assert_eq!(desk.tree(), ["Letters", "Tides"]);
    desk.click("shelf");
    assert_eq!(note(&desk), Some(research.clone()));
    // A note inside opens there, and one from elsewhere shows everything again.
    desk.press("Mod+K");
    desk.write("First letter");
    desk.press("Enter");
    assert_eq!(note(&desk), Some(first.clone()));
    assert_eq!(workspace(desk.state()).selected(), Some(&format!("{research}/{letters}/{first}")[..]));
    assert_eq!(desk.tree(), ["Letters", "First letter", "Tides"]);
    desk.press("Mod+K");
    desk.write("Garden");
    desk.press("Enter");
    assert_eq!((note(&desk), library(desk.state()).shelf()), (Some(garden), "root"));
    assert!(desk.tree().contains(&"Shopping".to_owned()));
}

#[test]
fn a_branch_that_became_empty_offers_a_first_note() {
    let (mut desk, [research, letters, tides, ..]) = desk();
    desk.right_click(&line(&[&research]));
    desk.pick("Show only this branch");
    // Another device takes away all that was in it.
    for id in [letters, tides] {
        desk.core.run("note.remove", json!({ "id": id, "parent": research })).unwrap();
    }
    desk.settle();
    assert!(desk.shows("Nothing inside yet."), "{}", desk.words());
    desk.click("first-note");
    assert_eq!((desk.core.inside(&research).len(), desk.tree().len()), (1, 1));
}

#[test]
fn a_branch_opens_again_when_its_note_goes_to_the_trash() {
    let (mut desk, [research, ..]) = desk();
    desk.right_click(&line(&[&research]));
    desk.pick("Show only this branch");
    desk.core.run("note.remove", json!({ "id": research, "parent": "root" })).unwrap();
    desk.settle();
    assert_eq!(desk.tree(), ["Garden", "Shopping"]);
    desk.menu("add", &["Note"]);
    assert_eq!(desk.core.inside("root").len(), 3);
}

#[test]
fn the_tree_knows_what_is_in_a_book_even_above_it() {
    let (mut book, mut chapter) = (String::new(), String::new());
    let mut desk = Desk::new(|core| {
        book = core.note("root", "book", "The Salt Road", json!({}));
        chapter = core.text(&book, "Chapter 1", &["Dawn."]);
        core.text(&chapter, "A scene", &["Noon."]);
    });
    desk.right_click(&line(&[&book]));
    desk.pick("Show only this branch");
    desk.right_click(&format!("line-{book}/{chapter}"));
    desk.pick("Show only this branch");
    assert_eq!(desk.tree(), ["A scene"]);
    desk.click("add");
    let labels = desk.state().menu.as_ref().unwrap().labels();
    assert!(labels.contains(&"Note") && !labels.contains(&"Book"), "{labels:?}");
    desk.press("Escape");
    desk.click("whole-tree");
    assert_eq!(desk.tree()[0], "The Salt Road");
}

#[test]
fn a_note_that_opens_elsewhere_shows_in_the_tree() {
    let (mut desk, [research, letters, _, first, ..]) = desk();
    desk.press("Mod+K");
    desk.write("First letter");
    desk.press("Enter");
    assert_eq!(desk.tree()[..4], ["Research", "Letters", "First letter", "Tides"]);
    assert_eq!(workspace(desk.state()).selected(), Some(&format!("root/{research}/{letters}/{first}")[..]));
}

#[test]
fn only_the_lines_in_view_are_there() {
    let mut last = String::new();
    let mut desk = Desk::new(|core| {
        for number in 0..400 {
            last = core.note("root", "text", &format!("Note {number}"), json!({}));
        }
    });
    let shown = desk.tree().len();
    assert!((20..80).contains(&shown), "{shown}");
    desk.press("Mod+K");
    desk.write("Note 399");
    desk.press("Enter");
    assert_eq!(note(&desk), Some(last));
    assert!(desk.tree().contains(&"Note 399".to_owned()), "{:?}", desk.tree());
}

#[test]
fn a_search_shows_what_it_finds_in_place_of_the_tree() {
    let (mut desk, [_, _, _, first, ..]) = desk();
    desk.press("Mod+Shift+F");
    assert_eq!(desk.focused().as_deref(), Some("search-field"));
    desk.write("ferry");
    desk.wait(0.2);
    assert!(desk.tree().is_empty());
    assert!(desk.shows("Research / Letters") && desk.shows("The ferry left."), "{}", desk.words());
    desk.press("ArrowDown");
    assert_eq!(desk.focused(), Some(format!("found-{first}")));
    desk.press("ArrowUp");
    assert_eq!(desk.focused().as_deref(), Some("search-field"));
    desk.press("ArrowDown");
    desk.press("Enter");
    assert_eq!(note(&desk), Some(first));
    // What is new shows without asking again.
    desk.core.text("root", "Timetable", &["The ferry at nine"]);
    desk.settle();
    desk.wait(0.2);
    assert!(desk.shows("Timetable"));
    desk.click("search-field");
    desk.press("Escape");
    assert!(desk.tree().contains(&"Timetable".to_owned()));
}

#[test]
fn a_search_without_a_result_says_how_to_ask() {
    let (mut desk, _) = desk();
    desk.click("search-field");
    desk.write("whale");
    desk.wait(0.2);
    assert!(desk.shows("Nothing contains “whale”."), "{}", desk.words());
}

#[test]
fn a_search_stays_in_the_branch_that_is_shown() {
    let (mut desk, [research, ..]) = desk();
    desk.right_click(&line(&[&research]));
    desk.pick("Show only this branch");
    desk.click("search-field");
    desk.write("tea");
    desk.wait(0.2);
    assert!(desk.shows("Nothing contains “tea”."), "{}", desk.words());
}

#[test]
fn notes_move_and_get_more_places_from_the_menu() {
    let (mut desk, [research, _, _, _, garden, shopping]) = desk();
    desk.right_click(&line(&[&garden]));
    desk.pick("Move to");
    desk.write("Resea");
    desk.press("Enter");
    assert_eq!(desk.core.inside(&research), ["Letters", "Tides", "Garden"]);
    desk.right_click(&line(&[&shopping]));
    desk.pick("Also show it in");
    desk.write("Resea");
    desk.press("Enter");
    assert_eq!((desk.core.inside("root").len(), desk.core.inside(&research).len()), (2, 4));
    // Back to the top, where no title has to be typed.
    desk.click(&format!("fold-root/{research}"));
    let there = line(&[&research, &garden]);
    if !desk.has(&there) {
        desk.click(&format!("fold-root/{research}"));
    }
    desk.right_click(&there);
    desk.pick("Move to");
    desk.write("top");
    desk.press("Enter");
    assert!(desk.core.inside("root").contains(&"Garden".to_owned()));
}

#[test]
fn notes_are_protected_and_unlocked_from_the_menu() {
    let (mut desk, [.., garden, _]) = desk();
    desk.right_click(&line(&[&garden]));
    desk.pick("Protect with password");
    // There is no password yet, so one is chosen first.
    assert!(desk.shows("Password for protected notes"), "{}", desk.words());
    desk.write("eight letters");
    desk.press("Tab");
    desk.write("something else");
    desk.press("Enter");
    assert!(desk.shows("The two passwords differ."));
    desk.press("Mod+A");
    desk.write("eight letters");
    desk.press("Enter");
    assert_eq!(desk.core.get(&garden)["protected"], true);
    desk.open(&garden);
    desk.click("lock");
    assert!(desk.shows("This note is protected"), "{}", desk.words());
    assert!(desk.tree().contains(&"Protected note".to_owned()), "{:?}", desk.tree());
    desk.click("unlock-here");
    desk.click("unlock-cancel");
    assert!(!desk.has("unlock-dialog") && desk.has("unlock-here"));
    desk.click("unlock-here");
    desk.write("wrong");
    desk.press("Enter");
    assert!(desk.has("unlock-dialog"), "{}", desk.words());
    desk.press("Mod+A");
    desk.write("eight letters");
    desk.press("Enter");
    assert!(!desk.has("unlock-dialog") && desk.shows("Roses"), "{}", desk.words());
}
