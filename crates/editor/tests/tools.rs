//! Everything around the writing itself: copying, bars, lists, small windows, finding.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use common::*;
use huangnotes_base::outside::{self, Outside, Words};
use huangnotes_base::testing::{click, keys, press, settle, wait, words, write};
use huangnotes_editor::clip;
use huangnotes_editor::page::{Dragged, Part};
use huangnotes_editor::select::Selection;
use rune::{ClipboardContent, Ime};
use serde_json::{Value, json};

fn marked(text: &str, kind: &str, attrs: Value) -> Value {
    json!({ "type": "text", "text": text, "marks": [{ "type": kind, "attrs": attrs }] })
}

fn line(content: Vec<Value>) -> Value {
    json!({ "type": "paragraph", "content": content })
}

fn words_of(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

/// Something in the window whose key ends like this.
fn find(rt: &Rt, end: &str) -> Option<[f32; 4]> {
    rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(|key| key.ends_with(end))).map(|e| e.rect)
}

/// Whether something isn't there any more, once it has faded.
fn gone(rt: &mut Rt, end: &str) -> bool {
    wait(rt, 0.5);
    find(rt, end).is_none()
}

fn paste(rt: &mut Rt, content: ClipboardContent) {
    rt.paste_content(content);
    settle(rt);
}

fn end(rt: &mut Rt) {
    tap(rt, 700.0, 8.0);
    press(rt, "Mod+End");
}

#[test]
fn a_piece_comes_back_without_loss() {
    let list = json!({ "type": "bulletList", "content": [
        { "type": "listItem", "content": [line(vec![words_of("Salt and "), marked("rope", "comment", json!({ "id": "c1", "text": "Which?", "at": 5 }))])] },
        { "type": "listItem", "content": [p("Lamps")] }
    ] });
    let ruby = line(vec![
        marked("東京", "ruby", json!({ "rt": "とうきょう" })),
        json!({ "type": "footnote", "attrs": { "text": "A town." } }),
    ]);
    let (mut rt, _, board) = start_all(d(vec![p("Before"), list, ruby, p("")]));
    end(&mut rt);
    let all = part(&rt).read();
    press(&mut rt, "Mod+A");
    press(&mut rt, "Mod+C");
    let copied = board.content().unwrap();
    assert_eq!(copied.text(), "Before\n\nSalt and rope\n\nLamps\n\n東京\n\n");
    let html = copied.html().unwrap();
    assert!(html.contains("<li>") && html.contains("Salt and") && !html.contains("Which?</"), "{html}");
    press(&mut rt, "Mod+X");
    assert_eq!(doc(&rt), "doc(paragraph())");
    press(&mut rt, "Mod+V");
    assert_eq!(part(&rt).read(), all);
    // The same from another window, which has nothing but the clipboard.
    let other = copied.html().unwrap().replacen("data-huangnotes=\"", "data-huangnotes=\"x", 1);
    press(&mut rt, "Mod+A");
    paste(&mut rt, ClipboardContent::new(copied.text()).with_html(other));
    assert_eq!(part(&rt).read(), all);
    // Without its marks where that is wanted.
    press(&mut rt, "Mod+A");
    press(&mut rt, "Mod+Shift+V");
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("Before"), paragraph("Salt and rope"), paragraph("Lamps"), paragraph("東京"), paragraph())"#
    );
}

#[test]
fn text_from_elsewhere_keeps_what_a_note_can_hold() {
    let (mut rt, shelf, _) = start_all(d(vec![p("Here:"), p("")]));
    end(&mut rt);
    let html = r#"<h2>Boats</h2><p>Some <b>old</b> ones, see <a href="https://a.example/x">this</a>.<script>x()</script></p>
        <img src="https://a.example/boat.png" alt="A boat"><img src="https://a.example/lost.png"><ul><li>Punt</li></ul>"#;
    paste(&mut rt, ClipboardContent::new("Boats").with_html(html));
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("Here:"), heading("Boats"), paragraph("Some ", "old", " ones, see ", "this", "."), figure(), bulletList(listItem(paragraph("Punt"))), paragraph())"#
    );
    let read = part(&rt).read();
    assert_eq!(read["content"][3]["attrs"]["file"], "fetched");
    assert_eq!(read["content"][3]["attrs"]["alt"], "A boat");
    assert!(words(&rt).contains("A picture on that page couldn’t be fetched."));
    assert_eq!(shelf.asked.lock().unwrap().iter().filter(|(command, _)| command == "file.fetch").count(), 2);
    // All of that is one step.
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt), r#"doc(paragraph("Here:"), paragraph())"#);

    paste(&mut rt, ClipboardContent::new("# One\n\n- two\n- **three**\n"));
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("Here:"), heading("One"), bulletList(listItem(paragraph("two")), listItem(paragraph("three"))), paragraph())"#
    );
    press(&mut rt, "Mod+Z");
    press(&mut rt, "Backspace");
    paste(&mut rt, ClipboardContent::new(" plain,\r\n\r\nin *two* lines (https://b.example/y_z). End"));
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("Here: plain,"), paragraph("in ", "two", " lines (", "https://b.example/y_z", "). End"))"#
    );
    assert_eq!(part(&rt).read()["content"][1]["content"][3]["marks"][0]["attrs"]["href"], "https://b.example/y_z");
}

#[test]
fn code_stays_code() {
    let (mut rt, ..) = start_all(d(vec![p("")]));
    end(&mut rt);
    let html = r#"<html><body><!--StartFragment--><meta charset='utf-8'><div style="color: #ccc;font-family: Consolas, 'Courier New', monospace;font-weight: normal;white-space: pre;"><div><span>let a = 1;</span></div></div><!--EndFragment--></body></html>"#;
    paste(&mut rt, ClipboardContent::new("let a = 1;\r\n    let b = *a*;").with_html(html));
    assert_eq!(doc(&rt), r#"doc(codeBlock("let a = 1;\n    let b = *a*;"), paragraph())"#);
    write(&mut rt, "/");
    assert!(find(&rt, "-choice-0").is_none());
    assert_eq!(part(&rt).read()["content"][0]["attrs"]["language"], Value::Null);
    // In a block of code everything is code.
    select(&mut rt, "let a");
    paste(&mut rt, ClipboardContent::new("**x**\ny").with_html("<b>x</b><p>y</p>"));
    assert!(doc(&rt).starts_with(r#"doc(codeBlock("**x**\ny = 1;"#), "{}", doc(&rt));
}

#[test]
fn an_address_makes_a_link_of_selected_words() {
    let (mut rt, ..) = start_all(d(vec![p("See the old harbour today")]));
    select(&mut rt, "old harbour");
    paste(&mut rt, ClipboardContent::new("https://a.example"));
    assert_eq!(doc(&rt), r#"doc(paragraph("See the ", "old harbour", " today"))"#);
    assert_eq!(part(&rt).read()["content"][0]["content"][1]["marks"][0]["attrs"]["href"], "https://a.example");
}

#[test]
fn files_go_into_the_text() {
    let (mut rt, shelf, _) = start_all(d(vec![p("One"), p("Two")]));
    end(&mut rt);
    let png = rune::ClipboardImage::from_png(picture()).unwrap();
    paste(&mut rt, ClipboardContent::default().with_image(png));
    assert_eq!(doc(&rt), r#"doc(paragraph("One"), paragraph("Two"), figure(), paragraph())"#);
    let (name, bytes) = shelf.stored.lock().unwrap()[0].clone();
    assert!(name.starts_with("Picture ") && name.ends_with(".png") && bytes == picture(), "{name}");
    press(&mut rt, "Mod+Z");
    // Let go over the first paragraph, they come below it.
    let [x, y, _, h] = part(&rt).where_is(2).unwrap();
    rt.drop_files(vec!["a.png".into(), "b.txt".into(), "c.mp4".into()], Some((x, y + h / 2.0)));
    settle(&mut rt);
    assert_eq!(doc(&rt), r#"doc(paragraph("One"), figure(), figure(), paragraph(), paragraph("Two"))"#);
    assert_eq!(part(&rt).read()["content"][2]["attrs"]["media"], "video");
    assert!(words(&rt).contains("Only pictures, video and sound can go into a text."));
    // Rows of the tree become links, drawings are shown.
    let id = rt.state.the::<Shown>().0;
    let [x, y, _, h] = part(&rt).where_is(1).unwrap();
    rt.update(move |w, tx| {
        let text = w.get_mut(id).unwrap();
        text.hold_over(Some((x, y + h / 2.0)));
        let kind = huangnotes_base::types::Kind::Text;
        text.drop_notes(id, &[Dragged { id: "ines".into(), title: "Inês".into(), kind }], tx);
    });
    settle(&mut rt);
    assert!(doc(&rt).starts_with(r#"doc(paragraph("Inês", "One")"#), "{}", doc(&rt));
}

#[test]
fn the_bar_for_words_leaves_the_caret_in_the_text() {
    let (mut rt, ..) = start_all(d(vec![p("The ferry left without her."), p("She stood on the pier.")]));
    end(&mut rt);
    assert!(find(&rt, "-format").is_none());
    select(&mut rt, "ferry left");
    let bar = find(&rt, "-format").expect("a bar for the words");
    let [x, y, ..] = part(&rt).where_is(5).unwrap();
    assert!(bar[1] > y && bar[0] < x + 60.0, "below the first line, near the words: {bar:?} {x} {y}");
    click(&mut rt, "bold");
    click(&mut rt, "italic");
    let marks = &part(&rt).read()["content"][0]["content"][1]["marks"];
    assert_eq!(marks, &json!([{ "type": "bold" }, { "type": "italic" }]));
    // What is written next still replaces the words.
    click(&mut rt, "more-formatting");
    click(&mut rt, "menu-2");
    assert!(doc(&rt).starts_with(r#"doc(heading("The ", "ferry left""#), "{}", doc(&rt));
    write(&mut rt, "boat");
    assert!(doc(&rt).starts_with(r#"doc(heading("The ", "boat", " without her.")"#), "{}", doc(&rt));
    assert!(gone(&mut rt, "-format"));
    select(&mut rt, "pier");
    click(&mut rt, "link");
    write(&mut rt, "a.example");
    press(&mut rt, "Enter");
    assert_eq!(part(&rt).read()["content"][1]["content"][1]["marks"][0]["attrs"]["href"], "https://a.example");
    // The caret is in the text again.
    write(&mut rt, "quay");
    assert!(doc(&rt).ends_with(r#"paragraph("She stood on the ", "quay", "."))"#), "{}", doc(&rt));
}

#[test]
fn tables_and_pictures_have_bars() {
    let cell = |text: &str| json!({ "type": "tableCell", "content": [p(text)] });
    let row = |a: &str, b: &str| json!({ "type": "tableRow", "content": [cell(a), cell(b)] });
    let picture = json!({ "type": "figure", "attrs": { "file": "here", "media": "image", "width": 300, "height": 200, "size": "small" } });
    let (mut rt, ..) =
        start_all(d(vec![p("Above"), json!({ "type": "table", "content": [row("a", "b")] }), picture, p("Below")]));
    select(&mut rt, "a");
    press(&mut rt, "ArrowRight");
    click(&mut rt, "add-row");
    click(&mut rt, "add-column");
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("Above"), table(tableRow(tableCell(paragraph("a")), tableCell(paragraph()), tableCell(paragraph("b"))), tableRow(tableCell(paragraph()), tableCell(paragraph()), tableCell(paragraph()))), figure(), paragraph("Below"))"#
    );
    click(&mut rt, "more-table");
    click(&mut rt, "menu-0");
    assert!(doc(&rt).contains(r#"tableHeader(paragraph("a"))"#));
    click(&mut rt, "more-table");
    click(&mut rt, "menu-5");
    assert_eq!(doc(&rt), r#"doc(paragraph("Above"), figure(), paragraph("Below"))"#);

    let media =
        rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(|key| key.starts_with("media-"))).unwrap().rect;
    assert!((media[2] / media[3] - 1.5).abs() < 0.01, "{media:?}");
    tap(&mut rt, media[0] + 20.0, media[1] + 60.0);
    assert!(matches!(selection(&rt), Selection::Node(_)));
    click(&mut rt, "picture-size");
    click(&mut rt, "menu-2");
    assert_eq!(part(&rt).read()["content"][1]["attrs"]["size"], "wide");
    click(&mut rt, "picture-words");
    write(&mut rt, " The pier ");
    press(&mut rt, "Enter");
    assert_eq!(part(&rt).read()["content"][1]["attrs"]["alt"], "The pier");
    click(&mut rt, "picture-other");
    let attrs = part(&rt).read()["content"][1]["attrs"].clone();
    assert_eq!((&attrs["file"], &attrs["alt"], &attrs["size"]), (&json!("chosen"), &json!("The pier"), &json!("wide")));
    click(&mut rt, "picture-out");
    assert_eq!(doc(&rt), r#"doc(paragraph("Above"), paragraph("Below"))"#);
}

#[test]
fn a_slash_inserts_something() {
    let (mut rt, ..) = start_all(d(vec![p("One")]));
    end(&mut rt);
    write(&mut rt, " and/or");
    assert!(find(&rt, "-choice-0").is_none(), "a slash after a letter is a slash");
    press(&mut rt, "Enter");
    write(&mut rt, "/");
    assert!(find(&rt, "-choice-9").is_some());
    write(&mut rt, "head");
    assert!(find(&rt, "-choice-2").is_some() && find(&rt, "-choice-3").is_none());
    press(&mut rt, "ArrowDown");
    press(&mut rt, "Enter");
    write(&mut rt, "Two");
    assert_eq!(doc(&rt), r#"doc(paragraph("One and/or"), heading("Two"), paragraph())"#);
    assert_eq!(part(&rt).read()["content"][1]["attrs"]["level"], 2);
    press(&mut rt, "Enter");
    write(&mut rt, "/pic");
    press(&mut rt, "Escape");
    assert!(gone(&mut rt, "-choice-0"));
    write(&mut rt, "t");
    assert!(find(&rt, "-choice-0").is_none(), "it stays closed");
    press(&mut rt, "Backspace");
    write(&mut rt, " /pic");
    press(&mut rt, "Tab");
    assert!(doc(&rt).contains(r#"paragraph("/pic "), figure(), figure(), paragraph()"#), "{}", doc(&rt));
    write(&mut rt, "/mind");
    press(&mut rt, "Enter");
    let read = part(&rt).read();
    let embed = read["content"].as_array().unwrap().iter().find(|node| node["type"] == "noteEmbed").unwrap();
    assert_eq!(embed["attrs"]["note"], "Inside drawing Mind map");
}

#[test]
fn an_at_sign_links_a_note() {
    let (mut rt, ..) = start_all(d(vec![p("With")]));
    end(&mut rt);
    write(&mut rt, " @in");
    assert!(words(&rt).contains("Inês") && words(&rt).contains("New note “in”"), "{}", words(&rt));
    press(&mut rt, "Enter");
    write(&mut rt, " and (@har");
    let choice = find(&rt, "-choice-0").unwrap();
    tap(&mut rt, choice[0] + 20.0, choice[1] + 10.0);
    write(&mut rt, "), @Old Tom");
    assert!(words(&rt).contains("New note “Old Tom”"));
    press(&mut rt, "Enter");
    write(&mut rt, ".");
    assert_eq!(doc(&rt), r#"doc(paragraph("With ", "Inês", " and (", "Harbour town", "), ", "Old Tom", "."))"#);
    let read = part(&rt).read();
    assert_eq!(read["content"][0]["content"][1]["marks"][0]["attrs"]["href"], "note:ines");
    assert_eq!(read["content"][0]["content"][5]["marks"][0]["attrs"]["href"], "note:Shelf text Old Tom");
}

#[test]
fn comments_and_footnotes_are_written_beside_the_text() {
    let (mut rt, ..) = start_all(d(vec![p("The ferry left without her."), p("She stood on the pier.")]));
    select(&mut rt, "ferry");
    press(&mut rt, "Mod+Alt+M");
    wait(&mut rt, 0.1);
    write(&mut rt, "Which one?");
    let comment = part(&rt).comments().remove(0);
    assert_eq!((&comment.text[..], &comment.quote[..]), ("Which one?", "ferry"));
    press(&mut rt, "Escape");
    assert!(gone(&mut rt, "-margin"));
    // Written in one go, it is taken back in one step.
    press(&mut rt, "Mod+Z");
    assert_eq!(part(&rt).comments()[0].text, "");
    press(&mut rt, "Mod+Y");
    assert_eq!(part(&rt).comments()[0].text, "Which one?");
    // A press on the words shows it, and one elsewhere lets it go.
    let [x, y, _, h] = part(&rt).where_is(7).unwrap();
    tap(&mut rt, x, y + h / 2.0);
    assert!(find(&rt, "-margin").is_some());
    write(&mut rt, "-");
    assert!(doc(&rt).contains(r#""fe-rry""#), "the caret is still in the text: {}", doc(&rt));
    click(&mut rt, "margin-remove");
    assert_eq!(part(&rt).comments(), []);
    // Left empty, it was a slip.
    select(&mut rt, "pier");
    click(&mut rt, "comment");
    assert_eq!(part(&rt).comments().len(), 1);
    let [x, y, _, h] = part(&rt).where_is(3).unwrap();
    tap(&mut rt, x, y + h / 2.0);
    assert_eq!(part(&rt).comments(), []);

    end(&mut rt);
    write(&mut rt, " /foot");
    press(&mut rt, "Enter");
    write(&mut rt, "At low tide.");
    let read = part(&rt).read();
    assert_eq!(read["content"][1]["content"][1], json!({ "type": "footnote", "attrs": { "text": "At low tide." } }));
    press(&mut rt, "Mod+Enter");
    write(&mut rt, "Then");
    assert!(doc(&rt).ends_with(r#"paragraph("She stood on the pier. ", footnote, "Then"))"#), "{}", doc(&rt));
}

#[test]
fn words_are_found_and_replaced() {
    let content = (0..60).map(|i| p(&format!("Line {i}: the Ferry left, the ferrymen stayed."))).collect();
    let (mut rt, ..) = start_all(d(content));
    select(&mut rt, "Ferry");
    press(&mut rt, "Mod+F");
    assert!(words(&rt).contains("1 of 120"), "{}", words(&rt));
    click(&mut rt, "find-W");
    assert!(words(&rt).contains("1 of 60"));
    press(&mut rt, "Shift+Enter");
    assert!(words(&rt).contains("60 of 60"));
    let caret = part(&rt).caret().unwrap();
    let there = part(&rt).where_is(selection(&rt).from(part(&rt).state().doc())).unwrap();
    assert!(caret.y > 2000.0 && there[1] > 0.0 && there[1] < 700.0, "the last one is in sight: {there:?}");
    click(&mut rt, "find-replace");
    let with = keys(&rt).into_iter().find(|key| key.ends_with("-find-with")).unwrap();
    click(&mut rt, &with);
    write(&mut rt, "boat");
    press(&mut rt, "Enter");
    assert!(doc(&rt).ends_with(r#"paragraph("Line 59: the boat left, the ferrymen stayed."))"#));
    click(&mut rt, "replace-all");
    assert!(words(&rt).contains("Replaced 59 matches.") && words(&rt).contains("None"));
    assert_eq!(doc(&rt).matches("boat").count(), 60);
    press(&mut rt, "Escape");
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt).matches("boat").count(), 1);
}

#[test]
fn a_link_shows_where_it_leads() {
    let link = |text: &str, href: &str| marked(text, "link", json!({ "href": href }));
    let (mut rt, ..) = start_all(d(vec![line(vec![
        words_of("Ask "),
        link("Inês", "note:ines"),
        words_of(" or "),
        link("them", "https://a.example/b"),
    ])]));
    let [x, y, _, h] = part(&rt).where_is(7).unwrap();
    rt.pointer_move(x, y + h / 2.0);
    wait(&mut rt, 0.2);
    assert!(!words(&rt).contains("She came by sea."));
    wait(&mut rt, 0.4);
    assert!(words(&rt).contains("She came by sea. Nobody knew why."), "{}", words(&rt));
    click(&mut rt, "peek-go");
    assert_eq!(rt.state.the::<Led>().0, [("ines".to_owned(), false)]);
    assert!(gone(&mut rt, "peek-go"));
    let [x, y, _, h] = part(&rt).where_is(15).unwrap();
    rt.pointer_move(x, y + h / 2.0);
    wait(&mut rt, 0.6);
    assert!(words(&rt).contains("https://a.example/b"));
    rt.pointer_move(20.0, 600.0);
    wait(&mut rt, 0.3);
    assert!(gone(&mut rt, "peek-go"));
}

#[test]
fn the_other_button_opens_a_menu() {
    let (mut rt, _, board) = start_all(d(vec![p("The ferry left without her.")]));
    end(&mut rt);
    write(&mut rt, "!");
    select(&mut rt, "ferry");
    let [x, y, _, h] = part(&rt).where_is(7).unwrap();
    rt.secondary_down(x, y + h / 2.0);
    rt.secondary_up(x, y + h / 2.0);
    settle(&mut rt);
    let labels: Vec<String> = rt.state.menu.as_ref().unwrap().labels().into_iter().map(str::to_owned).collect();
    assert_eq!(labels, ["Undo", "Redo", "Cut", "Copy", "Paste", "Paste as plain text", "Select all"]);
    // What was selected still is.
    click(&mut rt, "menu-3");
    assert_eq!(board.content().unwrap().text(), "ferry");
    assert_eq!(doc(&rt), r#"doc(paragraph("The  left without her.!"))"#);
}

#[test]
fn an_input_method_writes_into_the_text() {
    let (mut rt, ..) = start_all(d(vec![p("A")]));
    end(&mut rt);
    for step in ["k", "か", "かn", "かな"] {
        rt.ime(Ime::Preedit(step.into(), Some((step.len(), step.len())), Vec::new()));
        settle(&mut rt);
    }
    assert_eq!(doc(&rt), r#"doc(paragraph("Aかな"))"#);
    rt.ime(Ime::Preedit("仮名".into(), Some((0, 6)), Vec::new()));
    settle(&mut rt);
    rt.ime(Ime::Commit("仮名".into()));
    settle(&mut rt);
    assert_eq!(doc(&rt), r#"doc(paragraph("A仮名"))"#);
    write(&mut rt, "b");
    // A word is one step, not one for every letter.
    press(&mut rt, "Mod+Z");
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt), r#"doc(paragraph("A"))"#);
    // Given up, nothing of it stays.
    rt.ime(Ime::Preedit("か".into(), None, Vec::new()));
    settle(&mut rt);
    rt.ime(Ime::Preedit(String::new(), None, Vec::new()));
    settle(&mut rt);
    assert_eq!(doc(&rt), r#"doc(paragraph("A"))"#);
}

#[test]
fn a_long_text_is_set_little_by_little() {
    let long = "The ferry left without her. She stood on the pier until the lamps along the far shore had gone out. "
        .repeat(6);
    let content = (0..400).map(|i| p(&format!("{i}. {long}"))).collect();
    let (mut rt, ..) = start_all(d(content));
    let first = rt.elements().len();
    assert!(first < 200, "only what is in sight is drawn: {first}");
    end(&mut rt);
    let [_, y, _, h] = caret(&rt);
    assert!(y > 0.0 && y + h < 690.0, "the end is in sight: {y}");
    write(&mut rt, "End.");
    assert!(doc(&rt).ends_with(r#"gone out. End."))"#));
    wait(&mut rt, 1.0);
    let [_, after, ..] = caret(&rt);
    assert!((after - y).abs() < 1.0, "it stays there while the rest is set: {y} {after}");
}

fn drag(rt: &mut Rt, from: (f32, f32), to: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(from.0, from.1);
    rt.frame(1.0 / 60.0);
    for step in 1..=4 {
        let by = step as f32 / 4.0;
        rt.pointer_move(from.0 + (to.0 - from.0) * by, from.1 + (to.1 - from.1) * by);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(to.0, to.1);
    settle(rt);
}

/// The middle of the letter that begins at a place.
fn on(rt: &Rt, pos: usize) -> (f32, f32) {
    let [x, y, w, h] = part(rt).where_is(pos).unwrap();
    (x + w / 2.0, y + h / 2.0)
}

#[test]
fn columns_are_made_wider_with_the_pointer() {
    let cell = |text: &str| json!({ "type": "tableCell", "content": [p(text)] });
    let row = |a: &str, b: &str| json!({ "type": "tableRow", "content": [cell(a), cell(b)] });
    let (mut rt, ..) =
        start_all(d(vec![p(""), json!({ "type": "table", "content": [row("aaaa", "b"), row("c", "d")] }), p("")]));
    let before = part(&rt).read();
    let widths = |rt: &Rt| part(rt).read()["content"][1]["content"][0]["content"][0]["attrs"]["colwidth"].clone();
    assert_eq!(widths(&rt), Value::Null);
    // The second column begins where its first letter is, less the space in the cell.
    let doc = part(&rt).state().doc().clone();
    let mut second = 0;
    doc.descendants(&mut |node, pos, _| {
        if node.text() == Some("b") {
            second = pos;
        }
        true
    });
    let (x, y) = on(&rt, second);
    let border = x - 11.0;
    drag(&mut rt, (border, y), (border + 40.0, y));
    let wide = widths(&rt)[0].as_f64().expect("the column has a width of its own");
    let (after, _) = on(&rt, second);
    assert!((after - x - 40.0).abs() < 2.0, "the second column is 40 further to the right: {x} {after}, {wide}");
    press(&mut rt, "Mod+Z");
    assert_eq!(part(&rt).read(), before);
}

#[test]
fn selected_words_are_moved_with_the_pointer() {
    let (mut rt, ..) = start_all(d(vec![p("The old ferry left."), p("She stood there.")]));
    select(&mut rt, "old ");
    let (from, to) = (on(&rt, 7), on(&rt, 26));
    drag(&mut rt, from, to);
    assert_eq!(doc(&rt), r#"doc(paragraph("The ferry left."), paragraph("She old stood there."))"#);
    // They are still selected, and it is one step.
    assert_eq!(selection(&rt), Selection::Text { anchor: 22, head: 26 });
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt), r#"doc(paragraph("The old ferry left."), paragraph("She stood there."))"#);
    // A press on what is selected puts the caret there.
    select(&mut rt, "old ");
    let (x, y) = on(&rt, 7);
    tap(&mut rt, x, y);
    assert_eq!(selection(&rt), Selection::caret(7));
}

thread_local! {
    /// Whether the pointer is outside, and what the system was given there.
    static AWAY: Cell<bool> = const { Cell::new(false) };
    static CARRIED: RefCell<Vec<Words>> = const { RefCell::new(Vec::new()) };
}

/// Lets something from another program go over the page.
fn let_go(rt: &mut Rt, words: &str, html: Option<&str>, at: (f32, f32)) {
    rt.drag_text(Some((at.0 - 30.0, at.1)));
    rt.frame(1.0 / 60.0);
    rt.drag_files_to(Some(at));
    rt.frame(1.0 / 60.0);
    outside::note(html.map(str::to_owned));
    rt.drop_text(words, Some(at));
    settle(rt);
}

#[test]
fn selected_words_can_leave_the_window_and_come_back() {
    let text = line(vec![words_of("The "), marked("old ", "bold", json!({})), words_of("ferry left.")]);
    let (mut rt, ..) = start_all(d(vec![text, p("She stood there.")]));
    let carry = Rc::new(|words| CARRIED.with_borrow_mut(|all| all.push(words)));
    rt.state.set(Outside { is_there: || AWAY.get(), carry });
    let before = doc(&rt);
    select(&mut rt, "old ");
    settle(&mut rt);
    assert!(find(&rt, "-format").is_some());
    let (from, to) = (on(&rt, 7), on(&rt, 26));
    let hold = |rt: &mut Rt| {
        rt.pointer_move(from.0, from.1);
        rt.frame(1.0);
        rt.pointer_down(from.0, from.1);
        for x in [10.0, 20.0, 30.0] {
            rt.pointer_move(from.0 + x, from.1);
            rt.frame(1.0 / 60.0);
        }
    };
    hold(&mut rt);
    assert!(CARRIED.take().is_empty(), "inside the window it stays with the page");
    assert!(gone(&mut rt, "-format"), "nothing is in the way");
    AWAY.set(true);
    rt.pointer_move(from.0 + 40.0, from.1);
    rt.frame(1.0 / 60.0);
    let carried = CARRIED.take();
    assert_eq!(carried.len(), 1);
    assert_eq!(carried[0].text, "old ");
    assert!(carried[0].html.contains("<strong>old </strong>"), "{}", carried[0].html);
    // The system has it now. What the pointer does meanwhile is no matter of the page.
    rt.pointer_move(to.0, to.1);
    rt.pointer_up(to.0, to.1);
    settle(&mut rt);
    assert_eq!((doc(&rt), CARRIED.take().len()), (before, 0));
    AWAY.set(false);

    assert_eq!(selection(&rt), Selection::Text { anchor: 5, head: 9 });

    // It comes back to its page and is moved, as if it had never left.
    let_go(&mut rt, "old ", Some(&carried[0].html), to);
    assert_eq!(doc(&rt), r#"doc(paragraph("The ferry left."), paragraph("She ", "old ", "stood there."))"#);
    assert_eq!(selection(&rt), Selection::Text { anchor: 22, head: 26 });
    // A second time it is a piece like any other, with its formatting.
    let to = on(&rt, 5);
    let_go(&mut rt, "old ", Some(&carried[0].html), to);
    assert_eq!(doc(&rt), r#"doc(paragraph("The ", "old ", "ferry left."), paragraph("She ", "old ", "stood there."))"#);
    // Everything can go as well, and it doesn't leave the text.
    let before = doc(&rt);
    press(&mut rt, "Mod+A");
    AWAY.set(true);
    hold(&mut rt);
    rt.pointer_up(from.0 + 30.0, from.1);
    settle(&mut rt);
    let carried = CARRIED.take();
    assert_eq!((carried.len(), &carried[0].text[..]), (1, "The old ferry left.\n\nShe old stood there."));
    assert_eq!(doc(&rt), before);
}

#[test]
fn a_picture_without_words_stays_in_the_window() {
    let picture = json!({ "type": "figure", "attrs": { "file": "here", "media": "image", "width": 300, "height": 200, "size": "small" } });
    let (mut rt, ..) = start_all(d(vec![p("One"), picture, p("Two")]));
    let carry = Rc::new(|words| CARRIED.with_borrow_mut(|all| all.push(words)));
    rt.state.set(Outside { is_there: || true, carry });
    let is_media = |key: &str| key.starts_with("media-");
    let media = rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(is_media)).unwrap().rect;
    let to = on(&rt, 1);
    drag(&mut rt, (media[0] + 60.0, media[1] + 60.0), to);
    assert!(CARRIED.take().is_empty(), "other programs couldn't do anything with it");
    assert!(doc(&rt).starts_with("doc(figure()"), "{}", doc(&rt));
}

#[test]
fn words_can_be_dragged_out_of_a_page_that_is_only_read() {
    let mut own = setting();
    own.readonly = true;
    let (mut rt, ..) = start_all_with(d(vec![p("The old ferry left.")]), own);
    let carry = Rc::new(|words| CARRIED.with_borrow_mut(|all| all.push(words)));
    rt.state.set(Outside { is_there: || AWAY.get(), carry });
    let (from, to) = (on(&rt, 5), on(&rt, 14));
    drag(&mut rt, from, to);
    assert_eq!(selection(&rt), Selection::Text { anchor: 5, head: 14 });
    // Inside the window nothing comes of it, and a press alone takes the selection back.
    let (from, to) = (on(&rt, 8), on(&rt, 2));
    drag(&mut rt, from, to);
    assert_eq!(doc(&rt), r#"doc(paragraph("The old ferry left."))"#);
    AWAY.set(true);
    let (x, y) = on(&rt, 8);
    wait(&mut rt, 1.0);
    drag(&mut rt, (x, y), (x + 80.0, y));
    AWAY.set(false);
    assert_eq!(CARRIED.take()[0].text, "old ferry");
    wait(&mut rt, 1.0);
    tap(&mut rt, x, y);
    assert_eq!(selection(&rt), Selection::caret(8));
}

#[test]
fn words_that_are_dragged_in_keep_their_formatting() {
    let (mut rt, shelf, _) = start_all(d(vec![p("The ferry left."), p("She stood there.")]));
    let html = r#"<p>, an <b>old</b> <a href="https://a.example/x">boat</a></p>"#;
    let to = on(&rt, 15);
    let_go(&mut rt, ", an old boat", Some(html), to);
    assert_eq!(
        doc(&rt),
        r#"doc(paragraph("The ferry left, an ", "old", " ", "boat", "."), paragraph("She stood there."))"#
    );
    assert_eq!(selection(&rt), Selection::Text { anchor: 15, head: 28 }, "they are selected");
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt), r#"doc(paragraph("The ferry left."), paragraph("She stood there."))"#);
    // Several paragraphs, with a picture that has to be fetched.
    let html = r#"<h2>Boats</h2><img src="https://a.example/boat.png"><p>Punts</p>"#;
    let to = on(&rt, 18);
    let_go(&mut rt, "Boats Punts", Some(html), to);
    assert!(doc(&rt).contains("figure()") && doc(&rt).contains("Punts"), "{}", doc(&rt));
    assert_eq!(shelf.asked.lock().unwrap().iter().filter(|(command, _)| command == "file.fetch").count(), 1);
    press(&mut rt, "Mod+Z");
    // Without formatting, the signs of Markdown are seen.
    let to = on(&rt, 5);
    let_go(&mut rt, "very *old* ", None, to);
    assert_eq!(doc(&rt), r#"doc(paragraph("The very ", "old", " ferry left."), paragraph("She stood there."))"#);
}

#[test]
fn a_page_goes_on_while_something_is_held_at_its_edge() {
    let content: Vec<Value> = (0..120).map(|i| p(&format!("Line number {i} of them."))).collect();
    let (mut rt, ..) = start_all(d(content));
    let top = |rt: &Rt| part(rt).where_is(1).map_or(-9999.0, |[_, y, ..]| y);
    let before = top(&rt);
    select(&mut rt, "Line number 0 ");
    let from = on(&rt, 4);
    rt.pointer_move(from.0, from.1);
    rt.frame(1.0);
    rt.pointer_down(from.0, from.1);
    for y in [200.0, 400.0, 690.0] {
        rt.pointer_move(from.0, y);
        rt.frame(1.0 / 60.0);
    }
    wait(&mut rt, 1.5);
    assert!(top(&rt) < before - 400.0, "the page has moved on: {before} {}", top(&rt));
    // In the middle it stays.
    rt.pointer_move(from.0, 350.0);
    wait(&mut rt, 0.3);
    let there = top(&rt);
    wait(&mut rt, 0.5);
    assert_eq!(top(&rt), there);
    rt.pointer_up(from.0, 350.0);
    settle(&mut rt);
    let moved = doc(&rt);
    let place = moved.find("Line number 0 ").unwrap();
    assert!(place > moved.find("Line number 20 ").unwrap(), "{place}");
    // The same for something from outside, back to the top.
    rt.drag_text(Some((400.0, 300.0)));
    rt.frame(1.0 / 60.0);
    rt.drag_files_to(Some((400.0, 4.0)));
    wait(&mut rt, 3.0);
    assert!(top(&rt) > before - 30.0, "{before} {}", top(&rt));
    rt.drag_files_leave();
    settle(&mut rt);
}

#[test]
fn a_picture_is_moved_between_two_paragraphs() {
    let picture = json!({ "type": "figure", "attrs": { "file": "here", "media": "image", "width": 300, "height": 200, "size": "small" } });
    let (mut rt, ..) = start_all(d(vec![p("One"), p("Two"), picture]));
    let media =
        rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(|key| key.starts_with("media-"))).unwrap().rect;
    let (from, to) = ((media[0] + 60.0, media[1] + 60.0), on(&rt, 7));
    drag(&mut rt, from, to);
    assert_eq!(doc(&rt), r#"doc(paragraph("One"), figure(), paragraph("Two"), paragraph())"#);
    assert_eq!(selection(&rt), Selection::Node(5));
    // A press only selects it, and says where its caption goes.
    assert!(words(&rt).contains("Caption"));
    press(&mut rt, "Backspace");
    assert_eq!(doc(&rt), r#"doc(paragraph("One"), paragraph("Two"), paragraph())"#);
}

#[test]
fn a_line_is_begun_where_there_is_none() {
    let table = json!({ "type": "table", "content": [{ "type": "tableRow", "content": [{ "type": "tableCell", "content": [p("a")] }] }] });
    let (mut rt, ..) = start_all(d(vec![table.clone(), table, p("b")]));
    let (x, y) = on(&rt, 4);
    tap(&mut rt, x, y);
    press(&mut rt, "ArrowUp");
    assert!(matches!(selection(&rt), Selection::Gap(0)), "{:?}", selection(&rt));
    write(&mut rt, "First");
    assert!(doc(&rt).starts_with(r#"doc(paragraph("First"), table("#), "{}", doc(&rt));
}

#[test]
fn the_line_being_written_keeps_its_height() {
    let content: Vec<Value> = (0..60).map(|i| p(&format!("Line {i}"))).collect();
    let mut own = setting();
    own.typewriter = true;
    let mut rt = start_with(d(content), own);
    let (x, y) = on(&rt, 1);
    tap(&mut rt, x, y);
    for _ in 0..30 {
        press(&mut rt, "ArrowDown");
    }
    let middle = |rt: &Rt| caret(rt)[1] + caret(rt)[3] / 2.0;
    assert!((middle(&rt) - 0.42 * 700.0).abs() < 2.0, "{}", middle(&rt));
    press(&mut rt, "End");
    press(&mut rt, "Enter");
    write(&mut rt, "More");
    assert!((middle(&rt) - 0.42 * 700.0).abs() < 2.0, "{}", middle(&rt));
    // Under the pointer the text stays where it is.
    tap(&mut rt, 300.0, 500.0);
    assert!((middle(&rt) - 500.0).abs() < 30.0, "{}", middle(&rt));
}

#[test]
fn a_page_that_can_not_be_edited_is_read() {
    let link = marked("Inês", "link", json!({ "href": "note:ines" }));
    let (mut rt, _, board) = start_all(d(vec![line(vec![words_of("Ask "), link]), p("Two")]));
    let mut own = setting();
    own.readonly = true;
    let id = rt.state.the::<Shown>().0;
    rt.update(move |w, _| w.get_mut(id).unwrap().set(own));
    settle(&mut rt);
    let before = doc(&rt);
    let (x, y) = on(&rt, 14);
    tap(&mut rt, x, y);
    write(&mut rt, "x");
    press(&mut rt, "Enter");
    press(&mut rt, "Backspace");
    assert_eq!(doc(&rt), before);
    let (from, to) = (on(&rt, 1), on(&rt, 4));
    drag(&mut rt, from, to);
    assert!(find(&rt, "-format").is_none());
    press(&mut rt, "Mod+C");
    assert_eq!(board.content().unwrap().text(), "Ask");
    let (x, y) = on(&rt, 7);
    tap(&mut rt, x, y);
    assert_eq!(rt.state.the::<Led>().0, [("ines".to_owned(), false)]);
    assert_eq!(part(&rt).edits(), 0);
}

#[test]
fn a_part_of_a_longer_page_goes_on_with_it() {
    let note = json!({ "type": "footnote", "attrs": { "text": "a" } });
    let blocks = vec![
        json!({ "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Dawn" }] }),
        json!({ "type": "paragraph", "content": [{ "type": "text", "text": "Rain" }, note] }),
        p("Salt."),
    ];
    let mut own = setting();
    own.readonly = true;
    let alone = start_with(d(blocks.clone()), own.clone());
    own.part = Some(Part { first_note: 7, deeper: 2 });
    let mut rt = start_with(d(blocks), own);
    assert!(words(&rt).contains("Rain7") && words(&alone).contains("Rain1"));
    // Nothing is left free below it, and its heading is smaller.
    let key = part(&rt).key();
    let [.., high] = place(&rt, &key).unwrap();
    assert!((high - part(&rt).height()).abs() < 0.1);
    assert!(high < part(&alone).height());
    // The paragraph that is read aloud is marked where it is.
    let id = rt.state.the::<Shown>().0;
    rt.update(move |w, tx| {
        let text = w.get_mut(id).unwrap();
        text.say(Some(2));
        text.show_said(tx);
    });
    settle(&mut rt);
    let ([_, y, ..], [_, top, ..]) = (place(&rt, "said").unwrap(), place(&rt, &key).unwrap());
    let line = part(&rt).where_is(part(&rt).state().doc().content().size() - 1).unwrap();
    assert!((line[1] - y).abs() < 4.0 && y > top + 40.0, "{line:?} {y}");
}

#[test]
fn a_note_is_shown_in_the_text() {
    let embed = json!({ "type": "noteEmbed", "attrs": { "note": "sheet" } });
    let (mut rt, ..) = start_all(d(vec![p("Above"), embed, p("Below")]));
    #[derive(Default)]
    struct High(f32);
    rt.state.set(High(120.0));
    let mut host = huangnotes_editor::host::host(&rt.state);
    host.show = |w, note, width| rune::el().key(format!("shown-{note}")).size(width, w.the::<High>().0);
    host.height = |w, _, _| w.the::<High>().0;
    rt.state.set(host);
    rt.update(|_, _| {});
    settle(&mut rt);
    let [_, top, width, high] = place(&rt, "shown-sheet").unwrap();
    assert!(high == 120.0 && width > 500.0);
    let (_, below) = on(&rt, 10);
    assert!(below > top + 120.0);
    // It has more to show now.
    rt.update(|w, _| w.the_mut::<High>().0 = 200.0);
    settle(&mut rt);
    let (_, further) = on(&rt, 10);
    assert!((further - below - 80.0).abs() < 1.0, "{below} {further}");
}

#[test]
fn another_device_changes_the_text_meanwhile() {
    let (mut rt, ..) = start_all(d(vec![p("One"), p("Two"), p("Three")]));
    let (x, y) = on(&rt, 8);
    tap(&mut rt, x, y);
    write(&mut rt, "x");
    let edits = part(&rt).edits();
    let id = rt.state.the::<Shown>().0;
    rt.update(move |w, _| w.get_mut(id).unwrap().replace(&d(vec![p("One and a half"), p("Twxo"), p("Three")])));
    settle(&mut rt);
    write(&mut rt, "y");
    assert_eq!(doc(&rt), r#"doc(paragraph("One and a half"), paragraph("Twxyo"), paragraph("Three"))"#);
    assert_eq!(part(&rt).edits(), edits + 1, "what came from elsewhere isn't saved again");
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt), r#"doc(paragraph("One and a half"), paragraph("Two"), paragraph("Three"))"#);
}

/// As the browser engine in Visual Studio Code writes it.
fn web_data(all: &[(&str, &str)]) -> Vec<u8> {
    let mut out = (all.len() as u32).to_le_bytes().to_vec();
    for word in all.iter().flat_map(|(name, value)| [name, value]) {
        let units: Vec<u16> = word.encode_utf16().collect();
        out.extend((units.len() as u32).to_le_bytes());
        out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        out.resize(out.len().next_multiple_of(4), 0);
    }
    [&(out.len() as u32).to_le_bytes()[..], &out].concat()
}

#[test]
fn code_from_an_editor_knows_its_language() {
    let data = [("vscode-editor-data", r#"{"version":1,"isFromEmptySelection":false,"mode":"rust"}"#)];
    let data = [&[("application/x-odd", "ö")][..], &data].concat();
    assert_eq!(clip::language(&web_data(&data)).as_deref(), Some("rust"));
    for cut in 0..web_data(&data).len() {
        assert_eq!(clip::language(&web_data(&data)[..cut]), None, "half of it is no harm: {cut}");
    }
    assert_eq!(clip::language(&[0xFF; 64]), None);

    let (mut rt, _, board) = start_all(d(vec![p("Before"), p("")]));
    end(&mut rt);
    let html = r#"<div style="font-family: Consolas, monospace;white-space: pre;"><div>let a = 1;</div></div>"#;
    let copied = ClipboardContent::new("let a = 1;").with_html(html);
    board.set_content(copied.clone().with_type(clip::WEB_DATA[2], web_data(&data)));
    press(&mut rt, "Mod+V");
    settle(&mut rt);
    let block = |rt: &Rt| part(rt).read()["content"][1].clone();
    assert_eq!(
        (block(&rt)["type"].clone(), block(&rt)["attrs"]["language"].clone()),
        (json!("codeBlock"), json!("rust"))
    );
    // Both came as one.
    press(&mut rt, "Mod+Z");
    assert_eq!(doc(&rt), r#"doc(paragraph("Before"), paragraph())"#);
    // Other programs don't say it.
    board.set_content(copied);
    press(&mut rt, "Mod+V");
    settle(&mut rt);
    assert_eq!(block(&rt)["attrs"]["language"], Value::Null);
}
