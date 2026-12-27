//! Writes on a page that nobody sees, with keys and the pointer.

mod common;

use common::*;
use huangnotes_base::look::{Measure, Paragraphs};
use huangnotes_base::testing::{press, settle, wait, words, write};
use huangnotes_editor::model::Node;
use huangnotes_editor::select::Selection;
use serde_json::{Value, json};

#[test]
fn a_text_can_be_written() {
    let mut rt = start(d(vec![p("One.")]));
    tap(&mut rt, 600.0, 10.0);
    write(&mut rt, " Two \"words\" -- yes...");
    assert_eq!(doc(&rt), r#"doc(paragraph("One. Two “words” — yes…"))"#);
    press(&mut rt, "Enter");
    write(&mut rt, "## A heading");
    press(&mut rt, "Enter");
    write(&mut rt, "- a list");
    press(&mut rt, "Enter");
    write(&mut rt, "with **bold** in it");
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("One. Two “words” — yes…"), heading("A heading"), bulletList(listItem(paragraph("a list")), listItem(paragraph("with ", "bold", " in it"))), paragraph())"#
    );
    assert!(part(&rt).edits() > 0);
    // Everything can be taken back, and brought back.
    let written = doc(&rt);
    for _ in 0..40 {
        press(&mut rt, "Mod+Z");
    }
    assert_eq!(doc(&rt), r#"doc(paragraph("One."))"#);
    for _ in 0..40 {
        press(&mut rt, "Mod+Y");
    }
    assert_eq!(doc(&rt), written);
}

#[test]
fn elements_are_as_high_as_the_page_has_planned() {
    let long = "The ferry left without her. She stood on the pier until the lamps along the far shore had gone out. "
        .repeat(5);
    let marks = json!([{ "type": "bold" }, { "type": "italic" }]);
    let content = d(vec![
        p(&long),
        json!({ "type": "paragraph", "content": [{ "type": "text", "text": long, "marks": marks }, { "type": "footnote", "attrs": { "text": "a" } }, { "type": "text", "text": " and code ", "marks": [{ "type": "code" }] }, { "type": "text", "text": long }] }),
        json!({ "type": "blockquote", "content": [p(&long)] }),
        json!({ "type": "codeBlock", "content": [{ "type": "text", "text": "let x = 1;\n\n    let y = 2;" }] }),
        json!({ "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": long }] }),
    ]);
    for justify in [false, true] {
        let mut own = setting();
        own.look.justify = justify;
        own.look.paragraphs = if justify { Paragraphs::Indent } else { Paragraphs::Space };
        let rt = start_with(content.clone(), own);
        let planned = part(&rt).planned();
        assert!(planned.len() >= 5);
        for (key, height) in planned {
            let [.., found] = place(&rt, &key).unwrap_or_else(|| panic!("{key} is drawn"));
            assert!((found - height).abs() < 0.6, "{key} is {found} high instead of {height}");
        }
    }
}

/// A narrow justified page.
fn narrow(blocks: Vec<Value>, language: Option<&str>) -> Rt {
    justified(blocks, language, 38.0)
}

fn justified(blocks: Vec<Value>, language: Option<&str>, characters: f32) -> Rt {
    let mut own = setting();
    own.look.justify = true;
    own.look.paragraphs = Paragraphs::Indent;
    own.look.measure = Measure::Characters(characters);
    own.language = language.map(str::to_owned);
    start_all_with(d(blocks), own).0
}

const LONG: &str = "The understanding between them had disappeared without either of them noticing, and \
    nevertheless the harbourmaster continued entertaining his extraordinary acquaintances until morning—when \
    everybody considered departing.";

#[test]
fn words_are_divided_at_the_ends_of_justified_lines() {
    let figure = json!({ "type": "figure", "attrs": { "file": "ab".repeat(32), "media": "image", "size": "small",
        "float": "left", "width": 400, "height": 300 } });
    let note = json!({ "type": "footnote", "attrs": { "text": "a" } });
    let bold = json!([{ "type": "bold" }]);
    let mixed = json!({ "type": "paragraph", "content": [{ "type": "text", "text": &LONG[..60] }, note,
        { "type": "text", "text": &LONG[60..150], "marks": bold }, { "type": "text", "text": &LONG[150..] }] });
    for blocks in [vec![p(LONG)], vec![p("One."), mixed], vec![figure, p(LONG), p(LONG)]] {
        let mut rt = narrow(blocks.clone(), Some("en"));
        assert!(words(&rt).contains("- "), "{}", words(&rt));
        // That is only how it looks.
        assert_eq!(part(&rt).read(), Node::read(&d(blocks)).unwrap().write());
        for (key, height) in part(&rt).planned() {
            let [.., found] = place(&rt, &key).unwrap_or_else(|| panic!("{key} is drawn"));
            assert!((found - height).abs() < 0.6, "{key} is {found} high instead of {height}");
        }
        // Wherever a letter is, a press puts the caret there, also beside a hyphen.
        let mut letters = Vec::new();
        part(&rt).state().doc().descendants(&mut |node, pos, _| {
            letters.extend(node.text().unwrap_or_default().char_indices().map(|(i, _)| pos + i));
            true
        });
        for pos in letters.into_iter().step_by(2) {
            let [x, y, _, h] = part(&rt).where_is(pos).unwrap();
            if y + h < 690.0 {
                // So late that it is no second click.
                rt.frame(1.0);
                tap(&mut rt, x + 0.2, y + h / 2.0);
                assert_eq!(selection(&rt), Selection::caret(pos));
            }
        }
    }
    // Other languages have other patterns, and most none.
    assert!(!words(&narrow(vec![p(LONG)], Some("vi"))).contains("- "));
}

#[test]
fn chosen_lines_are_drawn_as_they_were_planned() {
    let figure = |float: &str| {
        json!({ "type": "figure", "attrs": { "file": "ab".repeat(32), "media": "image", "size": "small",
            "float": float, "width": 400, "height": 300 } })
    };
    for characters in 26..90 {
        // Where a word is longer than a line, Rune chooses the lines.
        let address = format!("{} https://example.org/{} {}", &LONG[..80], "salt".repeat(20), &LONG[80..]);
        let blocks = vec![p(LONG), figure("left"), p(LONG), p(&address), p(LONG), figure("right"), p(LONG)];
        let rt = justified(blocks, Some("en"), characters as f32);
        for (key, height) in part(&rt).planned() {
            let [.., found] = place(&rt, &key).unwrap_or_else(|| panic!("{key} is drawn"));
            assert!((found - height).abs() < 0.6, "{characters}: {key} is {found} high instead of {height}");
        }
    }
}

#[test]
fn justified_lines_end_at_the_margin() {
    let figure = json!({ "type": "figure", "attrs": { "file": "ab".repeat(32), "media": "image", "size": "small",
        "float": "left", "width": 400, "height": 260 } });
    for language in ["en", "vi"] {
        let mut rt = narrow(vec![figure.clone(), p(LONG), p(LONG)], Some(language));
        press(&mut rt, "Tab");
        let mut ends: Vec<[f32; 2]> = Vec::new();
        let last = part(&rt).where_is(part(&rt).state().doc().content().size() - 1).unwrap();
        let mut y = 30.0;
        while y < last[1].min(660.0) {
            rt.frame(1.0);
            tap(&mut rt, 600.0, y);
            press(&mut rt, "End");
            let [x, top, ..] = caret(&rt);
            if ends.last().is_none_or(|before| top > before[1] + 5.0) {
                ends.push([x, top]);
            }
            y += 16.0;
        }
        // A word alone on a line can't reach it, nor do the last lines of the two paragraphs.
        let margin = ends.iter().map(|end| end[0]).fold(0.0, f32::max);
        let short = ends.iter().filter(|end| margin - end[0] > 3.0).count();
        let alone = if language == "vi" { 2 } else { 0 };
        assert!(ends.len() > 8 && short <= 2 + alone, "{language}: {ends:?}");
    }
}

#[test]
fn the_caret_goes_where_the_pointer_is() {
    let mut rt = start(d(vec![p("The ferry left without her."), p("She stood on the pier.")]));
    tap(&mut rt, 600.0, 10.0);
    assert_eq!(selection(&rt), Selection::caret(28));
    let end = caret(&rt);
    // At the beginning of the second line.
    tap(&mut rt, 100.0, 60.0);
    assert_eq!(selection(&rt), Selection::caret(30));
    let start = caret(&rt);
    assert!(start[0] < end[0] && start[1] > end[1] + 20.0, "{start:?} {end:?}");
    // Wherever a letter is, a press puts the caret there.
    for pos in [5, 12, 20, 33, 40] {
        let [x, y, w, h] = part(&rt).where_is(pos).unwrap();
        tap(&mut rt, x + w / 2.0, y + h / 2.0);
        assert_eq!(selection(&rt), Selection::caret(pos));
        let drawn = caret(&rt);
        assert!((drawn[0] + drawn[2] / 2.0 - x).abs() < 1.0 && drawn[1] >= y && drawn[1] + drawn[3] <= y + h + 0.5);
    }
}

#[test]
fn a_picture_beside_the_text_leads_no_press_astray() {
    let figure = |float: &str| {
        json!({ "type": "figure", "attrs": { "file": "ab".repeat(32), "media": "image", "alt": "", "size": "small",
            "float": float, "width": 400, "height": 300, "loop": false, "autoplay": false, "muted": false } })
    };
    let line = "Wind pushed at the canvas and the lamps swung all together.";
    for at in 0..6 {
        let mut blocks = vec![p(line); 6];
        blocks.insert(at, figure(if at % 2 == 0 { "left" } else { "right" }));
        let (mut rt, ..) = start_all(d(blocks));
        wait(&mut rt, 0.3);
        let is_line = |key: &str| key.split_once('.').is_some_and(|(id, _)| id.bytes().all(|b| b.is_ascii_digit()));
        let lines = rt.elements().into_iter().filter(|one| one.key.as_deref().is_some_and(is_line));
        let lines: Vec<[f32; 4]> = lines.map(|one| one.rect).filter(|rect| rect[1] + rect[3] < 700.0).collect();
        assert!(lines.len() >= 5, "{lines:?}");
        for [x, y, _, h] in lines {
            tap(&mut rt, x + 40.0, y + h / 2.0);
            let caret = caret(&rt)[1];
            assert!(
                (y - 4.0..y + h + 4.0).contains(&caret),
                "picture at {at}: pressed at {y}, the caret is at {caret}"
            );
        }
    }
}

#[test]
fn arrows_go_through_lines_and_paragraphs() {
    let long = "The ferry left without her. She stood on the pier until the lamps along the far shore had gone out one by one, and only then did she notice that her hands had stopped shaking.";
    let mut rt = start(d(vec![p(long), p("Short."), p(long)]));
    tap(&mut rt, 130.0, 10.0);
    press(&mut rt, "End");
    let end = caret(&rt);
    let Selection::Text { head, .. } = selection(&rt) else { panic!() };
    assert!(head > 40 && head < 80, "the end of the first line, not of the paragraph: {head}");
    press(&mut rt, "ArrowDown");
    assert!((caret(&rt)[0] - end[0]).abs() < 12.0, "as far from the left as before: {:?} {end:?}", caret(&rt));
    press(&mut rt, "ArrowDown");
    press(&mut rt, "ArrowDown");
    // In the short line, and then far to the right again.
    assert_eq!(selection(&rt), Selection::caret(long.len() + 2 + 1 + 6));
    press(&mut rt, "ArrowDown");
    assert!((caret(&rt)[0] - end[0]).abs() < 12.0);
    press(&mut rt, "Home");
    assert_eq!(selection(&rt), Selection::caret(long.len() + 2 + 8 + 1));
    press(&mut rt, "ArrowLeft");
    assert_eq!(selection(&rt), Selection::caret(long.len() + 2 + 1 + 6));
    press(&mut rt, "Mod+ArrowLeft");
    press(&mut rt, "Mod+ArrowLeft");
    assert_eq!(selection(&rt), Selection::caret(long.len() + 2 + 1));
    press(&mut rt, "Mod+Shift+End");
    assert_eq!(selection(&rt), Selection::Text { anchor: long.len() + 3, head: 2 * long.len() + 11 });
    press(&mut rt, "Mod+Home");
    press(&mut rt, "Mod+ArrowRight");
    assert_eq!(selection(&rt), Selection::caret(5));
    press(&mut rt, "Shift+ArrowRight");
    press(&mut rt, "Mod+Shift+ArrowRight");
    assert_eq!(selection(&rt), Selection::Text { anchor: 5, head: 11 });
    press(&mut rt, "Backspace");
    assert!(doc(&rt).starts_with(r#"doc(paragraph("The left without"#), "{}", doc(&rt));
}

#[test]
fn a_page_down_moves_the_page_and_leaves_the_caret_where_it_is() {
    let line = "Wind pushed at the canvas and the lamps swung all together.";
    let mut rt = start(d(vec![p(line); 120]));
    // How far the page is scrolled, and how high the caret is on the screen.
    let seen = |rt: &Rt| (-place(rt, &part(rt).key()).unwrap()[1], caret(rt)[1]);
    tap(&mut rt, 300.0, 300.0);
    wait(&mut rt, 0.5);
    let (top, high) = seen(&rt);
    let mut last = top;
    for _ in 0..5 {
        press(&mut rt, "PageDown");
        wait(&mut rt, 0.5);
        let (now, at) = seen(&rt);
        assert!((400.0..650.0).contains(&(now - last)) && (at - high).abs() < 20.0, "{last} → {now}, {high} → {at}");
        last = now;
    }
    for _ in 0..5 {
        press(&mut rt, "PageUp");
        wait(&mut rt, 0.5);
    }
    let (now, _) = seen(&rt);
    assert!(now < 60.0, "{now}");
}

#[test]
fn the_pointer_selects_letters_words_and_paragraphs() {
    let mut rt = start(d(vec![p("The ferry left without her."), p("She stood on the pier.")]));
    let at = |rt: &mut Rt, pos: usize| {
        let [x, y, w, h] = part(rt).where_is(pos).unwrap();
        (x + w / 2.0, y + h / 2.0)
    };
    let (from, to) = (at(&mut rt, 5), at(&mut rt, 34));
    rt.pointer_down(from.0, from.1);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(to.0, to.1);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(to.0, to.1);
    settle(&mut rt);
    assert_eq!(selection(&rt), Selection::Text { anchor: 5, head: 34 });
    write(&mut rt, "x");
    assert_eq!(doc(&rt), r#"doc(paragraph("The xstood on the pier."))"#);
    press(&mut rt, "Mod+Z");
    wait(&mut rt, 1.0);
    let (x, y) = at(&mut rt, 7);
    tap(&mut rt, x, y);
    tap(&mut rt, x, y);
    assert_eq!(selection(&rt), Selection::Text { anchor: 5, head: 10 });
    tap(&mut rt, x, y);
    assert_eq!(selection(&rt), Selection::Text { anchor: 1, head: 28 });
    press(&mut rt, "Mod+B");
    let bold = Node::read(&part(&rt).read()).unwrap();
    assert!(format!("{}", bold.write()).contains(r#""marks":[{"type":"bold"}]"#));
}

/// Every place where the caret can be is reached with the arrows, one after the other,
/// through everything that can be in a text.
#[test]
fn arrows_reach_everything_and_come_back() {
    let item = |blocks: Vec<Value>| json!({ "type": "listItem", "content": blocks });
    let cell = |text: &str| json!({ "type": "tableCell", "content": [p(text)] });
    let (mut rt, ..) = start_all(d(vec![
        p("ab"),
        json!({ "type": "horizontalRule" }),
        json!({ "type": "bulletList", "content": [item(vec![p("c"), json!({ "type": "bulletList", "content": [item(vec![p("d")])] })])] }),
        json!({ "type": "table", "content": [{ "type": "tableRow", "content": [cell("e"), cell("f")] }, { "type": "tableRow", "content": [cell("g"), cell("")] }] }),
        json!({ "type": "figure", "attrs": { "file": "x" }, "content": [{ "type": "text", "text": "h" }] }),
        json!({ "type": "paragraph", "content": [{ "type": "text", "text": "i" }, { "type": "footnote", "attrs": { "text": "n" } }, { "type": "text", "text": "j" }] }),
    ]));
    let [x, y, _, h] = part(&rt).where_is(1).unwrap();
    tap(&mut rt, x, y + h / 2.0);
    for (there, back) in [("ArrowRight", "ArrowLeft"), ("ArrowDown", "ArrowUp")] {
        press(&mut rt, "Mod+Home");
        let mut way = vec![selection(&rt)];
        for _ in 0..60 {
            press(&mut rt, there);
            if way.last() != Some(&selection(&rt)) {
                way.push(selection(&rt));
            }
        }
        let size = part(&rt).state().doc().content().size();
        assert_eq!(way.last(), Some(&Selection::caret(size - 1)), "{there} ends at the end: {way:?}");
        let texts = way.iter().filter(|s| s.is_text()).count();
        assert!(texts >= if there == "ArrowRight" { 20 } else { 7 }, "{there}: {way:?}");
        for _ in 0..60 {
            press(&mut rt, back);
        }
        assert_eq!(selection(&rt), Selection::caret(1), "{back} comes back");
    }
}
