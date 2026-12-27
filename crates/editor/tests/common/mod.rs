//! A page that nobody sees, and a library that only seems to be one.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use huangnotes_base::api::{Core, connect};
use huangnotes_base::face::Face;
use huangnotes_base::look::{Look, Measure, Paragraphs};
use huangnotes_base::tasks::Reply;
use huangnotes_base::testing::{open, settle};
use huangnotes_base::types::{FileInfo, Kind};
use huangnotes_base::ui::overlays;
use huangnotes_base::{CallError, Id, Window};
use huangnotes_editor::host::Host;
use huangnotes_editor::page::{self, Setting, Text, plain_setting};
use huangnotes_editor::select::Selection;
use rune::clipboard::{MemoryClipboard, memory};
use rune::{Cx, El, Runtime, ScrollSpec, col, el};
use serde_json::{Value, json};

pub struct Shown(pub Id<Text>);

pub fn root(w: &Window, cx: &mut Cx<Window>) -> El {
    let (width, height) = cx.window_size();
    let id = w.the::<Shown>().0;
    let page = page::view(id, w, cx, width, "scroller");
    let scroller = col().key("scroller").size(width, height).scroll(ScrollSpec::default()).child(page);
    let find = page::find_bar(id, w).map(|bar| bar.pin(None, Some(8.0), Some(24.0), None));
    el().size(width, height).fill(w.theme.page).child(scroller).children(find).children(overlays(w))
}

pub fn setting() -> Setting {
    let look = Look {
        face: Face::default(),
        size: 19.0,
        leading: 1.7,
        measure: Measure::Characters(66.0),
        paragraphs: Paragraphs::Space,
        justify: false,
        spelling: false,
    };
    plain_setting(look)
}

pub type Rt = Runtime<Window>;

pub fn start(content: Value) -> Rt {
    start_with(content, setting())
}

pub fn start_with(content: Value, setting: Setting) -> Rt {
    open(root, (900.0, 700.0), move |w| {
        let id = w.add(Text::new("n", &content, setting));
        w.set(Shown(id));
    })
}

pub fn part(rt: &Rt) -> &Text {
    rt.state.get(rt.state.the::<Shown>().0).unwrap()
}

pub fn doc(rt: &Rt) -> String {
    format!("{:?}", part(rt).state().doc())
}

pub fn p(text: &str) -> Value {
    if text.is_empty() {
        return json!({ "type": "paragraph" });
    }
    json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] })
}
pub fn d(blocks: Vec<Value>) -> Value {
    json!({ "type": "doc", "content": blocks })
}

/// Presses the pointer at a place on the page and lets go.
pub fn tap(rt: &mut Rt, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    settle(rt);
}

pub fn place(rt: &Rt, key: &str) -> Option<[f32; 4]> {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect)
}

/// The place of the caret in the window.
pub fn caret(rt: &Rt) -> [f32; 4] {
    place(rt, "caret").expect("the caret is shown")
}

pub fn selection(rt: &Rt) -> Selection {
    part(rt).state().selection().clone()
}

/// Knows a few notes and files, and writes down what it is asked.
#[derive(Default)]
pub struct Shelf {
    pub asked: Mutex<Vec<(String, Value)>>,
    pub stored: Mutex<Vec<(String, Vec<u8>)>>,
}

/// A green picture, three wide and two high.
pub fn picture() -> Vec<u8> {
    const PNG: &str = "89504e470d0a1a0a0000000d49484452000000030000000208020000001216f14d000000104944415478da63b0a988822006380b003ea80655a3669f6b0000000049454e44ae426082";
    (0..PNG.len()).step_by(2).map(|i| u8::from_str_radix(&PNG[i..i + 2], 16).unwrap()).collect()
}

fn file(hash: &str, mime: &str) -> Value {
    json!({ "hash": hash, "size": 100, "mime": mime, "name": hash, "width": 300, "height": 200, "animated": false, "here": true })
}

impl Core for Shelf {
    fn call(&self, command: &str, args: Value, done: Reply<Result<Value, CallError>>) {
        self.asked.lock().unwrap().push((command.into(), args.clone()));
        let note = |id: &str, title: &str| json!({ "id": id, "title": title, "kind": "text", "path": [{ "id": "root", "title": "People", "kind": "root" }] });
        let fail = |words: &str| Err(CallError::new("test", words));
        done.send(match command {
            "search.titles" => {
                let query = args["query"].as_str().unwrap().to_lowercase();
                let all = [note("ines", "Inês"), note("harbour", "Harbour town"), note("own", "This one")];
                Ok(all.into_iter().filter(|note| note["title"].as_str().unwrap().to_lowercase().contains(&query)).collect())
            }
            "note.get" if args["id"] == "ines" => Ok(json!({
                "id": "ines", "title": "Inês", "kind": "text", "meta": {}, "content": d(vec![p("She came by sea."), p("Nobody knew why.")]),
            })),
            "file.add" => Ok(json!([file(args["paths"][0].as_str().unwrap(), if args["paths"][0].as_str().unwrap().ends_with("mp4") { "video/mp4" } else { "image/png" })])),
            "file.fetch" if args["url"].as_str().unwrap().ends_with("lost.png") => fail("It is gone."),
            "file.fetch" => Ok(file("fetched", "image/png")),
            "file.info" => {
                let name = args["hash"].as_str().unwrap();
                let mime = if name.ends_with("wav") { "audio/wav" } else { "video/mp4" };
                Ok(if std::path::Path::new(name).exists() { file(name, mime) } else { Value::Null })
            }
            _ => fail(&format!("nobody expected {command}")),
        });
    }

    fn file(&self, hash: &str, _: Option<u32>, done: Reply<Result<Vec<u8>, CallError>>) {
        if let Ok(bytes) = std::fs::read(hash) {
            return done.send(Ok(bytes));
        }
        done.send(if hash == "missing" { Err(CallError::new("missing", "It isn’t here.")) } else { Ok(picture()) });
    }

    fn store(&self, name: &str, bytes: Vec<u8>, done: Reply<Result<FileInfo, CallError>>) {
        self.stored.lock().unwrap().push((name.into(), bytes));
        done.send(Ok(serde_json::from_value(file("stored", "image/png")).unwrap()));
    }
}

/// What the notes opened were, and which were made.
#[derive(Default)]
pub struct Led(pub Vec<(String, bool)>);

/// A page with a library, a clipboard, and an app around it.
pub fn start_all(content: Value) -> (Rt, Arc<Shelf>, MemoryClipboard) {
    start_all_with(content, setting())
}

pub fn start_all_with(content: Value, setting: Setting) -> (Rt, Arc<Shelf>, MemoryClipboard) {
    let shelf = Arc::new(Shelf::default());
    connect(shelf.clone());
    let mut rt = start_with(content, setting);
    let board = memory();
    rt.use_clipboard(&board);
    rt.state.set(Led::default());
    rt.state.set(Host {
        open: |w, note, beside, _| w.the_mut::<Led>().0.push((note.into(), beside)),
        create: |_, place, kind, title| {
            let made = format!("{place:?} {} {title}", if kind == Kind::Text { "text" } else { "drawing" });
            Box::pin(async move { Some(made) })
        },
        choose: |several| {
            let one: FileInfo = serde_json::from_value(file("chosen", "image/png")).unwrap();
            Box::pin(async move { if several { vec![one.clone(), one] } else { vec![one] } })
        },
        ..Host::default()
    });
    settle(&mut rt);
    (rt, shelf, board)
}

/// Selects some words by their first place in the text, and gives the page the keyboard.
pub fn select(rt: &mut Rt, words: &str) {
    let doc = part(rt).state().doc().clone();
    let mut found = None;
    doc.descendants(&mut |node, pos, _| {
        if let Some(at) = node.text().and_then(|text| text.find(words)) {
            found.get_or_insert(pos + at);
        }
        true
    });
    let from = found.unwrap_or_else(|| panic!("{words} is in {doc:?}"));
    let id = rt.state.the::<Shown>().0;
    let key = part(rt).key();
    rt.update(move |w, tx| {
        w.get_mut(id).unwrap().put(Selection::Text { anchor: from, head: from + words.len() });
        tx.focus(key, false);
    });
    settle(rt);
}
