//! Menus, questions and messages, used as somebody at the keyboard or with a mouse would.

use huangnotes_base::testing::{click, keys, open, press, settle, wait, words, write};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::ui::{self, Plain};
use huangnotes_base::{CallError, Window, attempt, tasks};
use rune::{Cx, El, GrowthSpec, Runtime, TextEdit, Tx, col, el, text};

#[derive(Default)]
struct Log(Vec<String>, TextEdit);

fn note(w: &mut Window, text: &str) {
    w.the_mut::<Log>().0.push(text.into());
}

fn page(w: &Window, _: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let field = ui::field(t, &w.the::<Log>().1, "")
        .key("field")
        .label("Field")
        .on_edit(|w: &mut Window| &mut w.the_mut::<Log>().1);
    let button = ui::button(t, Plain, "Menu").key("button").on_press(|w: &mut Window, tx: &mut Tx| {
        let more = vec![
            Item::new("Sheet").run(|w, _| note(w, "sheet")).into(),
            Item::new("Sketch").run(|w, _| note(w, "sketch")).into(),
        ];
        w.open_menu(
            At::Below("button".into()),
            vec![
                Entry::Heading("New".into()),
                Item::new("Note").run(|w, _| note(w, "note")).into(),
                Item::new("Other").items(more).into(),
                Entry::Line,
                Item::new("Not now").off(true).run(|w, _| note(w, "never")).into(),
                Item::new("Trash").danger().run(|w, _| note(w, "trash")).into(),
            ],
            tx,
        );
    });
    col().w_full().h_full().child(field).child(button).children(ui::overlays(w))
}

fn window() -> Runtime<Window> {
    open(page, (800.0, 600.0), |w| w.set(Log::default()))
}

fn log(rt: &Runtime<Window>) -> Vec<&str> {
    rt.state.the::<Log>().0.iter().map(String::as_str).collect()
}

fn labels(rt: &Runtime<Window>) -> Vec<&str> {
    rt.state.menu.as_ref().map(|menu| menu.labels()).unwrap_or_default()
}

#[test]
fn a_menu_is_used_with_the_keys() {
    let mut rt = window();
    click(&mut rt, "button");
    assert_eq!(labels(&rt), ["Note", "Other", "Not now", "Trash"]);
    press(&mut rt, "ArrowDown");
    press(&mut rt, "ArrowDown");
    press(&mut rt, "ArrowRight");
    assert_eq!(labels(&rt), ["Sheet", "Sketch"]);
    press(&mut rt, "ArrowLeft");
    assert_eq!(labels(&rt), ["Note", "Other", "Not now", "Trash"]);
    press(&mut rt, "Enter");
    press(&mut rt, "ArrowDown");
    press(&mut rt, "Enter");
    assert_eq!((log(&rt), labels(&rt).len()), (vec!["sketch"], 0));
    // What can't be chosen is passed over, and letters find their entry.
    click(&mut rt, "button");
    press(&mut rt, "ArrowUp");
    press(&mut rt, "ArrowUp");
    press(&mut rt, "t");
    press(&mut rt, "Enter");
    assert_eq!(log(&rt), ["sketch", "trash"]);
}

#[test]
fn a_menu_goes_away_without_doing_anything() {
    let mut rt = window();
    click(&mut rt, "button");
    press(&mut rt, "Escape");
    assert!(rt.state.menu.is_none());
    click(&mut rt, "button");
    rt.pointer_down(700.0, 500.0);
    rt.pointer_up(700.0, 500.0);
    settle(&mut rt);
    assert!(rt.state.menu.is_none() && log(&rt).is_empty());
}

#[test]
fn whoever_was_writing_goes_on_after_a_menu() {
    let mut rt = window();
    click(&mut rt, "field");
    write(&mut rt, "ab");
    rt.state.open_menu(
        At::Point(100.0, 100.0),
        vec![Item::new("Bold").run(|w, _| note(w, "bold")).into()],
        &mut Tx::default(),
    );
    settle(&mut rt);
    click(&mut rt, "button");
    press(&mut rt, "Escape");
    click(&mut rt, "field");
    write(&mut rt, "c");
    assert_eq!(rt.state.the::<Log>().1.text, "abc");
}

#[test]
fn a_menu_is_used_with_the_pointer() {
    let mut rt = window();
    click(&mut rt, "button");
    click(&mut rt, "menu-2");
    assert_eq!(labels(&rt), ["Sheet", "Sketch"]);
    click(&mut rt, "menu-0");
    assert_eq!(log(&rt), ["sheet"]);
}

#[test]
fn a_question_waits_for_its_answer() {
    let mut rt = window();
    let ask = |rt: &mut Runtime<Window>| {
        tasks::spawn(async {
            let yes = Question::new("Delete it?", "Delete").danger().confirm().await;
            huangnotes_base::with(move |w, _| note(w, if yes { "yes" } else { "no" })).await;
        });
        rt.frame(0.0);
        rt.frame(0.2);
    };
    ask(&mut rt);
    assert!(words(&rt).contains("Delete it?"));
    click(&mut rt, "question-yes");
    ask(&mut rt);
    press(&mut rt, "Escape");
    ask(&mut rt);
    click(&mut rt, "question-close");
    assert_eq!(log(&rt), ["yes", "no", "no"]);
}

#[test]
fn a_question_takes_a_line_of_text() {
    let mut rt = window();
    tasks::spawn(async {
        let name = Question::new("Name this version", "Save").line("Draft").await;
        huangnotes_base::with(move |w, _| note(w, &name.unwrap_or("nothing".into()))).await;
    });
    rt.frame(0.0);
    rt.frame(0.2);
    rt.frame(0.2);
    // What is there is selected, so that typing replaces it.
    write(&mut rt, "Before the fire");
    press(&mut rt, "Enter");
    assert_eq!(log(&rt), ["Before the fire"]);
}

#[test]
fn messages_go_by_themselves() {
    let mut rt = window();
    rt.state.toast("Kept.");
    rt.state.offer("It is in the trash.", "Undo", |w, _| note(w, "undone"));
    attempt(async { Err(CallError::new("library", "The disk is full.")) });
    settle(&mut rt);
    let said = words(&rt);
    assert!(["Kept.", "It is in the trash.", "The disk is full."].iter().all(|text| said.contains(text)), "{said}");
    wait(&mut rt, 5.0);
    let said = words(&rt);
    assert!(!said.contains("Kept.") && said.contains("It is in the trash."), "{said}");
    let undo = keys(&rt).into_iter().find(|key| key.ends_with("-act")).unwrap();
    click(&mut rt, &undo);
    assert_eq!(log(&rt), ["undone"]);
    wait(&mut rt, 6.0);
    assert!(rt.state.toasts.list.is_empty());
}

#[derive(Default)]
struct Long(TextEdit, bool);

/// A field above a list that is too long for its place, as in the lists of fonts.
fn long(w: &Window, _: &mut Cx<Window>) -> El {
    let (t, Long(edit, is_virtual)) = (&w.theme, w.the::<Long>());
    let line = |at: usize| el().w_full().h(30.0).child(text(format!("Line {at}")));
    let lines = if *is_virtual {
        col().w_full().growth(GrowthSpec::default()).virtual_rows(
            500,
            30.0,
            |_: &Window, at| format!("line-{at}").into(),
            move |_: &Window, at| line(at),
        )
    } else {
        col().w_full().children((0..500).map(line))
    };
    let field = ui::bare_field(t, edit, "Search").key("field").min_h(40.0);
    let sheet = ui::floating(t, col().key("sheet")).w(300.0).max_h(460.0).clip_rounded(10.0);
    let sheet = sheet.child(field).child(ui::line(t)).child(ui::bars::fitted(t, "lines", lines));
    col().w_full().h_full().child(sheet)
}

#[test]
fn a_long_list_has_a_bar_and_leaves_what_is_above_it_as_it_is() {
    for is_virtual in [false, true] {
        let mut rt = open(long, (800.0, 600.0), |w| w.set(Long(TextEdit::default(), is_virtual)));
        wait(&mut rt, 0.2);
        let place = |rt: &Runtime<Window>, key: &str| {
            let found = rt.elements().into_iter().find(|one| one.key.as_deref() == Some(key));
            found.unwrap_or_else(|| panic!("no {key}")).rect
        };
        assert_eq!(place(&rt, "sheet")[3], 460.0);
        assert_eq!(place(&rt, "field")[3], 40.0, "virtual: {is_virtual}");
        let (lines, bar) = (place(&rt, "lines"), place(&rt, "lines-bar"));
        assert_eq!(bar, [lines[0] + lines[2] - 12.0, lines[1], 12.0, lines[3]], "virtual: {is_virtual}");
    }
}
