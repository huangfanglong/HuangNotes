//! A relation map, used as somebody at the keyboard, with a mouse or with a finger would.

use huangnotes_base::testing::{click, press, settle, wait, words, write};
use huangnotes_base::types::Changes;
use huangnotes_base::ui::overlays;
use huangnotes_base::{Id, Window, pictures};
use rune::{Cx, El, Runtime, TouchPhase, col, el};
use serde_json::{Value, json};

use super::{RelationMap, changed, focus, view};
use crate::testing::library::Library;
use crate::testing::*;

struct Shown(Id<RelationMap>);

/// The map, and a line of the tree above it.
fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    let tree = el().key("tree-line").w(200.0).h(20.0).fill(w.theme.panel);
    let tree = tree.drag_payload(Notes(vec!["ferry".into(), "mai".into()]));
    let base = col().w_full().h_full().child(tree).child(view(w.the::<Shown>().0, w, cx));
    base.children(overlays(w))
}

fn library() -> Library {
    let library = Library::open();
    library
        .note("mai", "Mai Trần", json!({ "icon": "user" }))
        .note("jo", "Jo", json!({}))
        .note("han", "Hân", json!({}))
        .note("ferry", "The ferry", json!({ "kind": "book" }));
    library
}

fn stored() -> Value {
    json!({ "type": "map", "notes": ["mai", "jo", "han"], "places": [
        { "note": "mai", "x": 0, "y": 0 }, { "note": "jo", "x": 300, "y": 40 }, { "note": "han", "x": 0, "y": 200 }],
        "texts": [{ "id": "t", "x": 260, "y": 200, "text": "Harbour" }] })
}

fn show(content: &Value, readonly: bool) -> Runtime<Window> {
    open(page, |w| {
        let map = w.add(RelationMap::new(content, "Family", readonly));
        w.set(Shown(map));
    })
}

fn id(rt: &Runtime<Window>) -> Id<RelationMap> {
    rt.state.the::<Shown>().0
}

fn map(rt: &Runtime<Window>) -> &RelationMap {
    rt.state.get(id(rt)).unwrap()
}

/// The place that is stored for a card.
fn place(rt: &Runtime<Window>, note: &str) -> (i64, i64) {
    let content = map(rt).read();
    let one = content["places"].as_array().unwrap().iter().find(|one| one["note"] == note).unwrap().clone();
    (one["x"].as_i64().unwrap(), one["y"].as_i64().unwrap())
}

fn notes(rt: &Runtime<Window>) -> Value {
    map(rt).read()["notes"].clone()
}

fn texts(rt: &Runtime<Window>) -> Vec<String> {
    let content = map(rt).read();
    content["texts"].as_array().unwrap().iter().map(|one| one["text"].as_str().unwrap().to_owned()).collect()
}

/// The keys of what is selected, in the order of the map.
fn picked(rt: &Runtime<Window>) -> Vec<String> {
    let map = map(rt);
    let own = |id: &&str| map.map.picked.contains(*id);
    let items = map.items();
    let cards = items.cards.iter().map(|card| &card.id[..]).filter(own).map(|id| format!("card-{id}"));
    cards.chain(items.texts.iter().map(|text| &text.id[..]).filter(own).map(|id| format!("text-{id}"))).collect()
}

fn press_on(rt: &mut Runtime<Window>, key: &str) {
    let at = at(rt, key);
    press_at(rt, at);
    // The next press is not the second one of two.
    wait(rt, 1.0);
}

fn free(rt: &Runtime<Window>) -> (f32, f32) {
    let (x, y) = at(rt, "card-mai");
    (x + 160.0, y + 110.0)
}

#[test]
fn an_empty_map_says_how_to_begin() {
    library();
    let mut rt = show(&json!({}), false);
    assert!(words(&rt).contains("This map is empty") && words(&rt).contains("drag them here from the tree"));
    assert!(element(&rt, "map-tidy").disabled);
    click(&mut rt, "map-add-1");
    wait(&mut rt, 0.2);
    for (count, name) in ["Mai", "Jo"].into_iter().enumerate() {
        write(&mut rt, name);
        press(&mut rt, "Enter");
        wait(&mut rt, 0.5);
        // The list stays open for the next one.
        assert!(there(&rt, "picker") && notes(&rt).as_array().unwrap().len() == count + 1);
    }
    // What is on the map can't be chosen again.
    write(&mut rt, "mai");
    wait(&mut rt, 0.3);
    press(&mut rt, "Enter");
    press(&mut rt, "Escape");
    wait(&mut rt, 0.5);
    assert_eq!(notes(&rt), json!(["mai", "jo"]));
    assert!(!there(&rt, "picker") && !words(&rt).contains("This map is empty"));
    let (first, second) = (element(&rt, "card-mai").rect, element(&rt, "card-jo").rect);
    assert!(first[0] + first[2] < second[0] || first[1] + first[3] < second[1] || second[1] + second[3] < first[1]);
    assert_eq!(picked(&rt), ["card-jo"]);
}

#[test]
fn notes_are_added_where_the_menu_was_opened() {
    library();
    let mut rt = show(&stored(), false);
    let at_ = free(&rt);
    right_press_at(&mut rt, at_);
    assert_eq!(menu(&rt), ["Add notes here", "Add a text here", "Show everything"]);
    choose(&mut rt, "Add notes here");
    write(&mut rt, "ferry");
    wait(&mut rt, 0.3);
    click(&mut rt, "choice-0");
    wait(&mut rt, 0.3);
    // The keyboard is still with the list, for the next one.
    assert_eq!(focused(&rt).as_deref(), Some("picker-field"));
    press(&mut rt, "Escape");
    wait(&mut rt, 0.5);
    let now = at(&rt, "card-ferry");
    assert!(close(now.0, at_.0) && close(now.1, at_.1), "{now:?} {at_:?}");
}

#[test]
fn notes_are_dropped_from_the_tree() {
    library();
    let mut rt = show(&json!({ "places": [{ "note": "mai", "x": 0, "y": 0 }] }), false);
    pull(&mut rt, (50.0, 10.0), (300.0, 500.0));
    assert!(map(&rt).pointer.dropping, "the map shows that it takes them");
    rt.pointer_up(300.0, 500.0);
    wait(&mut rt, 0.5);
    // One of them was there already.
    assert_eq!(notes(&rt), json!(["mai", "ferry"]));
    let now = at(&rt, "card-ferry");
    assert!(close(now.0, 300.0) && close(now.1, 500.0) && !map(&rt).pointer.dropping);

    let mut rt = show(&json!({}), true);
    drag(&mut rt, (50.0, 10.0), (300.0, 500.0));
    assert_eq!(notes(&rt), json!([]));
}

#[test]
fn a_card_is_dragged_and_undo_brings_it_back() {
    library();
    let mut rt = show(&stored(), false);
    let (x, y) = at(&rt, "card-mai");
    drag(&mut rt, (x, y), (x + 101.0, y + 53.0));
    assert_eq!((place(&rt, "mai"), picked(&rt)), ((101, 53), vec!["card-mai".into()]));
    press(&mut rt, "Mod+Z");
    assert_eq!(place(&rt, "mai"), (0, 0));
    press(&mut rt, "Mod+Shift+Z");
    assert_eq!(place(&rt, "mai"), (101, 53));
    click(&mut rt, "map-undo");
    click(&mut rt, "map-redo");
    wait(&mut rt, 0.5);
    assert_eq!(place(&rt, "mai"), (101, 53));
    // Escape gives up.
    let from = at(&rt, "card-mai");
    pull(&mut rt, from, (x + 300.0, y + 300.0));
    press(&mut rt, "Escape");
    rt.pointer_up(x + 300.0, y + 300.0);
    wait(&mut rt, 0.5);
    assert_eq!(place(&rt, "mai"), (101, 53));
    assert!(close(at(&rt, "card-mai").0, from.0));
}

#[test]
fn cards_line_up_with_others_unless_alt_is_held() {
    library();
    let mut rt = show(&stored(), false);
    let (x, y) = at(&rt, "card-jo");
    // Four points from being level with the first card.
    pull(&mut rt, (x, y), (x + 20.0, y - 36.0));
    let line = rt.elements().into_iter().filter(|e| e.fill == rt.state.theme.accent && e.rect[3] == 1.0).count();
    assert!(line > 0, "a line shows with what");
    rt.pointer_up(x + 20.0, y - 36.0);
    wait(&mut rt, 0.5);
    assert_eq!(place(&rt, "jo"), (320, 0));
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 1.0);
    hold(&mut rt, ALT);
    drag(&mut rt, (x, y), (x + 20.0, y - 36.0));
    hold(&mut rt, NONE);
    assert_eq!(place(&rt, "jo"), (320, 4));
}

#[test]
fn several_are_selected_and_dragged_together() {
    library();
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "card-mai");
    hold(&mut rt, SHIFT);
    press_on(&mut rt, "text-t");
    press_on(&mut rt, "card-jo");
    press_on(&mut rt, "card-jo");
    hold(&mut rt, NONE);
    assert_eq!(picked(&rt), ["card-mai", "text-t"]);
    let (x, y) = at(&rt, "text-t");
    hold(&mut rt, ALT);
    drag(&mut rt, (x, y), (x + 50.0, y + 130.0));
    hold(&mut rt, NONE);
    assert_eq!((place(&rt, "mai"), place(&rt, "jo")), ((50, 130), (300, 40)));
    assert_eq!(map(&rt).read()["texts"][0]["x"], 310);
    // Let go at once, the press is about the one.
    press_on(&mut rt, "card-mai");
    assert_eq!(picked(&rt), ["card-mai"]);
    let ground = free(&rt);
    press_at(&mut rt, ground);
    assert!(picked(&rt).is_empty());
}

#[test]
fn a_frame_selects_what_it_touches() {
    library();
    let mut rt = show(&stored(), false);
    let (mai, jo) = (at(&rt, "card-mai"), at(&rt, "card-jo"));
    let corner = (mai.0 - 120.0, mai.1 - 60.0);
    hold(&mut rt, SHIFT);
    pull(&mut rt, corner, (jo.0, jo.1));
    assert!(there(&rt, "frame"));
    rt.pointer_up(jo.0, jo.1);
    settle(&mut rt);
    hold(&mut rt, NONE);
    assert_eq!(picked(&rt), ["card-mai", "card-jo"]);
    assert!(!there(&rt, "frame"));
    // The tool does it without Shift, and begins anew.
    click(&mut rt, "map-frame");
    let han = at(&rt, "card-han");
    drag(&mut rt, (han.0 - 120.0, han.1 + 60.0), han);
    assert_eq!(picked(&rt), ["card-han"]);
    pull(&mut rt, corner, mai);
    press(&mut rt, "Escape");
    rt.pointer_up(mai.0, mai.1);
    settle(&mut rt);
    assert!(picked(&rt).is_empty());
    click(&mut rt, "map-frame");
    let before = at(&rt, "card-mai").0;
    drag(&mut rt, corner, (corner.0 + 40.0, corner.1));
    assert!(close(at(&rt, "card-mai").0, before + 40.0), "the view moves again");
}

#[test]
fn arrow_keys_move_what_is_selected() {
    library();
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "card-mai");
    press(&mut rt, "ArrowRight");
    press(&mut rt, "ArrowDown");
    press(&mut rt, "Shift+ArrowLeft");
    assert_eq!(place(&rt, "mai"), (-32, 8));
    press(&mut rt, "Mod+Z");
    assert_eq!(place(&rt, "mai"), (0, 0), "that was one step");
    press(&mut rt, "Escape");
    press(&mut rt, "ArrowRight");
    assert_eq!((place(&rt, "mai"), picked(&rt).len()), ((0, 0), 0));
    press(&mut rt, "Mod+A");
    assert_eq!(picked(&rt).len(), 4);
}

#[test]
fn tab_goes_from_card_to_card_and_on_to_the_relations() {
    library().relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), false);
    let mut order = Vec::new();
    for _ in 0..5 {
        press(&mut rt, "Tab");
        let key = focused(&rt).unwrap_or_default();
        assert!(key.starts_with("relation") || picked(&rt) == [key.clone()], "{key}");
        order.push(key);
    }
    assert_eq!(order, ["card-mai", "card-jo", "card-han", "text-t", "relation-rel1"]);
    let label = element(&rt, "relation-rel1");
    assert_eq!((label.role, label.label.as_deref()), ("button", Some("Mai Trần sister of Jo")));
    assert_eq!(label.text_color, None);
    assert_eq!(element(&rt, "card-mai").label.as_deref(), Some("Mai Trần. sister of Jo"));
    assert_eq!(element(&rt, "card-jo").label.as_deref(), Some("Jo. Mai Trần sister of"));
    press(&mut rt, "Enter");
    assert!(words(&rt).contains("How is Mai Trần related to Jo?"));
}

#[test]
fn what_the_keyboard_reaches_comes_into_view() {
    library();
    let mut rt = show(&stored(), false);
    let corner = (at(&rt, "card-mai").0 - 120.0, at(&rt, "card-mai").1 - 60.0);
    drag(&mut rt, corner, (corner.0 + 900.0, corner.1));
    assert!(at(&rt, "card-mai").0 > 1000.0);
    press(&mut rt, "Tab");
    wait(&mut rt, 0.5);
    let [x, _, w, _] = element(&rt, "card-mai").rect;
    assert!(x + w < 1000.0);
}

#[test]
fn notes_open_from_the_map() {
    library();
    let mut rt = show(&stored(), false);
    let jo = at(&rt, "card-jo");
    double_press_at(&mut rt, jo);
    press(&mut rt, "Enter");
    right_press_at(&mut rt, jo);
    assert_eq!(menu(&rt), ["Open beside", "Open", "Relate to", "Take off the map"]);
    choose(&mut rt, "Open beside");
    right_press_at(&mut rt, jo);
    choose(&mut rt, "Open");
    assert_eq!(left(&mut rt), ["jo Beside", "jo Beside", "jo Beside", "jo Here"]);
}

#[test]
fn cards_are_taken_off_the_map() {
    library();
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "card-mai");
    press(&mut rt, "Delete");
    assert_eq!(notes(&rt), json!(["jo", "han"]));
    assert!(words(&rt).contains("Taken off the map. The note itself stays."));
    // The keyboard is still with the map.
    press(&mut rt, "Mod+Z");
    assert_eq!(notes(&rt), json!(["mai", "jo", "han"]));
    press(&mut rt, "Mod+A");
    let mai = at(&rt, "card-mai");
    right_press_at(&mut rt, mai);
    choose(&mut rt, "Take 4 off the map");
    assert!(words(&rt).contains("3 notes were taken off the map. The notes themselves stay."));
    assert!(words(&rt).contains("This map is empty"));
}

/// Draws a line from the handle of a card to another place.
fn draw(rt: &mut Runtime<Window>, from: &str, to: (f32, f32)) {
    let [x, y, w, h] = element(rt, from).rect;
    pull(rt, (x + w, y + h / 2.0), to);
}

#[test]
fn a_relation_is_drawn_from_one_card_to_another() {
    let library = library();
    library.relation("han", "ferry", "waits for");
    let mut rt = show(&stored(), false);
    let jo = at(&rt, "card-jo");
    draw(&mut rt, "card-mai", jo);
    assert!(there(&rt, "reach") && element(&rt, "card-jo").fill == rt.state.theme.tint);
    rt.pointer_up(jo.0, jo.1);
    wait(&mut rt, 0.3);
    let said = words(&rt);
    assert!(
        said.contains("How is Mai Trần related to Jo?") && said.contains("No words") && said.contains("waits for"),
        "{said}"
    );
    write(&mut rt, "sister of");
    press(&mut rt, "Enter");
    wait(&mut rt, 0.5);
    assert_eq!(library.said(), ["han waits for ferry", "mai sister of jo"]);
    assert!(words(&rt).contains("sister of") && !there(&rt, "picker"));
    // It is selected, so it can be removed at once.
    press(&mut rt, "Delete");
    assert_eq!(library.said(), ["han waits for ferry"]);
    assert!(words(&rt).contains("The relation is gone from both notes."));
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 0.2);
    assert_eq!(library.said()[1], "mai sister of jo");
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 0.2);
    assert_eq!(library.said().len(), 1);
    press(&mut rt, "Mod+Y");
    press(&mut rt, "Mod+Y");
    wait(&mut rt, 0.2);
    assert_eq!(library.said().len(), 1);
    // Relations belong to the notes, so the map itself hasn't changed.
    assert_eq!(map(&rt).edits(), 0);
}

#[test]
fn a_line_to_nowhere_or_given_up_is_no_relation() {
    let library = library();
    let mut rt = show(&stored(), false);
    let (nowhere, jo) = (free(&rt), at(&rt, "card-jo"));
    draw(&mut rt, "card-mai", nowhere);
    assert!(there(&rt, "reach"));
    rt.pointer_up(nowhere.0, nowhere.1);
    settle(&mut rt);
    assert!(!there(&rt, "picker") && !there(&rt, "reach"));
    draw(&mut rt, "card-mai", jo);
    press(&mut rt, "Escape");
    rt.pointer_up(jo.0, jo.1);
    settle(&mut rt);
    assert!(!there(&rt, "picker"));
    draw(&mut rt, "card-mai", jo);
    rt.pointer_up(jo.0, jo.1);
    wait(&mut rt, 0.2);
    press(&mut rt, "Escape");
    wait(&mut rt, 0.2);
    assert!(!there(&rt, "picker") && library.said().is_empty());
    // A press on the handle alone selects the card.
    let [x, y, w, h] = element(&rt, "card-jo").rect;
    press_at(&mut rt, (x + w + 8.0, y + h / 2.0));
    assert_eq!(picked(&rt), ["card-jo"]);
}

#[test]
fn words_that_were_typed_count_when_somebody_goes_on_elsewhere() {
    let library = library();
    let mut rt = show(&stored(), false);
    let mai = at(&rt, "card-mai");
    right_press_at(&mut rt, mai);
    choose(&mut rt, "Relate to");
    let said = words(&rt);
    assert!(said.contains("Jo") && !said.contains("The ferry"), "only cards of the map: {said}");
    write(&mut rt, "hân");
    press(&mut rt, "Enter");
    wait(&mut rt, 0.3);
    assert!(words(&rt).contains("How is Mai Trần related to Hân?"));
    write(&mut rt, "misses");
    press_at(&mut rt, (980.0, 60.0));
    wait(&mut rt, 0.3);
    assert_eq!(library.said(), ["mai misses han"]);
    // Without any words nothing happens.
    right_press_at(&mut rt, mai);
    choose(&mut rt, "Relate to");
    press(&mut rt, "Enter");
    wait(&mut rt, 0.3);
    press_at(&mut rt, (980.0, 60.0));
    wait(&mut rt, 0.3);
    assert_eq!(library.said().len(), 1);
}

#[test]
fn a_relation_is_renamed_turned_around_and_removed() {
    let library = library();
    library.relation("mai", "jo", "teaches").relation("mai", "han", "");
    let mut rt = show(&stored(), false);
    let label = at(&rt, "relation-rel1");
    double_press_at(&mut rt, label);
    wait(&mut rt, 0.2);
    // What is there is marked, so the first letter replaces it.
    write(&mut rt, "taught");
    press(&mut rt, "Enter");
    wait(&mut rt, 0.3);
    assert_eq!(library.said()[0], "mai taught jo");
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 0.3);
    assert_eq!(library.said()[0], "mai teaches jo");

    let label = at(&rt, "relation-rel1");
    right_press_at(&mut rt, label);
    assert_eq!(menu(&rt), ["Change the words", "Turn around", "Remove the relation"]);
    choose(&mut rt, "Turn around");
    assert_eq!(library.said(), ["mai  han", "jo teaches mai"]);
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 0.3);
    assert_eq!(library.said(), ["mai  han", "mai teaches jo"]);

    // One without words is hit on its line.
    let (mai, han) = (at(&rt, "card-mai"), at(&rt, "card-han"));
    let line = ((mai.0 + han.0) / 2.0 + 6.0, mai.1 + (han.1 - mai.1) * 0.35);
    right_press_at(&mut rt, line);
    choose(&mut rt, "Remove the relation");
    assert_eq!(library.said(), ["mai teaches jo"]);
}

#[test]
fn undo_follows_a_relation_whose_id_changed_on_the_way() {
    let library = library();
    library.relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), false);
    let step = |rt: &mut Runtime<Window>, keys: &str| {
        press(rt, keys);
        wait(rt, 0.3);
    };
    press_on(&mut rt, "relation-rel1");
    step(&mut rt, "Enter");
    write(&mut rt, "twin of");
    step(&mut rt, "Enter");
    step(&mut rt, "Delete");
    assert!(library.said().is_empty());
    for (keys, wanted) in [("Mod+Z", "mai twin of jo"), ("Mod+Z", "mai sister of jo"), ("Mod+Y", "mai twin of jo")] {
        step(&mut rt, keys);
        assert_eq!(library.said(), [wanted]);
    }
    step(&mut rt, "Mod+Y");
    assert!(library.said().is_empty());
}

#[test]
fn a_step_that_fails_is_told_and_forgotten() {
    let library = library();
    library.relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "relation-rel1");
    library.breaks("relation.remove", true);
    press(&mut rt, "Delete");
    assert!(words(&rt).contains("The disk is full.") && library.said().len() == 1);
    library.breaks("relation.remove", false);
    press(&mut rt, "Delete");
    wait(&mut rt, 0.2);
    library.breaks("relation.add", true);
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 0.2);
    assert!(library.said().is_empty() && element(&rt, "map-undo").disabled && element(&rt, "map-redo").disabled);
}

#[test]
fn a_line_lights_up_under_the_pointer() {
    library().relation("mai", "han", "");
    let mut rt = show(&stored(), false);
    let (mai, han) = (at(&rt, "card-mai"), at(&rt, "card-han"));
    let before = map(&rt).pointer.over.clone();
    rt.pointer_move(mai.0 + 5.0, mai.1 + (han.1 - mai.1) * 0.35);
    settle(&mut rt);
    let over = map(&rt).pointer.over.clone();
    rt.pointer_move(mai.0 + 60.0, mai.1 + (han.1 - mai.1) * 0.35);
    settle(&mut rt);
    let after = map(&rt).pointer.over.clone();
    assert_eq!((before, over.as_deref(), after), (None, Some("rel1"), None));
}

#[test]
fn a_text_is_written_on_the_ground() {
    library();
    let mut rt = show(&stored(), false);
    let ground = free(&rt);
    double_press_at(&mut rt, ground);
    assert_eq!(focused(&rt).as_deref(), Some("map-text-1"));
    write(&mut rt, "The island");
    press(&mut rt, "Shift+Enter");
    write(&mut rt, "at night");
    assert_eq!(texts(&rt), ["Harbour", "The island\nat night"], "it is stored while it is written");
    press(&mut rt, "Enter");
    settle(&mut rt);
    // The keyboard goes on with the text.
    let key = focused(&rt).unwrap();
    assert!(key.starts_with("text-") && picked(&rt) == [key.clone()]);
    press(&mut rt, "ArrowDown");
    press(&mut rt, "F2");
    write(&mut rt, "!");
    press(&mut rt, "Escape");
    assert_eq!(texts(&rt)[1], "The island\nat night");
    assert_eq!(focused(&rt), Some(key.clone()));
    press(&mut rt, "Mod+Y");
    assert_eq!(texts(&rt)[1], "The island\nat night!");
    let place = at(&rt, &key);
    double_press_at(&mut rt, place);
    press(&mut rt, "Mod+A");
    press(&mut rt, "Backspace");
    press(&mut rt, "Enter");
    assert_eq!(texts(&rt), ["Harbour"], "without words it is gone");
    assert_eq!(focused(&rt).as_deref(), Some("map-board-1"));
}

#[test]
fn the_button_and_the_menu_add_a_text_and_going_elsewhere_keeps_it() {
    library();
    let mut rt = show(&stored(), false);
    click(&mut rt, "map-text");
    write(&mut rt, "One");
    press_on(&mut rt, "card-mai");
    assert_eq!((texts(&rt), picked(&rt)), (vec!["Harbour".into(), "One".into()], vec!["card-mai".into()]));
    right_press_at(&mut rt, (60.0, 60.0));
    choose(&mut rt, "Add a text here");
    press(&mut rt, "Enter");
    assert_eq!(texts(&rt).len(), 2, "one without words was never there");
    let harbour = at(&rt, "text-t");
    right_press_at(&mut rt, harbour);
    assert_eq!(menu(&rt), ["Edit", "Remove"]);
    choose(&mut rt, "Edit");
    write(&mut rt, "s");
    press(&mut rt, "Enter");
    right_press_at(&mut rt, harbour);
    choose(&mut rt, "Remove");
    assert_eq!(texts(&rt), ["One"]);
    press(&mut rt, "Mod+Z");
    assert_eq!(texts(&rt), ["Harbours", "One"]);
}

#[test]
fn tidying_puts_related_cards_next_to_each_other() {
    library().relation("mai", "han", "sister of");
    let crowded = json!({ "places": [{ "note": "mai", "x": 0, "y": 0 }, { "note": "jo", "x": 20, "y": 10 },
        { "note": "han", "x": 1500, "y": 900 }], "texts": [] });
    let mut rt = show(&crowded, false);
    click(&mut rt, "map-tidy");
    wait(&mut rt, 0.5);
    let (mai, jo, han) = (element(&rt, "card-mai").rect, element(&rt, "card-jo").rect, element(&rt, "card-han").rect);
    let apart = |a: [f32; 4], b: [f32; 4]| (a[0] - b[0]).hypot(a[1] - b[1]);
    assert!(apart(mai, han) < 600.0);
    assert!((mai[0] - jo[0]).abs() > mai[2] || (mai[1] - jo[1]).abs() > mai[3]);
    // All of it is in view.
    assert!([mai, jo, han].iter().all(|one| one[0] > 0.0 && one[1] > 20.0 && one[0] + one[2] < 1000.0));
    press(&mut rt, "Tab");
    press(&mut rt, "Mod+Z");
    assert_eq!(place(&rt, "han"), (1500, 900));
}

#[test]
fn a_map_that_can_not_be_edited_can_be_looked_at() {
    let library = library();
    library.relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), true);
    let mai = at(&rt, "card-mai");
    drag(&mut rt, mai, (mai.0 + 100.0, mai.1 + 50.0));
    press_on(&mut rt, "card-mai");
    for key in ["ArrowRight", "Delete", "F2", "Mod+Z"] {
        press(&mut rt, key);
    }
    let ground = free(&rt);
    double_press_at(&mut rt, ground);
    wait(&mut rt, 1.0);
    let (label, text) = (at(&rt, "relation-rel1"), at(&rt, "text-t"));
    double_press_at(&mut rt, label);
    assert!(!there(&rt, "picker") && focused(&rt).as_deref() != Some("map-text-1"));
    assert_eq!((map(&rt).read(), map(&rt).edits()), (stored(), 0));
    right_press_at(&mut rt, mai);
    assert_eq!(menu(&rt), ["Open beside", "Open"]);
    choose(&mut rt, "Open");
    assert_eq!(left(&mut rt), ["mai Here"]);
    for place in [label, text] {
        right_press_at(&mut rt, place);
        assert!(menu(&rt).is_empty());
    }
    right_press_at(&mut rt, ground);
    assert_eq!(menu(&rt), ["Show everything"]);
    assert!(!there(&rt, "map-text") && there(&rt, "zoom-all"));
}

#[test]
fn a_deleted_note_leaves_its_card() {
    let library = library();
    library.relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), false);
    library.delete("jo");
    let changes = Changes { notes: vec!["jo".into()], ..Changes::default() };
    let own = id(&rt);
    changed(own, &mut rt.state, &changes);
    wait(&mut rt, 0.3);
    assert!(words(&rt).contains("Deleted note") && !there(&rt, "relation-rel1"));
    let jo = at(&rt, "card-jo");
    double_press_at(&mut rt, jo);
    assert!(left(&mut rt).is_empty());
    right_press_at(&mut rt, jo);
    choose(&mut rt, "Take off the map");
    assert_eq!(notes(&rt), json!(["mai", "han"]));
}

#[test]
fn a_card_shows_the_cover_of_its_note() {
    let library = library();
    library.note("lan", "Lan", json!({ "cover": "face", "color": "sage" })).note(
        "minh",
        "Minh",
        json!({ "cover": "lost" }),
    );
    library.picture("face", png::png(60, 90, |x, _| [x as u8, 90, 90]));
    let content = json!({ "places": [{ "note": "lan", "x": 0, "y": 0 }, { "note": "minh", "x": 300, "y": 0 }] });
    let mut rt = show(&content, false);
    let heights = ["card-lan", "card-minh"].map(|key| element(&rt, key).rect[3]);
    assert_eq!(heights, [141.0, 141.0], "there is room for it, also when it doesn't come");
    // It is decoded beside the window.
    let start = std::time::Instant::now();
    let size = |rt: &Runtime<Window>| pictures::picture(&rt.state, "face", 160).and_then(|image| image.size());
    while size(&rt).is_none() && start.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        rt.frame(0.01);
    }
    assert_eq!(size(&rt), Some([60, 90]));
}

#[test]
fn the_handle_of_a_card_shows_with_the_pointer() {
    library();
    let mut rt = show(&stored(), false);
    let shown = |rt: &Runtime<Window>| {
        let handles = rt.elements().into_iter().filter(|e| e.label.as_deref() == Some("Relate it to another card"));
        handles.filter(|e| e.opacity > 0.9).count()
    };
    assert_eq!(shown(&rt), 0);
    let (x, y) = at(&rt, "card-jo");
    rt.pointer_move(x, y);
    wait(&mut rt, 0.5);
    assert_eq!(shown(&rt), 1);
}

#[test]
fn changes_from_another_device_come_in() {
    library();
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "card-mai");
    press(&mut rt, "ArrowRight");
    let view = at(&rt, "surface");
    let mut other = stored();
    other["places"][0]["x"] = json!(-80);
    other["places"].as_array_mut().unwrap().push(json!({ "note": "ferry", "x": 300, "y": 300 }));
    let own = id(&rt);
    rt.state.get_mut(own).unwrap().replace(&other);
    wait(&mut rt, 0.5);
    assert_eq!((place(&rt, "mai"), picked(&rt)), ((-80, 0), vec!["card-mai".into()]));
    assert!(there(&rt, "card-ferry") && words(&rt).contains("The ferry"));
    assert_eq!(at(&rt, "surface"), view, "what was in view stays in view");
    press(&mut rt, "Mod+Z");
    assert_eq!(place(&rt, "mai"), (-80, 0), "undo doesn't take back what another device did");
}

#[test]
fn every_change_counts_as_an_edit_and_nothing_else_does() {
    library();
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "card-mai");
    press(&mut rt, "Mod+=");
    press(&mut rt, "Mod+A");
    assert_eq!(map(&rt).edits(), 0);
    press(&mut rt, "ArrowUp");
    press(&mut rt, "Mod+Z");
    assert_eq!(map(&rt).edits(), 2);
    click(&mut rt, "map-text");
    write(&mut rt, "ab");
    press(&mut rt, "Enter");
    assert_eq!(map(&rt).edits(), 5);
}

#[test]
fn the_view_moves_zooms_and_goes_along_with_what_is_dragged() {
    library();
    let mut rt = show(&stored(), false);
    let mai = at(&rt, "card-mai");
    zoom_wheel(&mut rt, mai, 1.0);
    let now = at(&rt, "card-mai");
    assert!(close(now.0, mai.0) && close(now.1, mai.1) && words(&rt).contains("126%"));
    press(&mut rt, "Tab");
    press(&mut rt, "Mod+0");
    wait(&mut rt, 0.5);
    wheel(&mut rt, mai, 0.0, -60.0);
    assert!(close(at(&rt, "card-mai").1, mai.1 - 60.0), "{:?} {mai:?}", at(&rt, "card-mai"));
    let (from, jo) = (at(&rt, "card-mai"), at(&rt, "card-jo"));
    pull(&mut rt, from, (995.0, 400.0));
    wait(&mut rt, 0.5);
    assert!(at(&rt, "card-jo").0 < jo.0 - 50.0);
    assert!(close(at(&rt, "card-mai").0, 995.0), "it stays under the pointer");
    rt.pointer_up(995.0, 400.0);
    settle(&mut rt);
    right_press_at(&mut rt, (300.0, 60.0));
    choose(&mut rt, "Show everything");
    let [x, _, w, _] = element(&rt, "card-mai").rect;
    assert!(x > 0.0 && x + w < 1000.0);
}

#[test]
fn a_finger_drags_cards_and_moves_the_view() {
    library();
    let mut rt = show(&stored(), false);
    let stroke = |rt: &mut Runtime<Window>, from: (f32, f32), by: (f32, f32), time: f64| {
        rt.touch(1, TouchPhase::Started, from.0, from.1, time);
        for step in 1..=10 {
            let part = step as f32 / 10.0;
            rt.touch(1, TouchPhase::Moved, from.0 + by.0 * part, from.1 + by.1 * part, time + 0.02 * f64::from(step));
            rt.frame(0.02);
        }
        rt.touch(1, TouchPhase::Ended, from.0 + by.0, from.1 + by.1, time + 0.3);
        wait(rt, 0.5);
    };
    let mai = at(&rt, "card-mai");
    stroke(&mut rt, mai, (0.0, 100.0), 1.0);
    let (_, y) = place(&rt, "mai");
    assert!((85..=105).contains(&y), "{y}");
    let (ground, before) = (free(&rt), at(&rt, "card-jo"));
    stroke(&mut rt, ground, (-60.0, 0.0), 3.0);
    let moved = before.0 - at(&rt, "card-jo").0;
    assert!((45.0..=62.0).contains(&moved), "{moved}");
    assert_eq!(notes(&rt), json!(["mai", "jo", "han"]));
}

#[test]
fn the_menu_opens_from_the_keyboard() {
    library().relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), false);
    press(&mut rt, "Tab");
    press(&mut rt, "Shift+F10");
    assert_eq!(menu(&rt), ["Open beside", "Open", "Relate to", "Take off the map"]);
    press(&mut rt, "Escape");
    assert_eq!(focused(&rt).as_deref(), Some("card-mai"));
    (0..4).for_each(|_| press(&mut rt, "Tab"));
    press(&mut rt, "Shift+F10");
    assert_eq!(menu(&rt), ["Change the words", "Turn around", "Remove the relation"]);
}

#[test]
fn the_title_hands_the_keyboard_to_the_map() {
    library();
    let mut rt = show(&stored(), false);
    let own = id(&rt);
    rt.update(|_, tx| focus(own, tx));
    settle(&mut rt);
    assert_eq!(focused(&rt).as_deref(), Some("map-board-1"));
    press(&mut rt, "Mod+A");
    assert_eq!(picked(&rt).len(), 4);
}

#[test]
fn escape_reaches_the_window_when_there_is_nothing_to_give_up() {
    library();
    let mut rt = show(&stored(), false);
    press_on(&mut rt, "card-mai");
    press(&mut rt, "Escape");
    assert!(left(&mut rt).is_empty() && picked(&rt).is_empty());
    press(&mut rt, "Escape");
    assert_eq!((left(&mut rt), focused(&rt).as_deref()), (vec!["Escape".into()], Some("card-mai")));
}

#[test]
fn a_double_tap_works_like_a_double_press() {
    library().relation("mai", "jo", "sister of");
    let mut rt = show(&stored(), false);
    let (x, y) = at(&rt, "relation-rel1");
    for time in [1.0, 1.15] {
        rt.touch(1, TouchPhase::Started, x, y, time);
        rt.frame(0.03);
        rt.touch(1, TouchPhase::Ended, x, y, time + 0.03);
        rt.frame(0.03);
    }
    wait(&mut rt, 0.3);
    assert!(words(&rt).contains("How is Mai Trần related to Jo?"));
}

#[test]
fn a_map_can_be_closed_for_editing_and_opened_again() {
    library();
    let mut rt = show(&stored(), false);
    click(&mut rt, "map-text");
    write(&mut rt, "One");
    let own = id(&rt);
    for (readonly, wanted) in [(true, 0), (false, 8)] {
        rt.update(|w, _| w.get_mut(own).unwrap().set_readonly(readonly));
        settle(&mut rt);
        assert_eq!(texts(&rt), ["Harbour", "One"]);
        press_on(&mut rt, "card-mai");
        press(&mut rt, "ArrowRight");
        assert_eq!((place(&rt, "mai").0, there(&rt, "map-text")), (wanted, !readonly));
    }
}
