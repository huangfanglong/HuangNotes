//! A text with everything that can be in one:
//! `cargo run -p huangnotes-editor --example page -- --scene dark --snap page.png`
use huangnotes_base::face::Face;
use huangnotes_base::look::{Look, Measure, Paragraphs};
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::ui::overlays;
use huangnotes_base::{Id, Window, tasks, testing, window, with};
use huangnotes_editor::page::{self, Text, plain_setting};
use huangnotes_editor::select::Selection;
use rune::{Cx, El, ScrollSpec, Tx, col, el};
use serde_json::{Value, json};

#[path = "../tests/common/mod.rs"]
mod common;

struct Shown(Id<Text>);

fn root(w: &Window, cx: &mut Cx<Window>) -> El {
    let (width, height) = cx.window_size();
    let id = w.the::<Shown>().0;
    let page = page::view(id, w, cx, width, "scroller");
    let scroller =
        col().key("scroller").size(width, height).scroll(ScrollSpec::default()).child(el().h(40.0)).child(page);
    let find = page::find_bar(id, w).map(|bar| bar.pin(None, Some(8.0), Some(24.0), None));
    el().size(width, height).fill(w.theme.page).child(scroller).children(find).children(overlays(w))
}

fn look() -> Look {
    Look {
        face: Face::default(),
        size: 19.0,
        leading: 1.7,
        measure: Measure::Characters(66.0),
        paragraphs: Paragraphs::Space,
        justify: false,
        spelling: false,
    }
}

fn words(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}
fn marked(text: &str, marks: Value) -> Value {
    json!({ "type": "text", "text": text, "marks": marks })
}
fn p(content: Vec<Value>) -> Value {
    json!({ "type": "paragraph", "content": content })
}
const LONG: &str = "The ferry left without her. She stood on the pier until the lamps along the far shore had gone out one by one, and only then did she notice that her hands had stopped shaking.";

fn parts() -> Value {
    let item = |text: &str| json!({ "type": "listItem", "content": [p(vec![words(text)])] });
    let task = |text: &str, done: bool| json!({ "type": "taskItem", "attrs": { "checked": done }, "content": [p(vec![words(text)])] });
    let cell = |kind: &str, text: &str| json!({ "type": kind, "content": [p(vec![words(text)])] });
    json!({ "type": "doc", "content": [
        { "type": "heading", "attrs": { "level": 1 }, "content": [words("The crossing")] },
        p(vec![words(LONG)]),
        p(vec![
            words("Then "), marked("bold", json!([{ "type": "bold" }])), words(", "), marked("italic", json!([{ "type": "italic" }])), words(", "),
            marked("both", json!([{ "type": "bold" }, { "type": "italic" }])), words(", "), marked("underlined", json!([{ "type": "underline" }])), words(", "),
            marked("struck", json!([{ "type": "strike" }])), words(", "), marked("let x = 1", json!([{ "type": "code" }])), words(", a "),
            marked("link", json!([{ "type": "link", "attrs": { "href": "https://a.example" } }])), words(" and "),
            marked("another note", json!([{ "type": "link", "attrs": { "href": "note:ines" } }])), words(", H"), marked("2", json!([{ "type": "subscript" }])), words("O, x"),
            marked("2", json!([{ "type": "superscript" }])), words(", "),
            marked("green", json!([{ "type": "highlight", "attrs": { "color": "1" } }])), words(" "), marked("blue", json!([{ "type": "highlight", "attrs": { "color": "2" } }])), words(" "),
            marked("rose", json!([{ "type": "highlight", "attrs": { "color": "3" } }])), words(" "), marked("sand", json!([{ "type": "highlight", "attrs": { "color": "4" } }])),
            words(", a "), marked("remark on some words", json!([{ "type": "comment", "attrs": { "id": "a", "text": "x", "at": 1 } }])), words(" and a footnote"),
            json!({ "type": "footnote", "attrs": { "text": "Here it is." } }), words(". Đêm ấy trời đổ mưa. "), marked("東京", json!([{ "type": "ruby", "attrs": { "rt": "とうきょう" } }])), words("は雨。")
        ]),
        { "type": "horizontalRule" },
        { "type": "blockquote", "content": [p(vec![words("“You could have written,” he said. "), words(LONG)]), p(vec![words("“I did.”")])] },
        { "type": "bulletList", "content": [item("Salt"), item("Rope, about four yards of it, and something to cut it with that isn’t the bread knife"), { "type": "listItem", "content": [p(vec![words("Lamps")]), { "type": "orderedList", "attrs": { "start": 9 }, "content": [item("one"), item("two")] }] }] },
        { "type": "taskList", "content": [task("Find the letter", true), task("Read it", false)] },
        { "type": "codeBlock", "attrs": { "language": "rust" }, "content": [words("// The tide.\nfn main() {\n    let hours = 12.4;\n    println!(\"{hours}\");\n}")] },
        { "type": "table", "content": [
            { "type": "tableRow", "content": [cell("tableHeader", "Day"), cell("tableHeader", "Where"), cell("tableHeader", "Notes")] },
            { "type": "tableRow", "content": [cell("tableCell", "Monday"), cell("tableCell", "Harbour"), cell("tableCell", "She arrives with nothing but the coat and a key that fits no door in the house.")] },
            { "type": "tableRow", "content": [cell("tableCell", "Tuesday"), cell("tableCell", "Moor"), cell("tableCell", "Rain.")] }
        ] },
        { "type": "figure", "attrs": { "file": "missing", "media": "image", "width": 800, "height": 400, "size": "small" }, "content": [words("The pier in winter")] },
        { "type": "figure", "attrs": { "file": "x", "media": "image", "width": 600, "height": 500, "float": "left" }, "content": [words("Beside the text")] },
        p(vec![words(LONG), words(" "), words(LONG)]),
        p(vec![words(LONG)]), p(vec![words(LONG)]),
        { "type": "heading", "attrs": { "level": 2 }, "content": [words("After it")] },
        { "type": "paragraph", "attrs": { "textAlign": "center" }, "content": [words("In the middle")] },
        { "type": "paragraph", "attrs": { "textAlign": "right" }, "content": [words("To the right")] },
        p(vec![])
    ] })
}

fn begin(w: &mut Window, dark: bool, content: &Value, look: Look) {
    huangnotes_base::api::connect(std::sync::Arc::new(common::Shelf::default()));
    w.theme = Theme::new(dark, Accent::Pine);
    let mut setting = plain_setting(look);
    setting.in_book = true;
    let id = w.add(Text::new("a", content, setting));
    w.set(Shown(id));
}

/// Does something with the text once it is shown.
fn then(w: &mut Window, dark: bool, work: impl FnOnce(&mut Text, Id<Text>, &mut Tx) + 'static) {
    begin(w, dark, &parts(), look());
    let id = w.the::<Shown>().0;
    tasks::spawn(async move {
        with(move |w, tx| work(w.get_mut(id).unwrap(), id, tx)).await;
    });
}

/// Files of the disk, named by `PICTURE`, `MOVING`, `VIDEO` and `SOUND`.
fn media() -> Value {
    let figure = |name: &str, kind: &str, size: &str, float: &str| {
        let file = std::env::var(name).unwrap_or_default();
        json!({ "type": "figure", "attrs": { "file": file, "media": kind, "size": size, "float": float }, "content": [words(name)] })
    };
    json!({ "type": "doc", "content": [
        p(vec![words(LONG)]),
        figure("PICTURE", "image", "column", "none"),
        figure("MOVING", "image", "column", "left"),
        p(vec![words(LONG), words(" "), words(LONG)]),
        p(vec![words(LONG)]),
        figure("VIDEO", "video", "small", "none"),
        figure("SOUND", "audio", "column", "none"),
        p(vec![])
    ] })
}

fn novel() -> Value {
    let mut content = vec![json!({ "type": "heading", "attrs": { "level": 1 }, "content": [words("Chapter one")] })];
    content.extend((0..30).map(|_| p(vec![words(LONG), words(" "), words(LONG)])));
    json!({ "type": "doc", "content": content })
}

/// Justified lines, in which words are divided.
fn narrow() -> Value {
    let long = "The understanding between them had disappeared without either of them noticing, and nevertheless \
        the harbourmaster continued entertaining his extraordinary acquaintances until morning—when everybody \
        considered departing. Something had changed: conversation, once effortless, now required preparation.";
    let file = std::env::var("PICTURE").unwrap_or_default();
    json!({ "type": "doc", "content": [
        p(vec![words(long), words(" "), words(LONG)]),
        { "type": "figure", "attrs": { "file": file, "media": "image", "size": "small", "float": "left", "width": 400, "height": 300 } },
        p(vec![words(long)]),
        p(vec![words(LONG), words(" "), words(long)]),
    ] })
}

fn main() {
    let spec = rune::AppSpec {
        scenes: &[
            ("light", |w| begin(w, false, &parts(), look())),
            ("dark", |w| begin(w, true, &parts(), look())),
            ("words", |w| then(w, false, |text, _, tx| text.go_to(Selection::Text { anchor: 20, head: 60 }, tx))),
            ("words-dark", |w| then(w, true, |text, _, tx| text.go_to(Selection::Text { anchor: 20, head: 60 }, tx))),
            ("find", |w| then(w, false, |text, _, tx| text.find(Some("the"), tx))),
            ("find-dark", |w| then(w, true, |text, _, tx| text.find(Some("the"), tx))),
            ("media", |w| begin(w, false, &media(), look())),
            ("media-dark", |w| begin(w, true, &media(), look())),
            ("divided", |w| {
                let measure = Measure::Characters(46.0);
                begin(w, false, &narrow(), Look { paragraphs: Paragraphs::Indent, justify: true, measure, ..look() })
            }),
            ("novel", |w| {
                begin(
                    w,
                    false,
                    &novel(),
                    Look {
                        paragraphs: Paragraphs::Indent,
                        justify: true,
                        face: Face::read(&"garamond".into()).unwrap(),
                        ..look()
                    },
                )
            }),
        ],
        init: || {
            let mut w = Window::new(root);
            begin(&mut w, false, &parts(), look());
            w
        },
        ..testing::spec(root, (960.0, 2900.0))
    };
    window::app(spec).run();
}
