//! Somebody who presses anything, anywhere. Whatever that leads to, the document must stay
//! one that can be stored, and the page must look as if it had been set just now.
//!
//! `RUNS=200 STEPS=300 SEED=1 cargo test -p huangnotes-editor --test random`

mod common;

use common::*;
use huangnotes_base::look::Measure;
use huangnotes_base::testing::{press, settle};
use huangnotes_editor::model::Node;
use huangnotes_editor::select::Selection;
use rune::{ClipboardContent, Ime, Key, KeyEvent, Mods};
use serde_json::{Value, json};

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.roll() % n as u64) as usize
    }
    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
    fn place(&mut self) -> (f32, f32) {
        (self.below(900) as f32, self.below(700) as f32)
    }
}

const LONG: &str = "The ferry left without her. She stood on the pier until the lamps along the far shore had gone out one by one, and only then did she notice that her hands had stopped shaking.";
/// As long as paragraphs of a novel are, with letters of up to three bytes.
const LONGER: &str = "“Cơn mưa đã tạnh,” bà nói — ‘khi họ đến bến cảng’… Không ai trên cầu tàu còn nhớ vì sao những chiếc thuyền vẫn bị buộc lại, và cũng chẳng ai hỏi. Người đàn ông già ngồi trên bậc đá, nhìn ra ngọn hải đăng đã tắt từ mùa đông năm trước, rồi chậm rãi kể rằng đêm ấy sóng cao đến nỗi nước tràn vào tận sân nhà thờ. Những đứa trẻ đứng quanh ông im lặng; chúng đã nghe câu chuyện này nhiều lần, nhưng lần nào ông cũng kể thêm một điều mà trước đó chưa từng nhắc đến.";

fn beginning(dice: &mut Dice) -> Value {
    let cell = |text: &str| json!({ "type": "tableCell", "content": [p(text)] });
    let item = |text: &str| json!({ "type": "listItem", "content": [p(text)] });
    let task = |text: &str| json!({ "type": "taskItem", "attrs": { "checked": false }, "content": [p(text)] });
    let float = dice.of(&["none", "left", "right"]);
    let all = [
        p(LONG),
        p("Đêm ấy trời đổ mưa. 東京は雨。"),
        p(LONGER),
        json!({ "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "A heading" }] }),
        json!({ "type": "bulletList", "content": [item("Salt"), item(LONG)] }),
        json!({ "type": "taskList", "content": [task("One"), task("Two")] }),
        json!({ "type": "blockquote", "content": [p(LONGER), p("Short")] }),
        json!({ "type": "table", "content": [
            { "type": "tableRow", "content": [cell("a"), cell("b")] },
            { "type": "tableRow", "content": [cell(LONG), cell("")] }
        ] }),
        json!({ "type": "figure", "attrs": { "file": "x", "width": 300, "height": 200, "float": float }, "content": [{ "type": "text", "text": "Beside" }] }),
        p(LONG),
        json!({ "type": "horizontalRule" }),
        json!({ "type": "codeBlock", "content": [{ "type": "text", "text": "fn main() {\n    x();\n}" }] }),
        json!({ "type": "paragraph", "content": [
            { "type": "text", "text": "With " }, { "type": "footnote", "attrs": { "text": "a note" } },
            { "type": "text", "text": " and marks", "marks": [{ "type": "bold" }, { "type": "highlight", "attrs": { "color": "2" } }] }
        ] }),
    ];
    let count = 1 + dice.below(8);
    d((0..count).map(|_| all[dice.below(all.len())].clone()).collect())
}

const KEYS: &[&str] = &[
    "Enter",
    "Shift+Enter",
    "Backspace",
    "Delete",
    "Mod+Backspace",
    "Mod+Delete",
    "Tab",
    "Shift+Tab",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "Shift+ArrowLeft",
    "Shift+ArrowRight",
    "Shift+ArrowUp",
    "Shift+ArrowDown",
    "Mod+ArrowLeft",
    "Mod+Shift+ArrowRight",
    "Home",
    "End",
    "Shift+Home",
    "Shift+End",
    "Mod+Home",
    "Mod+End",
    "PageUp",
    "PageDown",
    "Mod+Z",
    "Mod+Z",
    "Mod+Y",
    "Mod+B",
    "Mod+I",
    "Mod+U",
    "Mod+E",
    "Mod+Shift+S",
    "Mod+Shift+H",
    "Mod+Shift+8",
    "Mod+Shift+7",
    "Mod+Shift+9",
    "Mod+Shift+B",
    "Mod+Shift+E",
    "Mod+Alt+1",
    "Mod+Alt+0",
    "Mod+Alt+C",
    "Mod+A",
    "Mod+C",
    "Mod+X",
    "Mod+V",
    "Mod+Shift+V",
    "Mod+Alt+M",
    "Escape",
    "Mod+F",
];

const WORDS: &[&str] = &[
    "a",
    "é",
    "ế",
    "漢",
    " ",
    " ",
    "-",
    "--",
    "* ",
    "**b** ",
    "`c` ",
    "# ",
    "> ",
    "1. ",
    "[ ] ",
    "```",
    "---",
    "\"",
    "'",
    "/",
    "/ta",
    "@",
    "@in",
    "https://a.example/b ",
    "==m==",
    "word ",
    "tương ",
    "👩‍👧 ",
    "\u{301}",
];

fn paste(dice: &mut Dice) -> ClipboardContent {
    match dice.below(5) {
        0 => ClipboardContent::new("plain\n\nlines and *signs*"),
        1 => ClipboardContent::new("# Title\n\n- one\n- two\n"),
        2 => ClipboardContent::new("x").with_html("<p>One</p><ul><li>two<ul><li>three</li></ul></li></ul>"),
        3 => ClipboardContent::new("x").with_html("<table><tr><td>1</td><td>2</td><td>3</td></tr></table>"),
        _ => ClipboardContent::new("https://c.example"),
    }
}

/// Somebody else changes a paragraph, adds one, or takes one away.
fn elsewhere(dice: &mut Dice, content: &Value) -> Value {
    let mut content = content.clone();
    let blocks = content["content"].as_array_mut().unwrap();
    let at = dice.below(blocks.len());
    match dice.below(3) {
        0 => blocks.insert(at, p("From elsewhere")),
        1 if blocks.len() > 1 => drop(blocks.remove(at)),
        _ => blocks[at] = p("Changed elsewhere"),
    }
    content
}

fn do_something(rt: &mut Rt, dice: &mut Dice) -> String {
    match dice.below(100) {
        0..38 => {
            let key = dice.of(KEYS);
            press(rt, key);
            key.into()
        }
        38..72 => {
            let words = dice.of(WORDS);
            for letter in words.chars() {
                rt.key(KeyEvent { key: Key::Text(letter.into()), mods: Mods::default() });
            }
            settle(rt);
            format!("{words:?}")
        }
        72..80 => {
            let (x, y) = dice.place();
            for _ in 0..1 + dice.below(3) {
                tap(rt, x, y);
            }
            format!("press at {x} {y}")
        }
        80..86 => {
            let (from, to) = (dice.place(), dice.place());
            rt.pointer_move(from.0, from.1);
            rt.pointer_down(from.0, from.1);
            rt.frame(1.0 / 60.0);
            rt.pointer_move(to.0, to.1);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(to.0, to.1);
            settle(rt);
            format!("drag from {from:?} to {to:?}")
        }
        86..90 => {
            rt.paste_content(paste(dice));
            settle(rt);
            "paste".into()
        }
        90..93 => {
            for word in ["か", "かな", "仮名"] {
                rt.ime(Ime::Preedit(word.into(), None, Vec::new()));
                settle(rt);
            }
            if dice.below(2) == 0 {
                rt.ime(Ime::Commit("仮名".into()));
            } else {
                rt.ime(Ime::Preedit(String::new(), None, Vec::new()));
            }
            settle(rt);
            "an input method".into()
        }
        93..96 => {
            let content = elsewhere(dice, &part(rt).read());
            let id = rt.state.the::<Shown>().0;
            rt.update(move |w, _| w.get_mut(id).unwrap().replace(&content));
            settle(rt);
            "a change from elsewhere".into()
        }
        96..98 => {
            rt.wheel(400.0, 300.0, dice.of(&[-300.0, 300.0]));
            for _ in 0..20 {
                rt.frame(1.0 / 60.0);
            }
            "wheel".into()
        }
        _ => {
            // Whatever floats above the text.
            let some = [
                "bold",
                "italic",
                "add-row",
                "add-column",
                "menu-1",
                "menu-3",
                "picture-out",
                "margin-remove",
                "find-next",
            ];
            let some = dice.of(&some);
            if rt.find(some).is_some() {
                rt.click(some);
                settle(rt);
            }
            some.into()
        }
    }
}

fn check(rt: &Rt) {
    let text = part(rt);
    let doc = text.state().doc();
    let mut valid = doc.is_valid();
    doc.descendants(&mut |node, _, _| {
        valid &= node.is_valid();
        true
    });
    assert!(valid, "not a document: {doc:?}");
    assert_eq!(&Node::read(&text.read()).expect("it can be read again"), doc);
    let size = doc.content().size();
    let (anchor, head) = text.state().selection().ends(doc);
    assert!(anchor <= size && head <= size);
    if let Selection::Text { anchor, head } = text.state().selection() {
        for pos in [anchor, head] {
            assert!(doc.resolve(*pos).parent().kind().is_textblock(), "the caret is in a text");
        }
    }
}

/// The page as it is, and as it would be if it were set from the beginning.
fn compare(rt: &Rt) {
    let text = part(rt);
    let mut own = setting();
    own.look = text.setting().look.clone();
    let fresh = start_with(text.read(), own);
    let (a, b) = (text.height(), part(&fresh).height());
    assert!((a - b).abs() < 0.5, "the page is {a} high instead of {b}: {}", doc(rt));
    let size = text.state().doc().content().size();
    let mut places = Vec::new();
    text.state().doc().descendants(&mut |node, pos, _| {
        let edges = node.text().unwrap_or_default().char_indices().map(|(i, _)| pos + i);
        places.extend(edges.step_by(1 + size / 60));
        true
    });
    for pos in places {
        let found = |rt: &Rt| {
            let [_, top, ..] = common::place(rt, &part(rt).key()).expect("the page is there");
            part(rt).where_is(pos).map(|[x, y, ..]| (x, y - top))
        };
        if let (Some(a), Some(b)) = (found(rt), found(&fresh)) {
            assert!(
                (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() < 0.6,
                "{pos} is at {a:?} instead of {b:?}: {}",
                doc(rt)
            );
        }
    }
}

#[test]
fn nothing_breaks_the_page() {
    let number = |name: &str, usual: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (runs, steps, seed) = (number("RUNS", 12), number("STEPS", 60), number("SEED", 1));
    for run in seed..seed + runs {
        let mut dice = Dice(run.wrapping_mul(0x1234_5678_9abc));
        let mut own = setting();
        if run % 2 == 0 {
            // Words are divided on a page like this.
            (own.look.justify, own.look.measure) = (true, Measure::Characters(36.0));
        }
        let (mut rt, ..) = start_all_with(beginning(&mut dice), own);
        tap(&mut rt, 300.0, 10.0);
        let mut done = Vec::new();
        for _ in 0..steps {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                done.push(do_something(&mut rt, &mut dice));
                check(&rt);
            }));
            if let Err(error) = result {
                println!("run {run}: {}", done.join(", "));
                std::panic::resume_unwind(error);
            }
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| compare(&rt)));
        if let Err(error) = result {
            println!("run {run}: {}", done.join(", "));
            std::panic::resume_unwind(error);
        }
    }
}
