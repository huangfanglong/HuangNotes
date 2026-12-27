//! The connections of a note, used as somebody at the keyboard or with a mouse would.

use huangnotes_base::testing::{click, press, settle, wait, words};
use huangnotes_base::types::Changes;
use huangnotes_base::ui::overlays;
use huangnotes_base::{Id, Window};
use rune::{Cx, El, Runtime, Tx, col};
use serde_json::json;

use super::{Choice, Connections, centre, changed, focus, view};
use crate::host::{Host, Where};
use crate::testing::library::Library;
use crate::testing::*;

struct Shown(Vec<Id<Connections>>);

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    let shown = w.the::<Shown>().0.clone();
    let graphs = shown.into_iter().map(|id| view(id, w, cx));
    col().w_full().h_full().children(graphs).children(overlays(w))
}

/// Mai knows Jo and Hoa, Jo knows the captain, and so on.
fn library() -> Library {
    let library = Library::open();
    library
        .note("mai", "Mai", json!({ "words": 1200 }))
        .note("jo", "Jo", json!({ "words": 1 }))
        .note("hoa", "Hoa", json!({}))
        .note("captain", "The captain", json!({ "icon": "user" }))
        .note("island", "The island", json!({}))
        .note("ferry", "The ferry", json!({ "kind": "book", "words": 90000 }))
        .note("alone", "Alone", json!({}));
    library.relation("mai", "jo", "sister of").link("hoa", "mai").relation("jo", "captain", "works for");
    library.link("captain", "island").inside("ferry", "mai");
    library
}

fn show(note: &str) -> Runtime<Window> {
    open(page, |w| {
        let graph = w.add(Connections::new(note));
        w.set(Shown(vec![graph]));
    })
}

fn id(rt: &Runtime<Window>) -> Id<Connections> {
    rt.state.the::<Shown>().0[0]
}

fn graph(rt: &Runtime<Window>) -> &Connections {
    rt.state.get(id(rt)).unwrap()
}

/// The notes that are shown, in the order they were found.
fn notes(rt: &Runtime<Window>) -> Vec<String> {
    let field = graph(rt).field.as_ref();
    field.map(|field| field.notes.iter().map(|note| note.id.clone()).collect()).unwrap_or_default()
}

/// Where a dot is in the window.
fn dot(rt: &Runtime<Window>, note: &str) -> (f32, f32) {
    let field = graph(rt).field.as_ref().unwrap();
    let number = field.notes.iter().position(|one| one.id == note).unwrap();
    let at = graph(rt).base.port.outside(field.at(number));
    (at.x as f32, at.y as f32)
}

fn selected(rt: &Runtime<Window>) -> Option<&str> {
    graph(rt).selected.as_deref()
}

/// Presses a dot, long after the last press.
fn press_dot(rt: &mut Runtime<Window>, note: &str) {
    let at = dot(rt, note);
    press_at(rt, at);
    wait(rt, 1.0);
}

#[test]
fn the_notes_around_one_are_shown_with_what_connects_them() {
    library();
    let rt = show("mai");
    assert_eq!(notes(&rt), ["mai", "jo", "hoa", "captain"]);
    let said = words(&rt);
    let wanted = ["Mai", "Jo", "Hoa", "The captain", "sister of", "works for", "Relation", "Link in a text", "100%"];
    assert!(wanted.iter().all(|one| said.contains(one)), "{said}");
    assert!(!said.contains("Place in the tree") && !said.contains("The island"));
    // The note itself is in the middle.
    let middle = dot(&rt, "mai");
    let near = |a: f32, b: f32| (a - b).abs() < 200.0;
    assert!(near(middle.0, 500.0) && near(middle.1, 350.0));
}

#[test]
fn steps_and_the_tree_decide_what_is_shown_and_stay_for_the_next_note() {
    library();
    let mut rt = show("mai");
    click(&mut rt, "steps-3");
    wait(&mut rt, 0.5);
    assert!(notes(&rt).contains(&"island".into()));
    click(&mut rt, "steps-1");
    wait(&mut rt, 0.5);
    assert_eq!(notes(&rt), ["mai", "jo", "hoa"]);
    click(&mut rt, "tree");
    wait(&mut rt, 0.5);
    assert!(notes(&rt).contains(&"ferry".into()) && words(&rt).contains("Place in the tree"));
    // The next one that opens is shown the same way.
    rt.update(|w, _| {
        let next = w.add(Connections::new("jo"));
        w.set(Shown(vec![next]));
    });
    wait(&mut rt, 0.5);
    assert_eq!(notes(&rt), ["jo", "mai", "captain"]);
    assert_eq!((rt.state.the::<Choice>().steps, rt.state.the::<Choice>().tree), (1, true));
}

#[test]
fn a_change_of_what_is_shown_goes_for_all_that_are_open() {
    library();
    let mut rt = open(page, |w| {
        let (one, other) = (w.add(Connections::new("mai")), w.add(Connections::new("jo")));
        w.set(Shown(vec![one, other]));
    });
    let counts = |rt: &Runtime<Window>| {
        let count = |id: &Id<Connections>| rt.state.get(*id).unwrap().field.as_ref().unwrap().notes.len();
        rt.state.the::<Shown>().0.iter().map(count).collect::<Vec<_>>()
    };
    assert_eq!(counts(&rt), [4, 5]);
    click(&mut rt, "steps-1");
    wait(&mut rt, 0.5);
    assert_eq!(counts(&rt), [3, 3]);
}

#[test]
fn the_keyboard_reaches_the_choices() {
    library();
    let mut rt = show("mai");
    let mut reached = Vec::new();
    for _ in 0..3 {
        press(&mut rt, "Tab");
        reached.extend(focused(&rt));
    }
    assert_eq!(reached, ["graph-board-1", "steps-2", "tree"]);
    press(&mut rt, "Space");
    wait(&mut rt, 0.5);
    assert!(notes(&rt).contains(&"ferry".into()));
    press(&mut rt, "Shift+Tab");
    press(&mut rt, "ArrowRight");
    wait(&mut rt, 0.5);
    assert_eq!(focused(&rt).as_deref(), Some("steps-3"));
    assert!(notes(&rt).contains(&"island".into()));
}

#[test]
fn a_press_selects_a_note_and_tells_about_it() {
    library();
    let mut rt = show("mai");
    press_dot(&mut rt, "jo");
    assert_eq!(selected(&rt), Some("jo"));
    let said = words(&rt);
    assert!(["Note, 1 word", "sister of", "works for"].iter().all(|one| said.contains(one)), "{said}");
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.label.filter(|_| e.role == "button")).collect();
    assert!(keys.contains(&"Mai sister of".into()) && keys.contains(&"works for The captain".into()), "{keys:?}");
    // From there it goes on to the next.
    let key = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("works for The captain")).unwrap().key;
    click(&mut rt, &key.unwrap());
    assert_eq!(selected(&rt), Some("captain"));
    assert!(words(&rt).contains("Centre here to see what else it is connected to."));
    click(&mut rt, "panel-open");
    click(&mut rt, "panel-beside");
    click(&mut rt, "panel-centre");
    assert_eq!(left(&mut rt), ["captain Here", "captain Beside", "captain in the middle"]);
    click(&mut rt, "panel-close");
    assert!(selected(&rt).is_none() && !there(&rt, "panel"));
    // The note in the middle can be selected too, but it is in the middle already.
    press_dot(&mut rt, "mai");
    assert!(there(&rt, "panel") && !there(&rt, "panel-centre"));
    press_at(&mut rt, (60.0, 600.0));
    assert_eq!(selected(&rt), None);
}

#[test]
fn notes_open_with_a_double_press_and_from_the_menu() {
    library();
    let mut rt = show("mai");
    let jo = dot(&rt, "jo");
    double_press_at(&mut rt, jo);
    right_press_at(&mut rt, jo);
    assert_eq!(menu(&rt), ["Open", "Open beside", "Centre here"]);
    for label in ["Open beside", "Centre here", "Open"] {
        right_press_at(&mut rt, jo);
        choose(&mut rt, label);
    }
    assert_eq!(left(&mut rt), ["jo Here", "jo Beside", "jo in the middle", "jo Here"]);
    right_press_at(&mut rt, (60.0, 600.0));
    assert!(menu(&rt).is_empty(), "nothing is there");
}

#[test]
fn arrow_keys_go_from_note_to_note() {
    library();
    let mut rt = show("mai");
    let own = id(&rt);
    rt.update(|_, tx| focus(own, tx));
    settle(&mut rt);
    press(&mut rt, "ArrowRight");
    assert_eq!(selected(&rt), Some("mai"), "the first is the one in the middle");
    let (mai, jo) = (dot(&rt, "mai"), dot(&rt, "jo"));
    let across = (jo.0 - mai.0).abs() > (jo.1 - mai.1).abs();
    let key = match (across, jo.0 > mai.0, jo.1 > mai.1) {
        (true, true, _) => "ArrowRight",
        (true, false, _) => "ArrowLeft",
        (_, _, true) => "ArrowDown",
        _ => "ArrowUp",
    };
    press(&mut rt, key);
    assert_eq!(selected(&rt), Some("jo"));
    press(&mut rt, "Enter");
    press(&mut rt, "Mod+Enter");
    assert_eq!(left(&mut rt), ["jo Here", "jo Beside"]);
    press(&mut rt, "Shift+F10");
    assert_eq!(menu(&rt), ["Open", "Open beside", "Centre here"]);
    press(&mut rt, "Escape");
    press(&mut rt, "Escape");
    assert_eq!(selected(&rt), None);
}

#[test]
fn a_note_is_dragged_and_the_others_make_room() {
    library();
    let mut rt = show("mai");
    let (jo, hoa) = (dot(&rt, "jo"), dot(&rt, "hoa"));
    pull(&mut rt, jo, hoa);
    wait(&mut rt, 0.5);
    let now = dot(&rt, "jo");
    assert!(close(now.0, hoa.0) && close(now.1, hoa.1), "it is under the pointer");
    let away = |rt: &Runtime<Window>| (dot(rt, "hoa").0 - hoa.0).hypot(dot(rt, "hoa").1 - hoa.1);
    assert!(away(&rt) > 10.0);
    rt.pointer_up(hoa.0, hoa.1);
    wait(&mut rt, 3.0);
    let (rest, jo_now) = (away(&rt), dot(&rt, "jo"));
    assert!(close(jo_now.0, hoa.0) && close(jo_now.1, hoa.1), "it stays where it was put");
    wait(&mut rt, 1.0);
    assert_eq!(away(&rt), rest, "then everything is at rest");
    assert_eq!(selected(&rt), None);
}

#[test]
fn the_ground_and_the_note_in_the_middle_move_the_view() {
    library();
    let mut rt = show("mai");
    let (mai, jo) = (dot(&rt, "mai"), dot(&rt, "jo"));
    drag(&mut rt, mai, (mai.0 + 50.0, mai.1 + 20.0));
    drag(&mut rt, (60.0, 600.0), (90.0, 580.0));
    let now = dot(&rt, "jo");
    assert!(close(now.0, jo.0 + 80.0) && close(now.1, jo.1));
    zoom_wheel(&mut rt, now, 1.0);
    let zoomed = dot(&rt, "jo");
    assert!(close(zoomed.0, now.0) && close(zoomed.1, now.1) && words(&rt).contains("126%"));
    click(&mut rt, "zoom-actual");
    wait(&mut rt, 0.5);
    assert!(words(&rt).contains("100%"));
}

#[test]
fn others_step_back_from_the_note_under_the_pointer() {
    library();
    let mut rt = show("mai");
    let (hoa, captain) = (dot(&rt, "hoa"), dot(&rt, "captain"));
    let shown = |rt: &Runtime<Window>, name: &str| {
        let found = rt.elements().into_iter().filter(|e| e.text.as_deref() == Some(name));
        found.map(|e| e.opacity).fold(0.0, f32::max)
    };
    rt.pointer_move(hoa.0, hoa.1);
    wait(&mut rt, 0.5);
    assert!(shown(&rt, "Hoa") > 0.9 && shown(&rt, "Mai") > 0.9);
    assert!((shown(&rt, "The captain") - 0.22).abs() < 0.02, "{}", shown(&rt, "The captain"));
    rt.pointer_move(captain.0, captain.1);
    wait(&mut rt, 0.5);
    assert!(shown(&rt, "The captain") > 0.9 && shown(&rt, "Hoa") < 0.3);
    rt.pointer_move(60.0, 600.0);
    wait(&mut rt, 0.5);
    assert!(shown(&rt, "Hoa") > 0.9 && graph(&rt).lit.is_none());
}

#[test]
fn another_note_goes_to_the_middle_and_the_rest_moves_along() {
    library();
    let mut rt = show("mai");
    press_dot(&mut rt, "jo");
    let before = dot(&rt, "jo");
    let own = id(&rt);
    centre(own, &mut rt.state, "jo");
    settle(&mut rt);
    let on_the_way = dot(&rt, "jo");
    wait(&mut rt, 0.5);
    let after = dot(&rt, "jo");
    assert_eq!(notes(&rt)[0], "jo");
    assert!(close(after.0, 500.0) && close(after.1, 350.0), "{after:?}");
    let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    assert!(far(before, on_the_way) < far(before, after), "it glides there");
    assert_eq!(selected(&rt), Some("jo"));
}

#[test]
fn changes_in_the_library_come_in_and_notes_stay_where_they_are() {
    let library = library();
    let mut rt = show("mai");
    let (mai, jo) = (dot(&rt, "mai"), dot(&rt, "jo"));
    library.note("lan", "Lan", json!({})).link("lan", "mai");
    let (own, changes) = (id(&rt), Changes { notes: vec!["lan".into()], ..Changes::default() });
    changed(own, &mut rt.state, &changes);
    settle(&mut rt);
    assert_eq!(notes(&rt).len(), 4, "not at once, because more may follow");
    wait(&mut rt, 1.0);
    assert!(notes(&rt).contains(&"lan".into()) && words(&rt).contains("Lan"));
    assert_eq!((dot(&rt, "mai"), dot(&rt, "jo")), (mai, jo));
    // Only the settings changed, so there is nothing to ask for.
    library.breaks("graph.around", true);
    changed(own, &mut rt.state, &Changes { settings: vec!["theme".into()], ..Changes::default() });
    wait(&mut rt, 1.0);
    assert!(!there(&rt, "again"));
}

#[test]
fn a_note_without_connections_says_how_to_make_some() {
    let library = library();
    library.note("shelf", "Shelf", json!({ "kind": "book" })).inside("shelf", "alone");
    let mut rt = show("alone");
    assert!(words(&rt).contains("Nothing is connected to this note yet"));
    click(&mut rt, "show-tree");
    wait(&mut rt, 0.5);
    assert_eq!(notes(&rt), ["alone", "shelf"]);
    assert!(!words(&rt).contains("Nothing is connected"));
}

#[test]
fn a_question_that_fails_can_be_asked_again() {
    let library = library();
    library.breaks("graph.around", true);
    let mut rt = show("mai");
    assert!(words(&rt).contains("The disk is full."));
    library.breaks("graph.around", false);
    click(&mut rt, "again");
    wait(&mut rt, 0.5);
    assert!(!words(&rt).contains("The disk is full.") && notes(&rt).len() == 4);
}

#[test]
fn it_tells_when_there_are_more_notes_than_it_shows() {
    let library = library();
    for i in 0..450 {
        library.note(&format!("n{i}"), &format!("Note {i}"), json!({})).link("mai", &format!("n{i}"));
    }
    let mut rt = show("mai");
    assert_eq!(notes(&rt).len(), 400);
    assert!(words(&rt).contains("Not all notes are shown, only the nearest 400."));
    // However many there are, the buttons below them can be reached.
    press_dot(&mut rt, "mai");
    let (panel, open) = (element(&rt, "panel").rect, element(&rt, "panel-open").rect);
    assert!(panel[1] + panel[3] <= 700.0 - 60.0 && open[1] + open[3] < panel[1] + panel[3], "{panel:?} {open:?}");
}

#[test]
fn a_screen_reader_finds_the_notes_in_words() {
    library();
    let mut rt = show("mai");
    let tree = rt.accessibility_json().to_string();
    for wanted in [
        "Connections of Mai. Arrow keys go from note to note, Enter opens one.",
        "Notes and their connections",
        "Mai: sister of Jo, linked from Hoa",
        "Steps away from the note",
    ] {
        assert!(tree.contains(wanted), "{wanted}");
    }
    press(&mut rt, "Tab");
    press(&mut rt, "ArrowRight");
    assert_eq!(graph(&rt).said, "Mai, Note, 1,200 words, 2 connections");
}

#[test]
fn escape_reaches_the_window_when_there_is_nothing_to_give_up() {
    library();
    let mut rt = show("mai");
    press_dot(&mut rt, "jo");
    press(&mut rt, "Escape");
    assert!(left(&mut rt).is_empty() && selected(&rt).is_none());
    press(&mut rt, "Escape");
    assert_eq!((left(&mut rt), focused(&rt).as_deref()), (vec!["Escape".into()], Some("graph-board-1")));
}

#[test]
fn the_window_gets_the_graph_back_before_another_note_opens() {
    library();
    let mut rt = show("mai");
    rt.update(|w, _| {
        let own = w.the::<Shown>().0[0];
        let open = move |w: &mut Window, _: &str, _: Where, _: &mut Tx| drop(w.remove(own));
        w.set(Host::new(open, move |w, note, _| centre(own, w, note)));
    });
    let jo = dot(&rt, "jo");
    right_press_at(&mut rt, jo);
    choose(&mut rt, "Centre here");
    assert_eq!(notes(&rt)[0], "jo");
    let captain = dot(&rt, "captain");
    double_press_at(&mut rt, captain);
    assert!(rt.state.get(id(&rt)).is_none(), "the page took it out, and out it stays");
}
