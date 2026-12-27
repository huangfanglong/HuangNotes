//! The whole window with a small library, for pictures:
//! `cargo run -p huangnotes-ui --example window -- --scene dark --settle --snap picture.png`.
//! With `--script steps.json` it can be used before the picture is taken.
#[path = "../tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{TestCore, doc};
use futures::channel::mpsc::unbounded;
use huangnotes_base::types::Event;
use huangnotes_base::{Window, api, tasks, testing, window};
use huangnotes_ui::state::settings::{Scheme, change};
use huangnotes_ui::{Start, root, start};
use rune::Tx;
use serde_json::{Value, json};

const SIZE: (f32, f32) = (1320.0, 860.0);

/// A picture of two colours, for covers and texts.
fn picture(width: u32, height: u32) -> Vec<u8> {
    let color = |x: u32, y: u32| {
        let sea = y * 2 > height + ((f64::from(x) / 23.0).sin().abs() * 18.0) as u32;
        if sea { [62, 92, 104] } else { [214, 206, 190] }
    };
    let mut raw = Vec::new();
    for y in 0..height {
        raw.push(0);
        (0..width).for_each(|x| raw.extend(color(x, y)));
    }
    png(width, height, &raw)
}

/// The simplest file of its kind, without compression.
fn png(width: u32, height: u32, raw: &[u8]) -> Vec<u8> {
    let crc = |bytes: &[u8]| {
        !bytes.iter().fold(!0u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg()))
        })
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut part = |name: &[u8; 4], data: &[u8]| {
        let body = [&name[..], data].concat();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    part(b"IHDR", &[&width.to_be_bytes()[..], &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat());
    let mut stream = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (at, block) in blocks.iter().enumerate() {
        let length = block.len() as u16;
        stream.push(u8::from(at + 1 == blocks.len()));
        stream.extend(length.to_le_bytes());
        stream.extend((!length).to_le_bytes());
        stream.extend(*block);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65_521;
        (a, (b + a) % 65_521)
    });
    stream.extend((b << 16 | a).to_be_bytes());
    part(b"IDAT", &stream);
    part(b"IEND", &[]);
    out
}

/// A text with everything that a text can have, apart from pictures.
fn rich(paragraph: &str) -> Value {
    let text = |text: &str, marks: Value| json!({ "type": "text", "text": text, "marks": marks });
    let plain = |words: &str| json!({ "type": "paragraph", "content": [{ "type": "text", "text": words }] });
    let item =
        |kind: &str, words: &str, attrs: Value| json!({ "type": kind, "attrs": attrs, "content": [plain(words)] });
    let cell = |kind: &str, words: &str| json!({ "type": kind, "content": [plain(words)] });
    let row =
        |kind: &str, words: [&str; 3]| json!({ "type": "tableRow", "content": words.map(|words| cell(kind, words)) });
    json!({ "type": "doc", "content": [
        plain(paragraph),
        { "type": "paragraph", "content": [
            text("The quay smelled of ", json!([])), text("tar", json!([{ "type": "bold" }])), text(" and ", json!([])),
            text("cold rain", json!([{ "type": "italic" }])), text(", which ", json!([])),
            text("somebody", json!([{ "type": "highlight", "attrs": { "color": 2 } }])), text(" had ", json!([])),
            text("washed", json!([{ "type": "strike" }])), text(" swept away", json!([{ "type": "link", "attrs": { "href": "https://example.com" } }])),
            text(".", json!([])), { "type": "footnote", "attrs": { "text": "Nobody knows who." } } ] },
        { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "What was in the case" }] },
        { "type": "bulletList", "content": [item("listItem", "A letter", json!({})), item("listItem", "Two oranges", json!({}))] },
        { "type": "taskList", "content": [item("taskItem", "Ask the harbour master", json!({ "checked": true })), item("taskItem", "Buy a ticket", json!({ "checked": false }))] },
        { "type": "blockquote", "content": [plain("There is another in the morning. If the morning comes.")] },
        { "type": "table", "content": [row("tableHeader", ["Ferry", "Leaves", "Price"]), row("tableCell", ["Mai", "06:10", "3 đ"]), row("tableCell", ["Hồng", "19:40", "2 đ"])] },
        { "type": "codeBlock", "content": [{ "type": "text", "text": "tide = 2.1 * cos(t)" }] },
        plain("Then it was dark."),
    ] })
}

/// What a computer would answer about its accounts and fonts.
fn prepared(core: &TestCore) {
    core.answer("font.list", |_| {
        Ok(json!([{ "name": "Cambria", "scale": 1 }, { "name": "Georgia", "scale": 1.02 }, { "name": "SimSun", "native": "宋体", "scale": 1 }]))
    });
    core.answer("telegram.start", |_| Ok(Value::Null));
    core.answer("telegram.poll", |_| Ok(Value::Null));
    core.answer("telegram.qr", |_| {
        let expires = huangnotes_base::time::now() / 1000 + 600;
        Ok(json!({ "url": format!("tg://login?token={}", "aB3_".repeat(16)), "expires": expires }))
    });
    core.answer("clipper.status", |_| {
        Ok(json!({ "on": true, "address": "", "code": "q7Yx-0PzL-m2Rk", "problem": null }))
    });
    if std::env::var_os("SYNCED").is_some() {
        core.answer("sync.status", |_| {
            let now = huangnotes_base::time::now();
            Ok(json!([{
                "id": 1, "kind": "onedrive", "name": "mai@example.com", "state": "idle", "syncedAt": now - 60_000,
                "stored": 48_000_000, "uploading": { "files": 0, "bytes": 0, "since": null },
                "other": { "id": "x", "createdAt": now, "older": true, "apart": false },
            }, { "id": 2, "kind": "telegram", "name": "Mai", "state": "attention", "message": "Telegram has signed this device out. Sign in again.", "stored": 0 }]))
        });
    }
}

fn fill(core: &TestCore) -> String {
    let text = |parent: &str, title: &str, words: &[&str], meta: Value| {
        let id = core.note(parent, "text", title, meta);
        core.save(&id, doc(words));
        id
    };
    let first = [
        "The ferry left without her. She stood on the wet boards and counted the lamps along the far shore, eleven, \
         twelve, until the fog took them one by one.",
        "“You could have waited,” she told the water. Đêm ấy trời đổ mưa. 雨下了一夜。",
        "Behind her the harbour master closed his window. He had seen it often enough: a coat, a case, a face that \
         looked at the river as if it owed something.",
        "“There is another in the morning,” he said through the glass. “If the morning comes.”",
    ];
    let book = core.note(
        "root",
        "book",
        "The Salt Road",
        json!({
        "author": "H. F. Long", "color": "slate", "subtitle": "A novel", "goal": 60000 }),
    );
    let one = text(
        &book,
        "Chapter 1: The ferry",
        &first.repeat(9),
        json!({
        "status": "final", "synopsis": "Mai misses the last ferry and meets the harbour master.",
        "pointOfView": "Mai", "storyTime": "Autumn 1931" }),
    );
    text(&one, "The harbour master", &first.repeat(3), json!({ "status": "revised" }));
    text(
        &book,
        "Chapter 2: Salt",
        &first.repeat(12),
        json!({
        "status": "revised", "synopsis": "The caravan leaves. Tuấn owes somebody money.", "pointOfView": "Tuấn" }),
    );
    text(&book, "Chapter 3: What the river keeps", &first.repeat(4), json!({ "status": "draft", "goal": 4000 }));
    text(&book, "Chapter 4", &[""], json!({ "status": "idea" }));
    let shelf = text(&book, "Story notes", &[""], json!({ "include": false, "icon": "archive" }));
    let people = text(&shelf, "People", &[""], json!({ "icon": "users" }));
    text(&people, "Mai", &["Twenty-six. Left the salt works in spring."], json!({}));
    text(&people, "Tuấn", &["Knows every inn on the road."], json!({}));
    text(&shelf, "Places", &[""], json!({ "icon": "map-pin" }));
    let research = text("root", "Research", &["What the salt trade looked like around 1930."], json!({}));
    text(&research, "Letters from the archive", &first[..2], json!({}));
    text(&research, "Tides and currents", &["High water at Hội An."], json!({ "tags": ["sea", "facts"] }));
    core.note(&research, "sheet", "Ferry times", json!({}));
    core.note(&research, "mindmap", "Who knows whom", json!({}));
    core.note(&research, "sketch", "Harbour", json!({}));
    text("root", "Shopping", &["Tea, paper, ink"], json!({}));
    text("root", "", &["A note without a title"], json!({}));
    for title in ["Garden", "Recipes", "Letters to answer", "Books to read"] {
        text("root", title, &["Something"], json!({}));
    }
    // One with a history, one in the trash, and something of every kind for the reading view.
    let sample = text("root", "Sample", &[first[0], "The quay smelled of tar and rain.", first[3]], json!({}));
    core.run("history.keep", json!({ "id": sample, "label": "First try" })).expect("a version");
    core.save(&sample, rich(first[0]));
    let old = text("root", "Old list", &["Gone"], json!({}));
    core.run("note.remove", json!({ "id": old, "parent": "root" })).expect("a note in the trash");
    prepared(core);
    book
}

/// Stores a picture and puts it on the cover of the book.
fn cover(core: &TestCore, book: &str) {
    let file = core.store_now("cover.png", picture(660, 960));
    core.run("note.meta", json!({ "id": book, "changes": { "cover": file.hash } })).expect("a cover");
}

fn begin(w: &mut Window) {
    // The library is still open when the program ends, so the next run clears it away.
    let place = std::env::temp_dir().join("huangnotes-pictures");
    let _ = std::fs::remove_dir_all(&place);
    std::fs::create_dir_all(&place).expect("a folder for the sample library");
    let dir = tempfile::tempdir_in(place).expect("a temporary folder").keep();
    let (events, receive) = unbounded::<Event>();
    let core = Arc::new(TestCore::open(&dir, events));
    let book = fill(&core);
    if std::env::var_os("COVER").is_some() {
        cover(&core, &book);
    }
    // Its threads are gone when the program ends, and it must not wait for them then.
    std::mem::forget(core.clone());
    api::connect(core);
    start(
        w,
        Start { size: SIZE, buttons: true, maximize: Default::default(), dark: None, themed: None, events: receive },
    );
}

/// The settings come from the library, so the theme is chosen there.
fn themed(w: &mut Window, theme: Scheme) {
    begin(w);
    let settings = json!({ "key": "interface", "value": { "theme": theme, "sidebarWidth": 276 } });
    tasks::spawn(async move {
        let _ = api::tell("local.set", settings).await;
        huangnotes_base::with(move |w: &mut Window, _: &mut Tx| change(w, |all| all.theme = theme)).await;
    });
}

fn main() {
    let mut spec = testing::spec(root, SIZE);
    spec.scenes = &[("light", |w| themed(w, Scheme::Light)), ("dark", |w| themed(w, Scheme::Dark))];
    window::app(spec).settle_ready(Duration::from_secs(20), |_: &Window| !tasks::busy()).run();
}
