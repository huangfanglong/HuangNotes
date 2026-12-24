//! Shows a document in a form that is easy to read in a test.
#![allow(dead_code)]

use std::io::{Cursor, Read, Write};

use huangnotes_doc::{Book, Imported, MediaFile, MediaSource, Section, attr, children, kind};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use quick_xml::events::Event;
use serde_json::{Value, json};

/// One line to a block, inner blocks indented. Marks stand in front of their
/// text: `{bold,italic|text}`.
pub fn show(doc: &Value) -> String {
    let mut out = String::new();
    for block in children(doc) {
        show_block(block, 0, &mut out);
    }
    out
}

fn show_block(block: &Value, depth: usize, out: &mut String) {
    let text = |name: &str| attr(block, name).as_str().unwrap_or("").to_owned();
    let head = match kind(block) {
        "paragraph" if text("textAlign").is_empty() => "p".into(),
        "paragraph" => format!("p.{}", text("textAlign")),
        "heading" => format!("h{}", attr(block, "level")),
        "codeBlock" => format!("code.{}", text("language")),
        "orderedList" => format!("orderedList {}", attr(block, "start")),
        "taskItem" => format!("taskItem {}", attr(block, "checked")),
        "tableCell" | "tableHeader" => {
            format!("{} {}x{}", kind(block), attr(block, "colspan"), attr(block, "rowspan"))
        }
        "figure" => format!("{} {} {} {}", text("media"), text("file"), text("size"), text("float")),
        other => other.into(),
    };
    out.push_str(&"  ".repeat(depth));
    out.push_str(&head);
    if huangnotes_doc::is_textblock(block) {
        let line = inline(children(block));
        if !line.is_empty() {
            out.push_str(": ");
            out.push_str(&line);
        }
        out.push('\n');
    } else {
        out.push('\n');
        for child in children(block) {
            show_block(child, depth + 1, out);
        }
    }
}

pub fn inline(nodes: &[Value]) -> String {
    let mut out = String::new();
    for node in nodes {
        match kind(node) {
            "hardBreak" => out.push('⏎'),
            "footnote" => out.push_str(&format!("^[{}]", attr(node, "text").as_str().unwrap_or(""))),
            _ => {
                let text = node["text"].as_str().unwrap_or("?");
                let marks = node.get("marks").and_then(Value::as_array).cloned().unwrap_or_default();
                if marks.is_empty() {
                    out.push_str(text);
                } else {
                    let marks: Vec<String> = marks.iter().map(mark).collect();
                    out.push_str(&format!("{{{}|{text}}}", marks.join(",")));
                }
            }
        }
    }
    out
}

fn mark(mark: &Value) -> String {
    match ["href", "color", "rt", "text"].iter().find_map(|name| attr(mark, name).as_str()) {
        Some(value) => format!("{}={value}", kind(mark)),
        None => kind(mark).to_owned(),
    }
}

/// The characters of all text blocks with their marks, for comparing what two
/// documents say. Bold and italic do not show on a space.
pub fn characters(doc: &Value) -> Vec<(char, String)> {
    let mut out = Vec::new();
    huangnotes_doc::text::walk(doc, &mut |node| match kind(node) {
        "text" => {
            let marks = node.get("marks").and_then(Value::as_array).cloned().unwrap_or_default();
            let names = |all: bool| {
                let seen = marks.iter().filter(|m| all || !matches!(kind(m), "bold" | "italic" | "strike"));
                let mut names: Vec<String> = seen.map(mark).collect();
                names.sort();
                names.join(",")
            };
            let (all, on_space) = (names(true), names(false));
            for c in node["text"].as_str().unwrap_or("").chars() {
                out.push((c, if c == ' ' { on_space.clone() } else { all.clone() }));
            }
        }
        "hardBreak" => out.push(('⏎', String::new())),
        "footnote" => out.push(('^', attr(node, "text").to_string())),
        "doc" => {}
        _ => out.push(('¶', String::new())),
    });
    out
}

/// Random numbers that are the same in every run.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn text(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn marked(text: &str, marks: &[&str]) -> Value {
    let marks: Vec<Value> = marks.iter().map(|name| json!({ "type": name })).collect();
    json!({ "type": "text", "text": text, "marks": marks })
}

fn p(content: Value) -> Value {
    json!({ "type": "paragraph", "content": content })
}

fn figure(file: &str, media: &str, caption: Value) -> Value {
    json!({ "type": "figure", "attrs": {
        "file": file, "media": media, "alt": "The harbour \"at\" night", "size": "column", "float": "none",
        "width": 64, "height": 40, "loop": true, "autoplay": false, "muted": true
    }, "content": caption })
}

fn cell(kind: &str, span: (u32, u32), words: &str) -> Value {
    let attrs = json!({ "colspan": span.0, "rowspan": span.1, "colwidth": null });
    json!({ "type": kind, "attrs": attrs, "content": [p(json!([text(words)]))] })
}

/// A short novel in three languages with one of everything that matters.
pub fn novel() -> Book {
    let section = |title: Option<&str>, level: u8, blocks: Value| Section {
        title: title.map(str::to_owned),
        level,
        doc: json!({ "type": "doc", "content": blocks }),
    };
    let link = json!([{ "type": "link", "attrs": { "href": "https://example.com/a?b=1&c=(2)" } }]);
    let note = json!([{ "type": "link", "attrs": { "href": "note:abc" } }]);
    let comment =
        json!([{ "type": "comment", "attrs": { "id": "1", "text": "PRIVATE", "at": 1 } }, { "type": "italic" }]);
    Book {
        title: "Bến cảng <cũ> & \"mới\"".into(),
        subtitle: None,
        author: Some("Hoàng Mai".into()),
        language: "vi".into(),
        description: Some("A novel & more.".into()),
        cover: Some("cover".into()),
        scene_break: "* * *".into(),
        sections: vec![
            section(
                None,
                1,
                json!([
                { "type": "paragraph", "attrs": { "textAlign": "right" }, "content": [marked("For Lan", &["italic"])] }]),
            ),
            section(Some("Phần một — Bến cảng"), 1, json!([{ "type": "paragraph" }])),
            section(
                Some("Chương 1: Trời đã sáng"),
                2,
                json!([
                p(json!([text("Un"), marked("believ", &["italic"]), text("able, she thought. She said "),
                    marked("no", &["bold", "italic"]), marked(", never", &["italic"]), text("."),
                    { "type": "footnote", "attrs": { "text": "Một ghi chú & <hai>.\nSecond line." } }, text(" Then she left.")])),
                p(json!([text("- Anh đi đâu? "), marked("Đi", &["underline"]), text(" "), marked("đâu", &["strike"]),
                    text(" H"), marked("2", &["subscript"]), text("O và x"), marked("2", &["superscript"]),
                    { "type": "hardBreak" }, text("Dòng hai. "),
                    { "type": "text", "text": "Link", "marks": link }, text(" "),
                    { "type": "text", "text": "Lan", "marks": note }, text(" "),
                    { "type": "text", "text": "secret", "marks": comment }, text(" "),
                    { "type": "text", "text": "bright", "marks": [{ "type": "highlight", "attrs": { "color": "2" } }] },
                    text(" "), marked("code", &["code"]), text(".")])),
                { "type": "horizontalRule" },
                p(json!([text("Cảnh hai.")])),
                figure("still", "image", json!([text("Bến cảng "), marked("về đêm", &["italic"])])),
                p(json!([text("After the picture.")])),
                { "type": "paragraph" },
                { "type": "heading", "attrs": { "level": 1 }, "content": [text("A letter")] },
                { "type": "blockquote", "content": [p(json!([text("Dear Lan,")])), p(json!([text("I am well.")]))] },
                { "type": "paragraph", "attrs": { "textAlign": "center" }, "content": [text("THE SIGN")] },
                { "type": "bulletList", "content": [
                    { "type": "listItem", "content": [p(json!([text("one")])), { "type": "orderedList", "attrs": { "start": 3 }, "content": [
                        { "type": "listItem", "content": [p(json!([text("three")])), p(json!([text("more of three")]))] },
                        { "type": "listItem", "content": [p(json!([text("four")]))] }] }] },
                    { "type": "listItem", "content": [p(json!([text("two")]))] }] },
                { "type": "taskList", "content": [
                    { "type": "taskItem", "attrs": { "checked": true }, "content": [p(json!([text("done")]))] },
                    { "type": "taskItem", "attrs": { "checked": false }, "content": [p(json!([text("open")]))] }] },
                { "type": "table", "content": [
                    { "type": "tableRow", "content": [cell("tableHeader", (1, 1), "Tên"), cell("tableHeader", (2, 1), "Tuổi")] },
                    { "type": "tableRow", "content": [cell("tableCell", (1, 2), "Lan"), cell("tableCell", (1, 1), "19"), cell("tableCell", (1, 1), "?")] },
                    { "type": "tableRow", "content": [cell("tableCell", (2, 1), "20")] }] },
                { "type": "codeBlock", "attrs": { "language": "rust" }, "content": [text("  fn a() {\n\n    1 < 2 && 3 > 2\n  }")] }]),
            ),
            section(None, 2, json!([p(json!([text("A scene that continues the chapter.")]))])),
            section(
                Some("第二章　风暴"),
                2,
                json!([
                    p(json!([text("“他"), marked("真的", &["italic"]), text("走了。”她说。"),
                    { "type": "text", "text": "東京", "marks": [{ "type": "ruby", "attrs": { "rt": "とうきょう" } }] },
                    { "type": "footnote", "attrs": { "text": "旧称江户。" } }, text("的夜。")])),
                    figure("moving", "image", json!([])),
                    figure("clip", "video", json!([text("The storm")])),
                    p(json!([text("End.")]))
                ]),
            ),
            section(Some("Lời kết"), 1, json!([p(json!([text("Hết.")]))])),
        ],
    }
}

/// The files of `novel`.
pub struct Files;

impl MediaSource for Files {
    fn load(&self, file: &str) -> Option<MediaFile> {
        let (name, mime, bytes) = match file {
            "still" => ("harbour.png", "image/png", picture(ImageFormat::Png)),
            // The name and type are wrong, as they often are.
            "cover" => ("cover.png", "image/png", picture(ImageFormat::Jpeg)),
            "moving" => ("rain.webp", "image/webp", animated_webp()),
            "clip" => ("storm.mp4", "video/mp4", b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom".to_vec()),
            _ => return None,
        };
        Some(MediaFile { bytes, mime: mime.into(), name: name.into(), width: None, height: None })
    }
}

pub fn picture(format: ImageFormat) -> Vec<u8> {
    let picture = RgbImage::from_fn(640, 400, |x, y| Rgb([(x / 4) as u8, (y / 2) as u8, 120]));
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(picture).write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// Two frames, the first of them red, the second blue.
pub fn animated_webp() -> Vec<u8> {
    let size = |value: usize| (value as u32).to_le_bytes();
    let chunk = |name: &[u8], data: &[u8]| {
        let mut out = [name, &size(data.len()), data].concat();
        out.resize(out.len().next_multiple_of(2), 0);
        out
    };
    let mut frames = Vec::new();
    for color in [[200, 0, 0, 255], [0, 0, 200, 255]] {
        let frame = image::RgbaImage::from_pixel(64, 40, image::Rgba(color));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(frame).write_to(&mut bytes, ImageFormat::WebP).unwrap();
        // After the header of the file comes the picture itself.
        let still = bytes.into_inner();
        let head = [&[0; 6], &size(63)[..3], &size(39)[..3], &size(100)[..3], &[0]].concat();
        frames.extend(chunk(b"ANMF", &[&head, &still[12..]].concat()));
    }
    let head = [&[2u8, 0, 0, 0], &size(63)[..3], &size(39)[..3]].concat();
    let body = [&b"WEBP"[..], &chunk(b"VP8X", &head), &chunk(b"ANIM", &[0; 6]), &frames].concat();
    [&b"RIFF"[..], &size(body.len()), &body].concat()
}

/// What a file made from `novel` should read back as: level, title and text of
/// every section. Untitled sections have joined the chapter before them, and
/// private comments are gone.
pub fn novel_sections() -> Vec<(u8, String, String)> {
    let mut out: Vec<(u8, String, String)> = Vec::new();
    for section in novel().sections {
        let shown = show(&section.doc).replace("comment=PRIVATE,", "").replace("{link=note:abc|Lan}", "Lan");
        let shown = if shown == "p\n" && section.title.is_some() { String::new() } else { shown };
        match (section.title, out.last_mut()) {
            (None, Some(last)) => last.2.push_str(&format!("horizontalRule\n{shown}")),
            (title, _) => {
                let title = title.unwrap_or_default().replace('\u{3000}', " ");
                out.push((section.level, title, shown));
            }
        }
    }
    out
}

pub fn sections(found: &Imported) -> Vec<(u8, String, String)> {
    let shown = |doc: &Value| Some(show(doc)).filter(|doc| doc != "p\n").unwrap_or_default();
    found.sections.iter().map(|s| (s.level, s.title.clone(), shown(&s.doc))).collect()
}

/// A zip file with these texts in it.
pub fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The parts of a zip file by name.
pub fn unzip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|at| {
            let mut file = zip.by_index(at).unwrap();
            let name = file.name().unwrap().into_owned();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            (name, bytes)
        })
        .collect()
}

/// Start tags of an XML part with their attributes. Fails if it is not well
/// formed.
pub fn tags(part: &str, xml: &[u8]) -> Vec<(String, Vec<(String, String)>)> {
    let text = std::str::from_utf8(xml).unwrap();
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().enable_all_checks(true);
    let (mut out, mut depth) = (Vec::new(), 0);
    loop {
        match reader.read_event().unwrap_or_else(|error| panic!("{part}: {error}")) {
            event @ (Event::Start(_) | Event::Empty(_)) => {
                depth += i32::from(matches!(event, Event::Start(_)));
                let (Event::Start(tag) | Event::Empty(tag)) = event else { unreachable!() };
                let attrs = tag.attributes().map(|attr| {
                    let attr = attr.unwrap_or_else(|error| panic!("{part}: {error}"));
                    let value = attr.normalized_value(quick_xml::XmlVersion::Explicit1_0).unwrap();
                    (attr.key.0.to_owned(), value.into_owned())
                });
                out.push((tag.name().0.to_owned(), attrs.collect()));
            }
            Event::End(_) => depth -= 1,
            Event::GeneralRef(name) => {
                let known = ["amp", "lt", "gt", "quot", "apos"].contains(&&*name);
                assert!(known || name.is_char_ref(), "{part}: {name:?}");
            }
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(depth, 0, "{part}");
    out
}
