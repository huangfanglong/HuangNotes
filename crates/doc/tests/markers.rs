//! The editor has four markers. Every format has to bring back the same ones.

mod common;

use common::{show, unzip, zip};
use huangnotes_doc::docx::{self, DocxStyle};
use huangnotes_doc::{Book, Imported, Section, epub, html, markdown};
use serde_json::{Value, json};

/// A book of one paragraph, with a word for each of these stored colours.
fn book(colors: &[Value]) -> Book {
    let word = |color: &Value| {
        let mark = json!({ "type": "highlight", "attrs": { "color": color } });
        [json!({ "type": "text", "text": "word", "marks": [mark] }), json!({ "type": "text", "text": " and " })]
    };
    let words: Vec<Value> = colors.iter().flat_map(word).chain([json!({ "type": "text", "text": "end." })]).collect();
    let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": words }] });
    let section = Section { title: Some("Chapter 1".into()), level: 1, doc };
    Book { title: "Markers".into(), language: "en".into(), sections: vec![section], ..Book::default() }
}

/// What the words are marked with after a way through a file.
fn markers(found: &Imported) -> Vec<String> {
    let words = found.sections[0].doc["content"][0]["content"].as_array().unwrap();
    let marked = words.iter().filter_map(|word| word["marks"][0]["attrs"]["color"].as_str());
    marked.map(str::to_owned).collect()
}

fn through_every_format(book: &Book) -> [(&'static str, Vec<String>); 5] {
    let docx = |style| markers(&docx::read(&docx::write(book, &(), style).unwrap()).unwrap());
    let epub = epub::write(book, &(), "id", "2026-12-24T10:00:00Z").unwrap();
    [
        ("docx", docx(DocxStyle::Book)),
        ("manuscript", docx(DocxStyle::Manuscript)),
        ("html", markers(&html::read(&html::write(book, &())))),
        ("epub", markers(&epub::read(&epub).unwrap())),
        ("markdown", markers(&markdown::read(&markdown::write(book, &|_| None)))),
    ]
}

#[test]
fn all_four_come_back() {
    let numbers = ["1", "2", "3", "4"];
    for (format, found) in through_every_format(&book(&numbers.map(Value::from))) {
        assert_eq!(found, numbers, "{format}");
    }
}

#[test]
fn colours_from_older_imports_become_markers() {
    let stored =
        json!(["#ffff00", "#00FF00", "#0ff", "#ff00ff", "#ffe88a", "", null, "7", "#808080", "red;x:url(//evil)"]);
    let want = ["4", "1", "2", "3", "4", "1", "1", "1", "1", "1"];
    for (format, found) in through_every_format(&book(stored.as_array().unwrap())) {
        assert_eq!(found, want, "{format}");
    }
}

#[test]
fn files_name_the_marker_and_its_colour() {
    let book = book(&["1", "2", "3", "4"].map(Value::from));
    let part = |bytes: Vec<u8>, name: &str| {
        let part = unzip(&bytes).into_iter().find(|(own, _)| own == name).unwrap();
        String::from_utf8(part.1).unwrap()
    };
    let chapter = part(epub::write(&book, &(), "id", "").unwrap(), "EPUB/chapter-001.xhtml");
    let document = part(docx::write(&book, &(), DocxStyle::Book).unwrap(), "word/document.xml");
    for (number, color) in [("1", "#c9ddd0"), ("2", "#c8d9e6"), ("3", "#ecd0d4"), ("4", "#ead6bf")] {
        let tag = format!("<mark data-color=\"{number}\" style=\"background-color: {color}\">word</mark>");
        for text in [&html::write(&book, &()), &chapter, &markdown::write(&book, &|_| None)] {
            assert!(text.contains(&tag), "{tag} in {text}");
        }
        assert!(document.contains(&format!("w:fill=\"{}\"", color[1..].to_uppercase())), "{color}");
    }
}

#[test]
fn takes_the_nearest_marker_for_other_colours() {
    let html = "<mark>a</mark> <mark data-color=3 style='background: yellow'>b</mark> <mark data-color=9>c</mark> \
                <span style='background: lime'>d</span> <span style='background-color: rgb(173, 216, 230)'>e</span> \
                <span style='background: #fff'>f</span> <span data-color=2>g</span>";
    let want = "p: {highlight=1|a} {highlight=3|b} {highlight=1|c} {highlight=1|d} {highlight=2|e} f g\n";
    assert_eq!(show(&html::parse(html).0), want);

    let run = |props: &str| format!("<w:r><w:rPr>{props}</w:rPr><w:t>x</w:t></w:r><w:r><w:t>, </w:t></w:r>");
    let names = ["yellow", "green", "cyan", "blue", "magenta", "red", "darkYellow", "lightGray", "none"];
    let named: String = names.iter().map(|name| run(&format!("<w:highlight w:val='{name}'/>"))).collect();
    let shaded: String =
        ["FFF2CC", "auto", "FFFFFF", "D9D9D9"].iter().map(|fill| run(&format!("<w:shd w:fill='{fill}'/>"))).collect();
    let document = format!("<w:document><w:body><w:p>{named}{shaded}</w:p></w:body></w:document>");
    let rels =
        "<Relationships><Relationship Id='1' Type='x/officeDocument' Target='word/document.xml'/></Relationships>";
    let found = docx::read(&zip(&[("_rels/.rels", rels), ("word/document.xml", &document)])).unwrap();
    assert_eq!(markers(&found), ["4", "1", "2", "2", "3", "3", "4", "1", "4"]);
}
