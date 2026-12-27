//! A mind map, used as somebody at the keyboard, with a mouse or with a finger would.

use huangnotes_base::testing::{click, press, settle, wait, words, write};
use huangnotes_base::types::Changes;
use huangnotes_base::ui::{keys, overlays};
use huangnotes_base::{Id, Window};
use rune::{Cx, El, Ime, PointerButton, Runtime, TouchPhase, WheelEvent, col, row};
use serde_json::{Value, json};

use super::{Mindmap, changed, focus, preview, to_svg, view};
use crate::testing::library::Library;
use crate::testing::*;

struct Shown(Id<Mindmap>);

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    let base = col().w_full().h_full().child(view(w.the::<Shown>().0, w, cx));
    base.children(overlays(w))
}

fn stored() -> Value {
    json!({ "type": "mindmap", "notes": [], "root": { "id": "r", "text": "Book", "children": [
        { "id": "a", "text": "People", "side": "right", "children": [
            { "id": "a1", "text": "Mai", "children": [] }, { "id": "a2", "text": "Jo", "children": [] }] },
        { "id": "b", "text": "Places", "side": "right", "children": [] },
        { "id": "c", "text": "Time", "side": "left", "children": [] }] } })
}

fn show(content: &Value, readonly: bool) -> Runtime<Window> {
    open(page, |w| {
        let map = w.add(Mindmap::new(content, "Novel", readonly));
        w.set(Shown(map));
    })
}

/// The map from above with one topic selected and the keyboard in it.
fn at_topic(id: &str) -> Runtime<Window> {
    Library::open();
    let mut rt = show(&stored(), false);
    click_topic(&mut rt, id);
    rt
}

fn click_topic(rt: &mut Runtime<Window>, id: &str) {
    let at = at(rt, &format!("topic-{id}"));
    press_at(rt, at);
    // The next press is not the second one of two.
    wait(rt, 1.0);
}

fn map(rt: &Runtime<Window>) -> &Mindmap {
    rt.state.get(rt.state.the::<Shown>().0).unwrap()
}

fn field(rt: &Runtime<Window>) -> String {
    format!("topic-field-{}", rt.state.the::<Shown>().0.number())
}

/// What would be stored, as an outline. A plus marks a folded topic, a number its colour.
fn outline(rt: &Runtime<Window>) -> String {
    fn add(one: &Value, depth: usize, out: &mut Vec<String>) {
        let fold = if one["folded"] == true { "+" } else { "" };
        let color = one["color"].as_u64().map(|color| format!(" ({color})")).unwrap_or_default();
        out.push(format!("{}{}{fold}{color}", "  ".repeat(depth), one["text"].as_str().unwrap()));
        one["children"].as_array().unwrap().iter().for_each(|child| add(child, depth + 1, out));
    }
    let mut out = Vec::new();
    add(&map(rt).read()["root"], 0, &mut out);
    out.join("\n")
}

const WHOLE: &str = "Book\n  People\n    Mai\n    Jo\n  Places\n  Time";

/// The text of the selected topic, which the field always holds.
fn selected(rt: &Runtime<Window>) -> String {
    element(rt, &field(rt)).text.unwrap_or_default()
}

/// How large the field is, which is small while nobody writes.
fn writing(rt: &Runtime<Window>) -> bool {
    element(rt, &field(rt)).rect[2] > 10.0
}

#[test]
fn an_empty_map_is_named_by_typing() {
    Library::open();
    let mut rt = show(&json!({}), false);
    let said = words(&rt).replace('\n', " ");
    assert!(said.contains("Central topic") && said.contains("Type to name the topic. Tab adds one inside"));
    let key = field(&rt);
    rt.focus_by_role("textbox", "Selected topic");
    settle(&mut rt);
    assert_eq!(focused(&rt), Some(key));
    write(&mut rt, "The ferry");
    assert!(writing(&rt) && !words(&rt).contains("Type to name the topic."));
    press(&mut rt, "Tab");
    write(&mut rt, "Mai");
    press(&mut rt, "Enter");
    press(&mut rt, "Enter");
    write(&mut rt, "Jo");
    press(&mut rt, "Enter");
    press(&mut rt, "Home");
    press(&mut rt, "Tab");
    write(&mut rt, "Hoa");
    press(&mut rt, "Enter");
    wait(&mut rt, 0.5);
    assert_eq!(outline(&rt), "The ferry\n  Mai\n  Jo\n  Hoa");
    assert!(words(&rt).contains("The ferry") && !writing(&rt));
    // One after another stays on its side. What is added to the middle goes to the emptier one.
    let x = |text: &str| at(&rt, &topic_key(&rt, text)).0;
    assert!(x("Mai") > x("The ferry") && x("Jo") > x("The ferry") && x("Hoa") < x("The ferry"));
}

/// The key of a topic by its text.
fn topic_key(rt: &Runtime<Window>, text: &str) -> String {
    let found = rt.elements().into_iter().find(|e| e.role == "treeitem" && e.label.as_deref() == Some(text));
    found.unwrap_or_else(|| panic!("no topic says {text}")).key.unwrap()
}

#[test]
fn typing_replaces_the_text_of_the_selected_topic() {
    let mut rt = at_topic("a1");
    write(&mut rt, "Hoa");
    assert!(outline(&rt).contains("Hoa"), "it is stored while it is written");
    press(&mut rt, "Enter");
    assert_eq!(outline(&rt), WHOLE.replace("Mai", "Hoa"));
    press(&mut rt, "Mod+Z");
    assert_eq!(outline(&rt), WHOLE);
}

#[test]
fn f2_goes_on_at_the_end_and_escape_gives_up() {
    let mut rt = at_topic("a1");
    press(&mut rt, "F2");
    write(&mut rt, " Trần");
    assert!(outline(&rt).contains("Mai Trần"));
    press(&mut rt, "Escape");
    assert_eq!((outline(&rt), writing(&rt)), (WHOLE.into(), false));
    // What was given up comes back with redo.
    press(&mut rt, "Mod+Y");
    assert!(outline(&rt).contains("Mai Trần"));
}

#[test]
fn a_topic_can_have_several_lines() {
    let mut rt = at_topic("a1");
    let before = element(&rt, "topic-a1").rect[3];
    press(&mut rt, "Shift+Enter");
    write(&mut rt, "the pilot");
    press(&mut rt, "Shift+Enter");
    write(&mut rt, "of the ferry");
    let open = element(&rt, &field(&rt)).rect[3];
    press(&mut rt, "Enter");
    wait(&mut rt, 0.5);
    let after = element(&rt, "topic-a1").rect[3];
    assert!(outline(&rt).contains("Mai\nthe pilot\nof the ferry"));
    assert!(after > 2.0 * before && close(open, after), "{before} {open} {after}");
    // The topic below makes room.
    let (first, second) = (element(&rt, "topic-a1").rect, element(&rt, "topic-a2").rect);
    assert!(second[1] >= first[1] + first[3]);
}

#[test]
fn long_text_breaks_into_lines_while_it_is_written_and_afterwards() {
    let mut rt = at_topic("a1");
    write(&mut rt, "She had promised herself never to go back to the harbour after dark");
    let open = element(&rt, &field(&rt)).rect;
    press(&mut rt, "Enter");
    wait(&mut rt, 0.5);
    let after = element(&rt, "topic-a1").rect;
    assert!(open[2] < 280.0 && after[2] < 280.0 && close(open[3], after[3]), "{open:?} {after:?}");
}

#[test]
fn a_new_topic_without_text_goes_away_again() {
    let mut rt = at_topic("b");
    press(&mut rt, "Tab");
    assert_eq!(outline(&rt), WHOLE.replace("Places", "Places\n    "));
    press(&mut rt, "Escape");
    assert_eq!((outline(&rt), selected(&rt)), (WHOLE.into(), "Places".into()));
    // As if it had never been.
    let off = |key: &str| element(&rt, key).disabled;
    assert!(off("topic-undo") && off("topic-redo"));
}

#[test]
fn arrow_keys_go_from_topic_to_topic() {
    let mut rt = at_topic("a");
    for (key, wanted) in [
        ("ArrowRight", "Mai"),
        ("ArrowDown", "Jo"),
        ("ArrowLeft", "People"),
        ("ArrowDown", "Places"),
        ("Home", "Book"),
        ("ArrowLeft", "Time"),
    ] {
        press(&mut rt, key);
        assert_eq!(selected(&rt), wanted, "{key}");
    }
}

#[test]
fn space_folds_and_the_button_unfolds() {
    let mut rt = at_topic("a");
    press(&mut rt, "Space");
    wait(&mut rt, 0.5);
    assert!(!there(&rt, "topic-a1") && !there(&rt, "topic-a2"));
    assert_eq!(element(&rt, "fold-a").label.as_deref(), Some("Unfold 2 topics"));
    assert!(outline(&rt).contains("People+") && element(&rt, "topic-undo").disabled);
    click(&mut rt, "fold-a");
    wait(&mut rt, 0.5);
    assert!(there(&rt, "topic-a1") && outline(&rt) == WHOLE);
    // The keyboard stays with the map.
    press(&mut rt, "ArrowRight");
    assert_eq!(selected(&rt), "Mai");
    press(&mut rt, "Space");
    assert_eq!(outline(&rt), WHOLE, "nothing is inside");
}

#[test]
fn the_button_that_folds_shows_with_the_pointer() {
    let mut rt = at_topic("b");
    wait(&mut rt, 0.5);
    let shown = |rt: &Runtime<Window>| element(rt, "fold-a").opacity;
    assert!(shown(&rt) < 0.1);
    let (x, y) = at(&rt, "topic-a");
    rt.pointer_move(x, y);
    wait(&mut rt, 0.5);
    assert!(shown(&rt) > 0.9);
}

#[test]
fn alt_and_the_arrows_move_a_topic() {
    let mut rt = at_topic("a2");
    press(&mut rt, "Alt+ArrowUp");
    assert_eq!(outline(&rt), WHOLE.replace("    Mai\n    Jo", "    Jo\n    Mai"));
    press(&mut rt, "Alt+ArrowDown");
    press(&mut rt, "Alt+ArrowRight");
    assert_eq!(outline(&rt), WHOLE.replace("    Mai\n    Jo", "    Mai\n      Jo"));
    press(&mut rt, "Alt+ArrowLeft");
    press(&mut rt, "Alt+ArrowLeft");
    assert_eq!(outline(&rt), "Book\n  People\n    Mai\n  Jo\n  Places\n  Time");
    press(&mut rt, "Alt+ArrowLeft");
    wait(&mut rt, 0.5);
    assert!(at(&rt, "topic-a2").0 < at(&rt, "topic-r").0);
}

#[test]
fn delete_takes_a_topic_out_and_undo_brings_it_back() {
    let mut rt = at_topic("a1");
    press(&mut rt, "Delete");
    assert_eq!((outline(&rt), selected(&rt)), (WHOLE.replace("    Mai\n", ""), "Jo".into()));
    press(&mut rt, "Backspace");
    assert_eq!(selected(&rt), "People");
    press(&mut rt, "Mod+Z");
    press(&mut rt, "Mod+Z");
    assert_eq!((outline(&rt), selected(&rt)), (WHOLE.into(), "Mai".into()));
    press(&mut rt, "Mod+Shift+Z");
    assert_eq!(selected(&rt), "Jo");
    click(&mut rt, "topic-undo");
    assert_eq!(outline(&rt), WHOLE);
    click(&mut rt, "topic-redo");
    assert_eq!(selected(&rt), "Jo");
    press(&mut rt, "Home");
    press(&mut rt, "Delete");
    assert!(outline(&rt).starts_with("Book"), "the root stays");
}

#[test]
fn a_branch_is_copied_cut_and_pasted() {
    let mut rt = at_topic("a");
    press(&mut rt, "Mod+C");
    assert_eq!(copied(&mut rt).as_deref(), Some("People\n\tMai\n\tJo"));
    click_topic(&mut rt, "c");
    paste(&mut rt, "People\r\n\tMai\r\n\tJo");
    assert_eq!(outline(&rt), format!("{WHOLE}\n    People\n      Mai\n      Jo"));
    press(&mut rt, "Mod+X");
    assert_eq!((copied(&mut rt).as_deref(), outline(&rt)), (Some("People\n\tMai\n\tJo"), WHOLE.into()));
}

#[test]
fn an_outline_from_elsewhere_is_pasted_as_topics() {
    let mut rt = at_topic("b");
    paste(&mut rt, "- Harbour\n  - Pier\n- Island");
    assert_eq!(outline(&rt), WHOLE.replace("Places", "Places\n    Harbour\n      Pier\n    Island"));
    assert_eq!(selected(&rt), "Harbour");
    // While somebody writes, it is only text.
    press(&mut rt, "F2");
    paste(&mut rt, " at night");
    assert_eq!(selected(&rt), "Harbour at night");
}

#[test]
fn a_topic_is_dragged_into_another() {
    let mut rt = at_topic("a1");
    let (from, to) = (at(&rt, "topic-a1"), at(&rt, "topic-c"));
    pull(&mut rt, from, to);
    assert!(there(&rt, "ghost") && there(&rt, "hint") && there(&rt, "onto"));
    assert!(element(&rt, "topic-a1").opacity < 0.5, "the place it leaves is faded");
    rt.pointer_up(to.0, to.1);
    wait(&mut rt, 0.5);
    assert_eq!(outline(&rt), "Book\n  People\n    Jo\n  Places\n  Time\n    Mai");
    assert!(!there(&rt, "ghost") && at(&rt, "topic-a1").0 < at(&rt, "topic-c").0);
    press(&mut rt, "Mod+Z");
    assert_eq!(outline(&rt), WHOLE);
}

#[test]
fn a_topic_is_dragged_between_two_others_with_everything_inside_it() {
    let mut rt = at_topic("b");
    let (from, [x, y, _, h]) = (at(&rt, "topic-a"), element(&rt, "topic-b").rect);
    drag(&mut rt, from, (x + 30.0, y + h + 6.0));
    assert_eq!(outline(&rt), "Book\n  Places\n  Time\n  People\n    Mai\n    Jo");
    assert!(at(&rt, "topic-a").1 > at(&rt, "topic-b").1 && at(&rt, "topic-a").0 > at(&rt, "topic-r").0);
}

#[test]
fn escape_lets_a_dragged_topic_go_back() {
    let mut rt = at_topic("a1");
    let (from, to) = (at(&rt, "topic-a1"), at(&rt, "topic-c"));
    pull(&mut rt, from, to);
    press(&mut rt, "Escape");
    rt.pointer_up(to.0, to.1);
    settle(&mut rt);
    assert!(!there(&rt, "ghost") && outline(&rt) == WHOLE);
    // Far from everything it changes nothing either.
    drag(&mut rt, from, (990.0, 20.0));
    assert_eq!(outline(&rt), WHOLE);
}

#[test]
fn dragging_to_the_edge_moves_the_view_along() {
    let mut rt = at_topic("a1");
    let from = at(&rt, "topic-a1");
    let before = at(&rt, "topic-c").0;
    pull(&mut rt, from, (995.0, 350.0));
    wait(&mut rt, 0.5);
    assert!(at(&rt, "topic-c").0 < before - 50.0);
    press(&mut rt, "Escape");
    let after = at(&rt, "topic-c").0;
    wait(&mut rt, 0.5);
    assert_eq!(at(&rt, "topic-c").0, after, "then it stands still");
}

#[test]
fn the_ground_the_wheel_and_the_middle_button_move_the_view() {
    let mut rt = at_topic("b");
    let (x, y) = at(&rt, "topic-r");
    drag(&mut rt, (100.0, 100.0), (160.0, 130.0));
    let moved = |rt: &Runtime<Window>, dx: f32, dy: f32| {
        let now = at(rt, "topic-r");
        close(now.0, x + dx) && close(now.1, y + dy)
    };
    assert!(moved(&rt, 60.0, 30.0));
    wheel(&mut rt, (400.0, 300.0), 0.0, -50.0);
    assert!(moved(&rt, 60.0, -20.0));
    // Together with Shift a wheel goes across.
    rt.wheel_event(WheelEvent::new(0.0, 40.0).at(400.0, 300.0).mods(SHIFT));
    settle(&mut rt);
    assert!(moved(&rt, 100.0, -20.0));
    wheel(&mut rt, (400.0, 300.0), -40.0, 0.0);
    // Also from a topic, which the other button would drag.
    let from = at(&rt, "topic-a");
    rt.button_down(from.0, from.1, PointerButton::Middle);
    rt.pointer_move(from.0 - 60.0, from.1 + 20.0);
    rt.button_up(from.0 - 60.0, from.1 + 20.0, PointerButton::Middle);
    settle(&mut rt);
    assert!(moved(&rt, 0.0, 0.0) && outline(&rt) == WHOLE);
}

#[test]
fn control_and_the_wheel_zoom_around_the_pointer() {
    let mut rt = at_topic("b");
    let place = at(&rt, "topic-a");
    zoom_wheel(&mut rt, place, 1.0);
    let after = at(&rt, "topic-a");
    assert!(close(after.0, place.0) && close(after.1, place.1));
    assert!(element(&rt, "topic-a").scale > 1.2 && words(&rt).contains("126%"));
    // Two fingers do the same.
    rt.magnify_event(rune::MagnifyEvent::new(-0.5).at(place.0, place.1));
    settle(&mut rt);
    assert!(words(&rt).contains("63%"), "{}", words(&rt));
}

#[test]
fn keys_and_buttons_zoom() {
    let mut rt = at_topic("b");
    let shows = |rt: &mut Runtime<Window>, percent: &str| {
        wait(rt, 0.5);
        assert!(words(rt).contains(percent), "not {percent}: {}", words(rt));
    };
    press(&mut rt, "Mod+=");
    shows(&mut rt, "125%");
    press(&mut rt, "Mod+-");
    shows(&mut rt, "100%");
    click(&mut rt, "zoom-in");
    click(&mut rt, "zoom-in");
    shows(&mut rt, "156%");
    click(&mut rt, "zoom-actual");
    shows(&mut rt, "100%");
    click(&mut rt, "zoom-out");
    shows(&mut rt, "80%");
    press(&mut rt, "Mod+0");
    shows(&mut rt, "100%");
    let place = at(&rt, "topic-r");
    drag(&mut rt, (100.0, 100.0), (900.0, 600.0));
    click(&mut rt, "zoom-all");
    shows(&mut rt, "100%");
    let now = at(&rt, "topic-r");
    assert!(close(now.0, place.0) && close(now.1, place.1));
}

#[test]
fn what_is_selected_comes_into_view() {
    let mut rt = at_topic("a");
    drag(&mut rt, (100.0, 100.0), (900.0, 100.0));
    assert!(at(&rt, "topic-a1").0 > 1000.0);
    press(&mut rt, "ArrowRight");
    wait(&mut rt, 0.5);
    let [x, _, w, _] = element(&rt, "topic-a1").rect;
    assert!(x + w <= 1000.0 - 50.0);
}

#[test]
fn a_new_topic_comes_out_of_the_one_it_belongs_to() {
    let mut rt = at_topic("b");
    let end = element(&rt, "topic-b").rect;
    press(&mut rt, "Tab");
    write(&mut rt, "x");
    let far = element(&rt, &field(&rt)).rect[0];
    assert!(far > end[0] + end[2], "who writes finds it in its place at once");
    press(&mut rt, "Enter");
    // Without anybody writing, things glide.
    click_topic(&mut rt, "a");
    press(&mut rt, "Space");
    let on_the_way = at(&rt, "topic-b").1;
    wait(&mut rt, 0.5);
    assert_ne!(at(&rt, "topic-b").1, on_the_way);
    // What unfolds comes out of its topic.
    press(&mut rt, "Space");
    let start = at(&rt, "topic-a1").0;
    wait(&mut rt, 0.5);
    assert!(at(&rt, "topic-a1").0 > start + 5.0);
}

#[test]
fn a_topic_is_renamed_with_a_double_press() {
    let mut rt = at_topic("b");
    let at = at(&rt, "topic-c");
    double_press_at(&mut rt, at);
    assert!(writing(&rt));
    write(&mut rt, "s");
    // A press beside it keeps what was written.
    press_at(&mut rt, (60.0, 60.0));
    assert_eq!((outline(&rt), writing(&rt)), (WHOLE.replace("Time", "Times"), false));
    wait(&mut rt, 1.0);
    double_press_at(&mut rt, (60.0, 60.0));
    assert!(!writing(&rt), "nothing is there");
}

#[test]
fn going_elsewhere_keeps_what_was_written() {
    let mut rt = at_topic("a1");
    write(&mut rt, "Hoa");
    press(&mut rt, "Shift+Tab");
    assert!(focused(&rt) != Some(field(&rt)) && !writing(&rt));
    assert_eq!(outline(&rt), WHOLE.replace("Mai", "Hoa"));
}

#[test]
fn the_menu_of_a_topic_does_what_it_says() {
    let mut rt = at_topic("b");
    let mai = at(&rt, "topic-a1");
    right_press_at(&mut rt, mai);
    assert_eq!(
        menu(&rt),
        [
            "Edit",
            "Add a topic inside",
            "Add a topic after it",
            "Colour",
            "Link a note",
            "Cut",
            "Copy",
            "Paste inside",
            "Remove"
        ]
    );
    choose(&mut rt, "Colour");
    assert_eq!(menu(&rt), ["None", "Green", "Blue", "Rose", "Sand"]);
    choose(&mut rt, "Blue");
    assert_eq!(outline(&rt), WHOLE.replace("Mai", "Mai (2)"));
    let items: [(&str, &str); 3] =
        [("Edit", "Mai!"), ("Add a topic inside", "Mai\n      !"), ("Add a topic after it", "Mai\n    !")];
    for (label, wanted) in items {
        right_press_at(&mut rt, mai);
        choose(&mut rt, label);
        assert!(writing(&rt), "{label}");
        write(&mut rt, "!");
        press(&mut rt, "Enter");
        assert_eq!(outline(&rt).replace(" (2)", ""), WHOLE.replace("Mai", wanted), "{label}");
        press(&mut rt, "Mod+Z");
        wait(&mut rt, 0.5);
    }
    right_press_at(&mut rt, mai);
    choose(&mut rt, "Copy");
    assert_eq!(copied(&mut rt).as_deref(), Some("Mai"));
    right_press_at(&mut rt, mai);
    choose(&mut rt, "Paste inside");
    assert_eq!(outline(&rt), WHOLE.replace("Mai", "Mai (2)\n      Mai (2)"), "the colour comes along");
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 0.5);
    right_press_at(&mut rt, mai);
    choose(&mut rt, "Cut");
    assert_eq!((copied(&mut rt).as_deref(), outline(&rt)), (Some("Mai"), WHOLE.replace("    Mai\n", "")));
    let jo = at(&rt, "topic-a2");
    right_press_at(&mut rt, jo);
    choose(&mut rt, "Remove");
    assert_eq!(outline(&rt), "Book\n  People\n  Places\n  Time");
}

#[test]
fn the_menu_opens_from_the_keyboard_and_from_its_button() {
    let mut rt = at_topic("a");
    rt.key(rune::KeyEvent { key: rune::Key::ContextMenu, mods: NONE });
    settle(&mut rt);
    assert!(menu(&rt).contains(&"Fold"));
    press(&mut rt, "Escape");
    assert_eq!(focused(&rt), Some(field(&rt)), "the keyboard is back with the map");
    press(&mut rt, "Shift+F10");
    choose(&mut rt, "Fold");
    assert!(outline(&rt).contains("People+"));
    click(&mut rt, "topic-more-1");
    choose(&mut rt, "Unfold");
    assert_eq!(outline(&rt), WHOLE);
    press(&mut rt, "Home");
    click(&mut rt, "topic-more-1");
    assert_eq!(menu(&rt), ["Edit", "Add a topic inside", "Colour", "Link a note", "Copy", "Paste inside"]);
}

#[test]
fn the_tools_add_and_colour_a_topic() {
    let mut rt = at_topic("c");
    click(&mut rt, "topic-colour-1");
    choose(&mut rt, "Sand");
    assert_eq!(outline(&rt), WHOLE.replace("Time", "Time (4)"));
    click(&mut rt, "topic-colour-1");
    choose(&mut rt, "None");
    assert_eq!(outline(&rt), WHOLE);
    click(&mut rt, "topic-add");
    write(&mut rt, "Winter");
    press(&mut rt, "Enter");
    assert_eq!(outline(&rt), format!("{WHOLE}\n    Winter"));
}

fn linked(rt: &Runtime<Window>) -> Value {
    map(rt).read()["notes"].clone()
}

#[test]
fn a_note_is_linked_and_opened_beside() {
    let library = Library::open();
    library.note("n1", "The harbour", json!({ "icon": "boat" })).note("n2", "Harbour master", json!({}));
    let mut rt = show(&stored(), false);
    click_topic(&mut rt, "b");
    click(&mut rt, "topic-link");
    wait(&mut rt, 0.2);
    assert!(words(&rt).contains("Harbour master") && words(&rt).contains("The ferry"), "{}", words(&rt));
    write(&mut rt, "master");
    wait(&mut rt, 0.3);
    assert!(there(&rt, "choice-0") && !there(&rt, "choice-1"));
    press(&mut rt, "Escape");
    assert!(!there(&rt, "picker") && linked(&rt) == json!([]));
    assert_eq!(focused(&rt), Some(field(&rt)));

    click(&mut rt, "topic-link");
    // Enter comes before the list is there, and waits for it.
    write(&mut rt, "harbour");
    press(&mut rt, "ArrowDown");
    press(&mut rt, "Enter");
    wait(&mut rt, 0.5);
    assert_eq!(linked(&rt), json!(["n1"]));
    assert_eq!(element(&rt, "sign-b").label.as_deref(), Some("Open “The harbour” beside"));
    click(&mut rt, "sign-b");
    press(&mut rt, "Mod+Enter");
    let place = at(&rt, "topic-b");
    right_press_at(&mut rt, place);
    choose(&mut rt, "Open the note beside");
    assert_eq!(left(&mut rt), ["n1 Beside", "n1 Beside", "n1 Beside"]);

    // It was renamed, and then deleted.
    let id = rt.state.the::<Shown>().0;
    library.delete("n1");
    let changes = Changes { notes: vec!["n1".into()], ..Changes::default() };
    changed(id, &mut rt.state, &changes);
    settle(&mut rt);
    assert_eq!(element(&rt, "sign-b").label.as_deref(), Some("The linked note was deleted"));
    press(&mut rt, "Mod+Enter");
    assert!(left(&mut rt).is_empty());
    right_press_at(&mut rt, place);
    choose(&mut rt, "Remove the link");
    assert!(!there(&rt, "sign-b") && linked(&rt) == json!([]));
}

#[test]
fn a_press_beside_the_list_closes_it() {
    Library::open().note("n1", "The harbour", json!({}));
    let mut rt = show(&json!({}), false);
    click(&mut rt, "topic-link");
    wait(&mut rt, 0.2);
    press_at(&mut rt, (60.0, 60.0));
    assert!(!there(&rt, "picker"));
    // A topic without text takes the title of its note.
    click(&mut rt, "topic-link");
    wait(&mut rt, 0.2);
    click(&mut rt, "choice-0");
    wait(&mut rt, 0.2);
    assert_eq!(outline(&rt), "The harbour");
}

#[test]
fn a_map_that_can_not_be_edited_can_be_looked_at_and_copied() {
    Library::open();
    let mut rt = show(&stored(), true);
    click_topic(&mut rt, "a");
    for key in ["Enter", "Tab", "F2", "Delete", "Alt+ArrowUp", "Shift+Enter", "Mod+X"] {
        click_topic(&mut rt, "a");
        press(&mut rt, key);
        assert!(!writing(&rt) && outline(&rt) == WHOLE, "{key}");
    }
    click_topic(&mut rt, "a");
    write(&mut rt, "x");
    paste(&mut rt, "y");
    assert_eq!((outline(&rt), map(&rt).edits()), (WHOLE.into(), 0));
    let (from, to) = (at(&rt, "topic-a1"), at(&rt, "topic-c"));
    drag(&mut rt, from, to);
    assert_eq!(outline(&rt), WHOLE);
    assert!(!there(&rt, "topic-add") && !there(&rt, "topic-undo") && there(&rt, "topic-more-1"));
    click_topic(&mut rt, "a");
    click(&mut rt, "topic-more-1");
    assert_eq!(menu(&rt), ["Fold", "Copy"]);
    choose(&mut rt, "Fold");
    assert!(!there(&rt, "topic-a1"));
    assert_eq!(map(&rt).edits(), 0, "that isn't kept");
}

fn replace(rt: &mut Runtime<Window>, content: &Value) {
    let id = rt.state.the::<Shown>().0;
    rt.state.get_mut(id).unwrap().replace(content);
    wait(rt, 0.5);
}

#[test]
fn changes_from_another_device_come_in_while_somebody_writes() {
    let mut rt = at_topic("a1");
    let before = (at(&rt, "surface"), map(&rt).edits());
    let mut other = stored();
    other["root"]["children"][0]["children"][0]["text"] = json!("Mai Trần");
    other["root"]["children"][1]["text"] = json!("Harbours");
    press(&mut rt, "F2");
    replace(&mut rt, &other);
    assert!(writing(&rt) && selected(&rt) == "Mai Trần" && words(&rt).contains("Harbours"));
    write(&mut rt, "!");
    press(&mut rt, "Enter");
    assert!(outline(&rt).contains("Mai Trần!"));
    assert_eq!(at(&rt, "surface"), before.0, "what was in view stays in view");
    press(&mut rt, "Mod+Z");
    press(&mut rt, "Mod+Z");
    assert!(outline(&rt).contains("Harbours"), "undo doesn't take back what another device wrote");
    // The topic is gone, so the one above it is selected.
    other["root"]["children"][0]["children"] = json!([]);
    replace(&mut rt, &other);
    assert_eq!((selected(&rt), outline(&rt).contains("Mai")), ("People".into(), false));
}

#[test]
fn every_change_counts_as_an_edit_and_nothing_else_does() {
    let mut rt = at_topic("a1");
    let start = map(&rt).edits();
    press(&mut rt, "ArrowDown");
    press(&mut rt, "F2");
    press(&mut rt, "Escape");
    press(&mut rt, "Mod+=");
    assert_eq!(map(&rt).edits(), start);
    write(&mut rt, "ab");
    assert_eq!(map(&rt).edits(), start + 2);
    press(&mut rt, "Enter");
    assert_eq!(map(&rt).edits(), start + 3);
}

#[test]
fn an_input_method_writes_into_the_selected_topic() {
    let mut rt = at_topic("a1");
    rt.ime(Ime::Preedit("chuan".into(), None, vec![]));
    settle(&mut rt);
    assert!(writing(&rt), "what it holds can be seen");
    let [x, y, ..] = rt.ime_area().unwrap();
    let [left, top, ..] = element(&rt, &field(&rt)).rect;
    assert!(x >= left && y >= top && y < top + 40.0);
    rt.ime(Ime::Commit("船长".into()));
    settle(&mut rt);
    assert!(outline(&rt).contains("船长"));
    press(&mut rt, "Enter");
    assert_eq!(outline(&rt), WHOLE.replace("Mai", "船长"));
    // What it still holds is kept when somebody goes on elsewhere.
    rt.ime(Ime::Preedit("hai".into(), None, vec![]));
    settle(&mut rt);
    click_topic(&mut rt, "c");
    assert_eq!((outline(&rt), selected(&rt)), (WHOLE.replace("Mai", "hai"), "Time".into()));
}

#[test]
fn a_finger_selects_and_drags_without_calling_up_the_keyboard() {
    Library::open();
    let mut rt = show(&stored(), false);
    let ((x, y), (to_x, to_y)) = (at(&rt, "topic-a1"), at(&rt, "topic-c"));
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.touch(1, TouchPhase::Ended, x, y, 0.05);
    settle(&mut rt);
    assert_eq!((selected(&rt), focused(&rt)), ("Mai".into(), None));
    rt.touch(1, TouchPhase::Started, x, y, 2.0);
    for step in 1..=10 {
        let part = step as f32 / 10.0;
        rt.touch(1, TouchPhase::Moved, x + (to_x - x) * part, y + (to_y - y) * part, 2.0 + f64::from(part) * 0.2);
        rt.frame(0.02);
    }
    rt.touch(1, TouchPhase::Ended, to_x, to_y, 2.3);
    wait(&mut rt, 0.5);
    assert_eq!(outline(&rt), "Book\n  People\n    Jo\n  Places\n  Time\n    Mai");
}

#[test]
fn two_fingers_move_and_scale_the_view_and_let_go_of_what_one_held() {
    Library::open();
    let mut rt = show(&stored(), false);
    let (x, y) = at(&rt, "topic-a1");
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.touch(1, TouchPhase::Moved, x, y + 40.0, 0.05);
    rt.frame(0.02);
    rt.touch(2, TouchPhase::Started, x + 100.0, y + 40.0, 0.1);
    for step in 1..=5 {
        rt.touch(2, TouchPhase::Moved, x + 100.0 + 20.0 * step as f32, y + 40.0, 0.1 + 0.02 * f64::from(step));
        rt.frame(0.02);
    }
    rt.touch(1, TouchPhase::Ended, x, y + 40.0, 0.4);
    rt.touch(2, TouchPhase::Ended, x + 200.0, y + 40.0, 0.4);
    wait(&mut rt, 0.5);
    assert_eq!(outline(&rt), WHOLE);
    assert!(element(&rt, "topic-a").scale > 1.5, "{}", element(&rt, "topic-a").scale);
}

#[test]
fn a_large_map_draws_what_can_be_seen() {
    Library::open();
    let children: Vec<Value> = (0..400)
        .map(|i| json!({ "id": format!("t{i}"), "text": format!("Topic {i}"), "side": "right", "children": [] }))
        .collect();
    let mut rt = show(&json!({ "root": { "id": "r", "text": "All", "children": children } }), false);
    let drawn = |rt: &Runtime<Window>| rt.elements().iter().filter(|e| e.role == "treeitem").count();
    assert!(drawn(&rt) > 10 && drawn(&rt) < 150, "{}", drawn(&rt));
    wheel(&mut rt, (400.0, 300.0), 0.0, 4000.0);
    assert!(there(&rt, "topic-t118") && !there(&rt, "topic-t60") && !there(&rt, "topic-t200"));
    // The selected one is always there, for a screen reader.
    assert!(there(&rt, "topic-r"));
}

#[test]
fn a_screen_reader_finds_a_tree() {
    let mut rt = at_topic("a");
    let item = |rt: &Runtime<Window>, id: &str| element(rt, &format!("topic-{id}"));
    assert_eq!((item(&rt, "a").role, item(&rt, "a").label.as_deref()), ("treeitem", Some("People")));
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("Arrow keys go from topic to topic.") && tree.contains("Mind map"));
    press(&mut rt, "ArrowRight");
    assert_eq!(selected(&rt), "Mai");
}

#[test]
fn a_note_shows_a_picture_of_the_map() {
    fn note(w: &Window, _: &mut Cx<Window>) -> El {
        let content = w.the::<Value>();
        col().w_full().h_full().child(col().w(400.0).child(preview(content, w)))
    }
    Library::open();
    let mut folded = stored();
    folded["root"]["children"][0]["folded"] = json!(true);
    folded["root"]["children"][1]["note"] = json!("n1");
    let rt = open(note, |w| w.set(folded));
    let said = words(&rt);
    assert!(["Book", "People", "Places", "Time", "+2"].iter().all(|text| said.contains(text)) && !said.contains("Mai"));
    let picture = rt.elements().into_iter().find(|e| e.role == "img").unwrap();
    assert!(close(picture.rect[2], 400.0) && picture.label.as_deref() == Some("Book"));
    let last =
        rt.elements().into_iter().filter(|e| e.text.is_some()).map(|e| e.rect[0] + e.rect[2]).fold(0.0, f32::max);
    assert!(last <= 400.0, "it fits into the note: {last}");
}

#[test]
fn the_picture_for_the_export_is_an_svg() {
    let svg = to_svg(&stored());
    assert!(svg.starts_with("<svg xmlns=") && svg.ends_with("</svg>"));
    assert!(["Book", "People", "Mai", "Jo", "Places", "Time"].iter().all(|text| svg.contains(&format!(">{text}<"))));
}

#[test]
fn shortcuts_show_in_the_help_text() {
    let mut rt = show(&json!({}), false);
    settle(&mut rt);
    let wanted = format!("{} one after it.", keys::write("Enter"));
    assert!(words(&rt).replace('\n', " ").contains(&wanted));
}

#[test]
fn escape_reaches_the_window_when_there_is_nothing_to_give_up() {
    let mut rt = at_topic("a");
    press(&mut rt, "F2");
    press(&mut rt, "Escape");
    assert!(left(&mut rt).is_empty());
    press(&mut rt, "Escape");
    assert_eq!((left(&mut rt), focused(&rt)), (vec!["Escape".into()], Some(field(&rt))));
}

#[test]
fn two_maps_next_to_each_other_do_not_get_in_each_others_way() {
    struct Both([Id<Mindmap>; 2]);
    fn both(w: &Window, cx: &mut Cx<Window>) -> El {
        let ids = w.the::<Both>().0;
        let maps = ids.map(|id| col().w(500.0).h_full().child(view(id, w, cx)));
        row().w_full().h_full().children(maps).children(overlays(w))
    }
    Library::open();
    let mut rt = open(both, |w| {
        let ids = [(); 2].map(|()| w.add(Mindmap::new(&stored(), "Novel", false)));
        w.set(Both(ids));
    });
    click(&mut rt, "topic-more-2");
    let (menu_at, button) = (element(&rt, "menu").rect, element(&rt, "topic-more-2").rect);
    assert!(menu_at[0] >= 500.0 && close(menu_at[1] + menu_at[3], button[1] - 4.0), "{menu_at:?} {button:?}");
    press(&mut rt, "Escape");
    let second = rt.state.the::<Both>().0[1];
    rt.update(|_, tx| focus(second, tx));
    settle(&mut rt);
    write(&mut rt, "Other");
    press(&mut rt, "Enter");
    let texts = rt.state.the::<Both>().0.map(|id| rt.state.get(id).unwrap().read()["root"]["text"].clone());
    assert_eq!(texts, ["Book", "Other"]);
}

#[test]
fn nothing_glides_for_who_does_not_want_that() {
    Library::open();
    let mut rt = show(&stored(), false);
    rt.set_system_reduced_motion(true);
    click_topic(&mut rt, "a");
    press(&mut rt, "Space");
    let folded = at(&rt, "topic-b");
    press(&mut rt, "Mod+=");
    let zoomed = at(&rt, "topic-b");
    wait(&mut rt, 0.5);
    assert!(folded != zoomed && at(&rt, "topic-b") == zoomed);
}

#[test]
fn a_list_that_can_not_be_read_says_why() {
    Library::open().breaks("search.titles", true);
    let mut rt = show(&stored(), false);
    click(&mut rt, "topic-link");
    wait(&mut rt, 0.2);
    assert!(words(&rt).contains("The disk is full."));
}

#[test]
fn a_finger_sees_the_buttons_that_fold() {
    Library::open();
    let mut rt = show(&stored(), false);
    let (x, y) = at(&rt, "topic-b");
    assert!(element(&rt, "fold-a").opacity < 0.1);
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.touch(1, TouchPhase::Ended, x, y, 0.05);
    wait(&mut rt, 0.5);
    assert!(element(&rt, "fold-a").opacity > 0.9);
}

#[test]
fn a_map_can_be_closed_for_editing_and_opened_again() {
    let mut rt = at_topic("a1");
    write(&mut rt, "Hoa");
    let own = rt.state.the::<Shown>().0;
    let set = |rt: &mut Runtime<Window>, readonly: bool| {
        rt.update(|w, _| w.get_mut(own).unwrap().set_readonly(readonly));
        settle(rt);
    };
    set(&mut rt, true);
    let (kept, written) = (map(&rt).edits(), WHOLE.replace("Mai", "Hoa"));
    assert_eq!((outline(&rt), writing(&rt)), (written.clone(), false));
    write(&mut rt, "x");
    click_topic(&mut rt, "a");
    press(&mut rt, "Space");
    assert_eq!(map(&rt).edits(), kept);
    press(&mut rt, "Space");
    set(&mut rt, false);
    assert_eq!((map(&rt).edits(), outline(&rt)), (kept, written));
    press(&mut rt, "Delete");
    assert_eq!(map(&rt).edits(), kept + 1);
}
