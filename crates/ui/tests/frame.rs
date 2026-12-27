//! What is around the pages: tabs, two pages side by side, the bar, the side panel, focus
//! mode, narrow windows and the keys.
mod common;

use common::*;
use huangnotes_base::types::{Event, Protection, RemoteKind, RemoteState, SyncStatus, Uploading};
use huangnotes_ui::state::settings::{AsideTab, Scheme, settings};
use huangnotes_ui::state::workspace::{View, workspace};
use huangnotes_ui::views::settings::Section;
use huangnotes_ui::views::shell::frame;
use serde_json::json;

fn desk() -> (Desk, [String; 3]) {
    let mut ids: [String; 3] = Default::default();
    let desk =
        Desk::new(|core| ids = ["Mai", "Harbour", "Tides"].map(|title| core.text("root", title, &["Some words."])));
    (desk, ids)
}

fn note(desk: &Desk) -> Option<String> {
    workspace(desk.state()).note().map(str::to_owned)
}

/// The numbers of the tabs, in their order.
fn numbers(desk: &Desk) -> Vec<u64> {
    workspace(desk.state()).tabs().iter().map(|tab| tab.number).collect()
}

#[test]
fn tabs_open_close_and_come_back() {
    let (mut desk, [mai, harbour, tides]) = desk();
    desk.open(&mai);
    desk.press("Mod+T");
    assert_eq!(desk.tabs(), ["Mai", "Recent notes*"]);
    desk.open(&harbour);
    desk.click("new-tab");
    desk.open(&tides);
    assert_eq!(desk.tabs(), ["Mai", "Harbour", "Tides*"]);
    desk.press("Mod+Tab");
    assert_eq!(desk.tabs(), ["Mai*", "Harbour", "Tides"]);
    desk.press("Mod+Shift+Tab");
    desk.press("Mod+W");
    assert_eq!(desk.tabs(), ["Mai", "Harbour*"]);
    desk.press("Mod+Shift+T");
    assert_eq!(desk.tabs(), ["Mai", "Harbour", "Tides*"]);
    let first = numbers(&desk)[0];
    desk.middle_click(&format!("tab-{first}"));
    desk.click(&format!("close-{}", numbers(&desk)[1]));
    desk.press("Mod+W");
    // The last one stays, empty.
    assert_eq!(desk.tabs(), ["Recent notes*"]);
}

#[test]
fn a_tab_has_a_menu() {
    let (mut desk, [mai, harbour, tides]) = desk();
    desk.open(&mai);
    for id in [&tides, &harbour] {
        desk.middle_click(&format!("line-root/{id}"));
    }
    assert_eq!(desk.tabs(), ["Mai*", "Tides", "Harbour"]);
    let second = numbers(&desk)[1];
    desk.right_click(&format!("tab-{second}"));
    desk.pick("Close those to the right");
    assert_eq!(desk.tabs(), ["Mai*", "Tides"]);
    desk.right_click(&format!("tab-{second}"));
    desk.pick("Close the others");
    assert_eq!(desk.tabs(), ["Tides*"]);
    desk.right_click(&format!("tab-{second}"));
    desk.pick("Open the closed tab again");
    assert_eq!(desk.tabs().len(), 2);
}

#[test]
fn many_tabs_get_narrower_until_only_their_icons_are_left() {
    let mut desk = Desk::sized((1200.0, 700.0), |core| drop(core.text("root", "Mai", &["words"])));
    let wide = |desk: &Desk| -> Vec<f32> {
        let place = |tab: &u64| {
            let key = format!("tab-{tab}");
            desk.rt.elements().into_iter().find(|one| one.key.as_ref() == Some(&key)).unwrap().rect
        };
        numbers(desk).iter().map(|tab| place(tab)[2]).collect()
    };
    assert_eq!(wide(&desk), [200.0]);
    for _ in 0..3 {
        desk.click("new-tab");
    }
    desk.wait(0.5);
    let four = wide(&desk);
    assert!(four[0] < 200.0 && four.iter().all(|one| *one == four[0]), "{four:?}");
    for _ in 0..8 {
        desk.click("new-tab");
    }
    desk.wait(0.5);
    let (many, last) = (wide(&desk), desk.middle("new-tab").0);
    assert_eq!((many[11], many[0] < 60.0 && many[0] >= 38.0), (120.0, true), "{many:?}");
    assert!(last < 1200.0 - 3.0 * 46.0, "the button for another one is still there");
}

#[test]
fn tabs_are_dragged_to_another_place() {
    let (mut desk, [mai, harbour, tides]) = desk();
    desk.open(&mai);
    for id in [&harbour, &tides] {
        desk.middle_click(&format!("line-root/{id}"));
    }
    let [first, _, third] = numbers(&desk)[..] else { panic!("three tabs") };
    let (from, to) = (desk.middle(&format!("tab-{first}")), desk.middle(&format!("tab-{third}")));
    desk.drag(from, to);
    assert_eq!(desk.tabs(), ["Harbour", "Tides", "Mai*"]);
    // With the keys one goes from tab to tab.
    desk.rt.focus_by_role("tab", "Mai");
    desk.press("ArrowLeft");
    assert_eq!(desk.tabs(), ["Harbour", "Tides*", "Mai"]);
    desk.press("Delete");
    assert_eq!(desk.tabs().len(), 2);
}

#[test]
fn a_tab_behind_keeps_its_place_and_its_caret() {
    let mut ids = [String::new(), String::new()];
    let long: Vec<String> = (0..80).map(|n| format!("Paragraph {n}")).collect();
    let mut desk = Desk::new(|core| {
        ids[0] = core.text("root", "Long", &long.iter().map(String::as_str).collect::<Vec<_>>());
        ids[1] = core.text("root", "Short", &["Little"]);
    });
    desk.open(&ids[0]);
    let page = desk.page_of(&ids[0]);
    desk.click(&page);
    desk.press("Mod+Home");
    desk.write("Begin ");
    let page = desk.here("page");
    let (x, y) = desk.middle(&page);
    desk.rt.wheel(x, y, -400.0);
    desk.wait(0.5);
    let height = |desk: &Desk| {
        let key = desk.page_of(&ids[0]);
        desk.rt.elements().into_iter().find(|element| element.key.as_ref() == Some(&key)).unwrap().rect[1]
    };
    let before = height(&desk);
    assert!(before < 0.0, "{before}");
    desk.click_with("Mod+Shift", &format!("line-root/{}", ids[1]));
    desk.press("Mod+Tab");
    assert_eq!((desk.tabs(), height(&desk)), (vec!["Long*".to_owned(), "Short".to_owned()], before));
    desk.write("at once ");
    desk.wait(1.0);
    assert!(plain(&desk.core.get(&ids[0])).starts_with("Begin at once Paragraph 0"));
}

#[test]
fn the_same_notes_open_at_the_next_start() {
    let (mut desk, [mai, harbour, tides]) = desk();
    desk.open(&mai);
    desk.click_with("Mod+Shift", &format!("line-root/{harbour}"));
    desk.click_with("Mod", &format!("line-root/{tides}"));
    let desk = desk.again();
    assert_eq!(desk.tabs(), ["Mai", "Harbour*", "Tides"]);
    desk.core.run("note.remove", json!({ "id": harbour, "parent": "root" })).unwrap();
    let desk = desk.again();
    assert_eq!(desk.tabs().len(), 2);
    assert!(!desk.tabs().contains(&"Harbour*".to_owned()));
}

#[test]
fn the_name_of_a_tab_nobody_looked_at_follows_its_note() {
    let (mut desk, [mai, harbour, _]) = desk();
    desk.open(&mai);
    desk.click_with("Mod", &format!("line-root/{harbour}"));
    assert_eq!(desk.tabs(), ["Mai*", "Harbour"]);
    desk.core.run("note.rename", json!({ "id": harbour, "title": "New name" })).unwrap();
    desk.settle();
    assert_eq!(desk.tabs(), ["Mai*", "New name"]);
}

#[test]
fn two_pages_stand_side_by_side() {
    let (mut desk, [mai, harbour, tides]) = desk();
    desk.open(&mai);
    desk.right_click(&format!("line-root/{harbour}"));
    desk.pick("Open beside");
    assert_eq!((desk.tabs(), note(&desk)), (vec!["Harbour*".to_owned()], Some(harbour.clone())));
    // A press on a page makes it the one in use, for what is opened next.
    let page = desk.page_of(&mai);
    desk.click(&page);
    assert_eq!(note(&desk), Some(mai));
    desk.open(&tides);
    assert!(desk.has(&desk.page_of(&tides)) && desk.has(&desk.page_of(&harbour)));
    let close = desk.here("close-pane");
    desk.click(&close);
    assert_eq!((note(&desk), workspace(desk.state()).tab().panes.len()), (Some(harbour), 1));
}

#[test]
fn every_page_knows_its_way_back() {
    let (mut desk, [mai, harbour, _]) = desk();
    desk.open(&mai);
    desk.open(&harbour);
    let (back, forward) = (desk.here("back"), desk.here("forward"));
    desk.click(&back);
    assert_eq!(note(&desk), Some(mai.clone()));
    desk.click(&forward);
    assert_eq!(note(&desk), Some(harbour));
    desk.press("Alt+ArrowLeft");
    assert_eq!(note(&desk), Some(mai));
}

#[test]
fn the_keyboard_goes_back_to_where_a_menu_was_opened() {
    let (mut desk, _) = desk();
    desk.rt.focus_by_role("button", "Add");
    desk.press("Enter");
    assert_eq!(desk.focused().as_deref(), Some("menu"));
    desk.press("Escape");
    assert_eq!(desk.focused().as_deref(), Some("add"));
}

#[test]
fn the_window_is_named_after_the_page() {
    let (mut desk, [mai, ..]) = desk();
    assert_eq!(desk.rt.window_title(), Some("Recent notes – HuangNotes"));
    desk.open(&mai);
    assert_eq!(desk.rt.window_title(), Some("Mai – HuangNotes"));
}

#[test]
fn in_focus_mode_only_the_page_is_there() {
    let (mut desk, [mai, ..]) = desk();
    desk.open(&mai);
    desk.press("F11");
    assert!(!desk.has("tree-lines") && !desk.has("tabs") && !desk.has("status-line") && desk.shows("Some words."));
    desk.press("Escape");
    assert!(desk.has("tree-lines") && desk.has("tabs"));
    let focus = desk.here("focus");
    desk.click(&focus);
    assert!(!desk.has("tabs"));
    desk.click("leave-focus");
    assert!(desk.has("tabs"));
}

#[test]
fn the_tree_and_the_side_panel_come_and_go() {
    let (mut desk, [mai, ..]) = desk();
    desk.open(&mai);
    desk.press("Mod+B");
    assert!(!desk.has("tree-lines"));
    desk.click("tree");
    assert!(desk.has("tree-lines"));
    desk.press("Mod+Alt+B");
    assert!(desk.has("aside") && desk.shows("Last edited"));
    let aside = desk.here("aside");
    desk.click(&aside);
    assert!(!desk.has("aside"));
    // Both stay as they are for the next start.
    desk.click("tree");
    let desk = desk.again();
    assert!(!desk.has("tree-lines"));
}

#[test]
fn the_tree_gets_wider_by_its_edge() {
    let (mut desk, _) = desk();
    let (x, y) = desk.middle("tree-width");
    desk.drag((x, y), (x + 60.0, y));
    assert_eq!(settings(desk.state()).sidebar_width, 336.0);
    let (x, y) = desk.middle("tree-width");
    desk.drag((x, y), (x + 900.0, y));
    assert_eq!(settings(desk.state()).sidebar_width, 520.0);
    desk.rt.focus_by_role("separator", "Width of the tree");
    desk.press("ArrowLeft");
    assert_eq!(settings(desk.state()).sidebar_width, 504.0);
}

#[test]
fn in_a_narrow_window_the_tree_lies_over_the_page() {
    let mut id = String::new();
    let mut desk = Desk::sized((600.0, 800.0), |core| id = core.text("root", "Mai", &["Some words."]));
    assert!(frame(desk.state()).narrow() && !desk.has("tree-lines") && !desk.has("tools"));
    desk.click("show-tree");
    assert!(desk.has("tree-lines") && desk.has("tools"));
    // Choosing a note puts it away again.
    desk.open(&id);
    assert!(!desk.has("tree-lines") && desk.shows("Some words."));
    desk.press("Mod+B");
    assert!(desk.has("tree-lines"));
    desk.drag((560.0, 500.0), (560.0, 500.0));
    assert!(!desk.has("tree-lines"));
    // The field for a search is above the tree.
    desk.press("Mod+Shift+F");
    assert_eq!(desk.focused().as_deref(), Some("search-field"));
}

#[test]
fn the_bar_leads_everywhere() {
    let (mut desk, [mai, ..]) = desk();
    desk.open(&mai);
    desk.click("settings");
    assert_eq!(
        (desk.tabs(), &workspace(desk.state()).pane().view),
        (vec!["Mai".into(), "Settings*".into()], &View::Settings(None))
    );
    desk.click("trash");
    desk.click("recent");
    assert_eq!(desk.tabs(), ["Mai", "Settings", "Trash", "Recent notes*"]);
    // What is there already comes to the front.
    desk.press("Mod+,");
    assert_eq!(desk.tabs(), ["Mai", "Settings*", "Trash", "Recent notes"]);
    let first = numbers(&desk)[0];
    desk.click(&format!("tab-{first}"));
    desk.click("connections");
    assert_eq!(workspace(desk.state()).pane().view, View::Graph(mai));
    desk.click("new-note");
    assert_eq!(desk.core.inside("root").len(), 4);
    desk.click("go-to");
    assert!(desk.has("switcher"));
    desk.press("Escape");
    desk.click("search");
    assert_eq!(desk.focused().as_deref(), Some("search-field"));
}

#[test]
fn the_colours_change_and_stay() {
    let (mut desk, _) = desk();
    assert!(!desk.state().theme.dark);
    desk.click("theme");
    assert!(desk.state().theme.dark);
    assert_eq!(settings(desk.state()).theme, Scheme::Dark);
    let mut desk = desk.again();
    assert!(desk.state().theme.dark);
    desk.click("theme");
    assert!(!desk.state().theme.dark);
}

#[test]
fn like_the_system_the_colours_follow_it() {
    let (mut desk, _) = desk();
    assert_eq!(settings(desk.state()).theme, Scheme::System);
    desk.rt.set_system_dark(true);
    desk.settle();
    assert!(desk.state().theme.dark);
}

fn place(state: RemoteState) -> SyncStatus {
    SyncStatus {
        id: 1,
        kind: RemoteKind::OneDrive,
        name: "OneDrive".into(),
        state,
        synced_at: Some(huangnotes_base::time::now()),
        ..SyncStatus::default()
    }
}

#[test]
fn the_sync_says_how_it_is_getting_on() {
    let (mut desk, _) = desk();
    let sign = |desk: &Desk| {
        let sync = desk.rt.elements().into_iter().find(|element| element.key.as_deref() == Some("sync"));
        sync.unwrap().label.unwrap().replace('\n', " | ")
    };
    assert_eq!(sign(&desk), "On this device only | Set up sync with your other devices");
    desk.click("sync");
    assert_eq!(workspace(desk.state()).pane().view, View::Settings(Some(Section::Sync)));
    let mut tell = |remote: SyncStatus| {
        desk.core.tell(Event::Sync { remotes: vec![remote] });
        desk.settle();
        (sign(&desk), desk.has("sync-line"))
    };
    assert_eq!(tell(place(RemoteState::Idle)), ("Synced just now | Sync now".into(), false));
    assert_eq!(tell(place(RemoteState::Offline)).0, "Offline. Changes will wait | Sync now");
    let why = SyncStatus { message: Some("Sign in again.".into()), ..place(RemoteState::Attention) };
    assert_eq!(tell(why), ("Sync needs your attention | Sign in again.".into(), true));
    let sent = Uploading { files: 0, bytes: 0, since: None };
    let remote = SyncStatus { uploading: Some(sent), ..place(RemoteState::Idle) };
    assert_eq!(tell(remote).0, "Synced and uploaded just now | Sync now");
    desk.core.answer("sync.now", |_| Ok(json!(null)));
    desk.click("sync");
    assert_eq!(desk.core.calls("sync.now").len(), 1);
}

#[test]
fn what_other_devices_did_is_said() {
    let (mut desk, [mai, harbour, tides]) = desk();
    desk.core.tell(Event::Merged {
        conflicts: vec![mai.clone()],
        recovered: vec![harbour.clone()],
        rescued: vec![tides.clone(), mai.clone()],
    });
    desk.settle();
    assert!(desk.shows("Two devices changed the same words. Both versions are in the history."));
    assert!(desk.shows("Another device deleted 2 notes for good that you still use here. They are kept as new notes."));
    desk.choose("button", "Look at it");
    assert_eq!((note(&desk), settings(desk.state()).aside_tab), (Some(mai), AsideTab::History));
    assert!(
        desk.shows("While you write, a version is kept every ten minutes") || desk.shows("Today"),
        "{}",
        desk.words()
    );
    desk.click("toast-2-act");
    assert_eq!(note(&desk), Some(harbour));
    desk.click("toast-3-act");
    assert_eq!(note(&desk), Some(tides));
}

#[test]
fn protected_notes_know_that_somebody_is_there() {
    let mut desk = Desk::new(|core| {
        core.text("root", "Mai", &["Some words."]);
        core.run("protect.set", json!({ "password": "eight letters" })).unwrap();
    });
    assert_eq!(huangnotes_ui::state::library::library(desk.state()).protection, Protection::Unlocked);
    desk.press("ArrowDown");
    desk.press("ArrowDown");
    assert_eq!(desk.core.calls("protect.touch").len(), 1);
    desk.wait(61.0);
    desk.click("recent");
    assert_eq!(desk.core.calls("protect.touch").len(), 2);
}

#[test]
fn a_library_that_does_not_open_says_why() {
    let dir = tempfile::tempdir().unwrap();
    drop(dir);
    let mut desk = Desk::new(|core| core.fail("tree.open", "The disk can't be read."));
    assert!(desk.shows("The library couldn't be opened") && desk.shows("The disk can't be read."), "{}", desk.words());
    assert!(desk.has("close"));
    desk.core.heal("tree.open");
    desk.click("start-again");
    assert!(desk.has("tabs"), "{}", desk.words());
}

#[test]
fn the_window_has_buttons_of_its_own() {
    let (desk, _) = desk();
    for name in ["Minimise", "Maximise", "Close"] {
        assert!(desk.rt.find_by_role("button", name).is_ok(), "{name}");
    }
    let place = frame(desk.state()).maximize.get().unwrap();
    assert_eq!(place, [1320.0 - 92.0, 0.0, 46.0, 42.0]);
}
