//! Files that are broken or made to do harm. Nothing may panic or overflow the
//! stack, and what comes out has to be a document that can be stored.

mod common;

use common::{Files, Random, novel, zip};
use huangnotes_doc::docx::DocxStyle;
use huangnotes_doc::{Imported, docx, epub, html, markdown, plain_import};
use serde_json::Value;

/// Runs on the smallest stack a thread of the program has: that of the main
/// thread on Windows.
fn on_small_stack(run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(1 << 20).spawn(run).unwrap().join().unwrap();
}

fn check(found: &Imported) {
    for section in &found.sections {
        check_doc(&section.doc);
    }
}

/// `serde_json` refuses documents that nest too deep when it reads them.
fn check_doc(doc: &Value) {
    let stored = doc.to_string();
    let read: Value = serde_json::from_str(&stored).expect("can be read again");
    assert_eq!(read["type"], "doc");
    assert!(!read["content"].as_array().unwrap().is_empty());
}

#[test]
fn deep_nesting_in_html() {
    on_small_stack(|| {
        let repeat =
            |open: &str, close: &str, times: usize| format!("{}deep{}", open.repeat(times), close.repeat(times));
        for page in [
            repeat("<div>", "</div>", 5_000),
            repeat("<div>", "", 20_000),
            repeat("<blockquote>", "</blockquote>", 3_000),
            repeat("<ul><li>", "</li></ul>", 3_000),
            repeat("<ol><li><p>x", "", 3_000),
            repeat("<table><tr><td>", "", 1_000),
            repeat("<table><tr><td>a</td><td>", "</td></tr></table>", 300),
            repeat("<b><i>", "", 5_000),
            repeat("<span style='font-weight:bold'>", "", 5_000),
            repeat("<figure><figcaption>", "", 2_000),
            repeat("<ruby><rt>", "", 2_000),
            repeat("<a href='#x' id=x><p>", "", 2_000),
            repeat("<b><p></b>", "", 1_000),
            repeat("<svg><g>", "", 2_000),
            "<table>".repeat(2_000),
            "<ol start=18446744073709551615><li>a<li>b</ol><ol start=4294967295><li>a<li>b</ol>".into(),
            "<p><a href='#n'>1</a><sup>".repeat(2_000) + "<p id=n>note",
        ] {
            let (doc, _) = html::parse(&page);
            check_doc(&doc);
            check(&html::read(&page));
        }
        assert!(html::parse(&repeat("<div>", "</div>", 5_000)).0.to_string().contains("deep"));
    });
}

#[test]
fn deep_nesting_in_markdown() {
    on_small_stack(|| {
        for source in [
            "> ".repeat(2_000) + "deep",
            (0..500).map(|n| format!("{}- x\n", "  ".repeat(n))).collect(),
            "[".repeat(20_000),
            "![".repeat(5_000) + "a" + &"](b)".repeat(5_000),
            "*a **b ".repeat(3_000),
            "[[a|".repeat(5_000),
            "<b>".repeat(5_000),
            "| ".repeat(2_000) + "\n" + &"|-".repeat(2_000),
            "---\ntitle: |\n".to_owned() + &" x\n".repeat(1_000),
            "[^1]".repeat(500) + "\n\n[^1]: [^1] a",
        ] {
            check_doc(&markdown::parse(&source).0);
            check(&markdown::read(&source));
        }
    });
}

const RELS: (&str, &str) = (
    "_rels/.rels",
    "<Relationships><Relationship Id='1' Type='x/officeDocument' Target='word/document.xml'/></Relationships>",
);

#[test]
fn deep_nesting_in_packages() {
    on_small_stack(|| {
        let cells = "<w:tbl><w:tr><w:tc>".repeat(60)
            + "<w:p><w:r><w:t>deep</w:t></w:r></w:p>"
            + &"</w:tc></w:tr></w:tbl>".repeat(60);
        let boxes =
            "<w:p><w:r><w:pict><w:txbxContent>".repeat(48) + &"</w:txbxContent></w:pict></w:r></w:p>".repeat(48);
        let links = "<w:p>".to_owned() + &"<w:hyperlink>".repeat(190) + &"</w:hyperlink>".repeat(190) + "</w:p>";
        let styles = "<w:styles><w:style w:type='paragraph' w:styleId='a'><w:basedOn w:val='b'/></w:style>\
                      <w:style w:type='paragraph' w:styleId='b'><w:basedOn w:val='a'/></w:style></w:styles>";
        let circle = "<w:p><w:pPr><w:pStyle w:val='a'/><w:numPr><w:ilvl w:val='99'/><w:numId w:val='1'/></w:numPr></w:pPr></w:p>";
        let numbers = "<w:numbering><w:abstractNum w:abstractNumId='1'><w:numStyleLink w:val='x'/><w:styleLink w:val='x'/>\
                       <w:lvl w:ilvl='8'><w:start w:val='9223372036854775807'/><w:lvlText w:val='%9%8%0%'/></w:lvl></w:abstractNum>\
                       <w:num w:numId='1'><w:abstractNumId w:val='1'/></w:num></w:numbering>";
        let spans = "<w:tbl><w:tr><w:trPr><w:gridBefore w:val='18446744073709551615'/></w:trPr><w:tc><w:tcPr>\
                     <w:gridSpan w:val='18446744073709551615'/><w:vMerge/></w:tcPr></w:tc></w:tr></w:tbl>";
        let rels = "<Relationships><Relationship Id='s' Type='x/styles' Target='styles.xml'/>\
                    <Relationship Id='n' Type='x/numbering' Target='numbering.xml'/></Relationships>";
        let numbers_everywhere = "<w:p><w:r><w:drawing><wp:extent cx='9223372036854775807'/><a:blip r:embed='s'/></w:drawing></w:r></w:p>\
            <w:sectPr><w:pgSz w:w='-9223372036854775808'/><w:pgMar w:left='9223372036854775807' w:right='9223372036854775807'/></w:sectPr>";
        for body in [&cells, &boxes, &links, circle, spans, numbers_everywhere] {
            let document = format!("<w:document><w:body>{body}</w:body></w:document>");
            let file = zip(&[
                RELS,
                ("word/document.xml", &document),
                ("word/_rels/document.xml.rels", rels),
                ("word/styles.xml", styles),
                ("word/numbering.xml", numbers),
            ]);
            check(&docx::read(&file).unwrap());
        }

        let toc = "<nav>".to_owned() + &"<ol><li><a href='a.xhtml'>x</a>".repeat(500);
        let points = "<ncx><navMap>".to_owned()
            + &"<navPoint><navLabel><text>x</text></navLabel><content src='a.xhtml'/>".repeat(190)
            + &"</navPoint>".repeat(190)
            + "</navMap></ncx>";
        for toc in [
            ("nav.xhtml", "properties='nav' media-type='application/xhtml+xml'", &toc),
            ("toc.ncx", "media-type='application/x-dtbncx+xml'", &points),
        ] {
            let opf = format!(
                "<package><manifest><item id='a' href='a.xhtml' media-type='application/xhtml+xml'/><item id='t' href='{}' {}/></manifest>\
                <spine toc='t'><itemref idref='a'/><itemref idref='a'/></spine></package>",
                toc.0, toc.1
            );
            let file = zip(&[
                ("META-INF/container.xml", "<c><rootfile full-path='p.opf'/></c>"),
                ("p.opf", &opf),
                (toc.0, toc.2),
                ("a.xhtml", "<p>text</p>"),
            ]);
            check(&epub::read(&file).unwrap());
        }
    });
}

#[test]
fn damaged_files() {
    let files = [docx::write(&novel(), &(), DocxStyle::Book).unwrap(), epub::write(&novel(), &(), "x", "").unwrap()];
    let mut random = Random(7);
    for round in 0..300 {
        let mut bytes = files[round % 2].clone();
        for _ in 0..1 + random.below(6) {
            let at = random.below(bytes.len());
            match random.below(3) {
                0 => bytes[at] = random.below(256) as u8,
                1 => bytes.truncate(at.max(1)),
                _ => {
                    bytes.remove(at);
                }
            }
        }
        for found in [docx::read(&bytes), epub::read(&bytes)] {
            match found {
                Ok(found) => check(&found),
                Err(error) => assert!(!error.to_string().is_empty()),
            }
        }
    }
}

#[test]
fn damaged_parts() {
    let mut random = Random(11);
    let files = [
        common::unzip(&docx::write(&novel(), &(), DocxStyle::Manuscript).unwrap()),
        common::unzip(&epub::write(&novel(), &(), "x", "").unwrap()),
    ];
    for round in 0..300 {
        // Whole pieces of markup moved about, so that more of it still parses.
        let parts: Vec<(String, String)> = files[round % 2]
            .iter()
            .map(|(name, bytes)| {
                let text = String::from_utf8_lossy(bytes).into_owned();
                let mut tags: Vec<&str> = text.split_inclusive('>').collect();
                for _ in 0..random.below(4) {
                    let (a, b) = (random.below(tags.len()), random.below(tags.len()));
                    match random.below(3) {
                        0 => tags.swap(a, b),
                        1 => tags.insert(a, tags[b]),
                        _ => tags[a] = "",
                    }
                }
                (name.clone(), tags.concat())
            })
            .collect();
        let parts: Vec<(&str, &str)> = parts.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let bytes = zip(&parts);
        for found in [docx::read(&bytes), epub::read(&bytes)].into_iter().flatten() {
            check(&found);
        }
    }
}

#[test]
fn random_text() {
    let pieces = [
        "<p>",
        "</p>",
        "<b>",
        "</b>",
        "<i",
        ">",
        "<table>",
        "<tr>",
        "<td colspan=9999999999>",
        "</table>",
        "<li>",
        "<ul>",
        "</ul>",
        "<h1>",
        "</h1>",
        "<br>",
        "<img src=a.png>",
        "<figure>",
        "<figcaption>",
        "</figure>",
        "<ruby>",
        "<rb>",
        "<rt>",
        "</ruby>",
        "<pre>",
        "</pre>",
        "<style>.a{",
        "}</style>",
        "class='a'",
        "style='",
        "'",
        "\"",
        "é",
        "中",
        "\u{3000}",
        "\u{0}",
        "\u{301}",
        "&nbsp;",
        "&#0;",
        "&#xD800;",
        "\n",
        "\n\n",
        "    ",
        "> ",
        "- ",
        "1. ",
        "[^1]",
        "[^1]: ",
        "[",
        "](",
        ")",
        "`",
        "```\n",
        "|",
        "---\n",
        "***",
        "Chapter 1",
        "第一章",
        "<svg>",
        "<math>",
        "<!--",
        "-->",
        "<![CDATA[",
        "\\",
        "*",
        "_",
        "~~",
        "<a id=x href='#x'>",
        "<sup>",
        "<select>",
        "<template>",
        "<caption>",
        "<col>",
        "<frameset>",
        "<plaintext>",
        "[[",
        "]]",
        "![[",
        "title: x\n",
    ];
    let mut random = Random(3);
    for _ in 0..3_000 {
        let text: String = (0..random.below(40)).map(|_| *random.pick(&pieces)).collect();
        check(&html::read(&text));
        check(&markdown::read(&text));
        check(&plain_import::read(&text));
        check_doc(&html::parse(&text).0);
    }
}

#[test]
fn renders_whatever_it_is_given() {
    // A document as another program or a broken sync could leave it.
    let doc: Value = serde_json::from_str(
        r##"{"type":"doc","content":[
            {"type":"paragraph","attrs":{"textAlign":"center\"><script>x</script>"},"content":[
                {"type":"text","text":"<script>alert(1)</script>\u0001","marks":[{"type":"link","attrs":{"href":"javascript:alert(1)"}},{"type":"weird"}]},
                {"type":"text","text":"b","marks":[{"type":"highlight","attrs":{"color":"red;background:url(//evil)"}},{"type":"link","attrs":{"href":" https://a.vn/\"onclick=\"x"}}]},
                {"type":"iframe","attrs":{"src":"//evil"}},{"type":"text"},{"type":"footnote"},
                {"type":"text","text":"c","marks":[{"type":"ruby","attrs":{"rt":"<img src=x onerror=alert(1)>"}},{"type":"code"}]}]},
            {"type":"heading","attrs":{"level":99},"content":[{"type":"text","text":"H"}]},{"type":"heading"},
            {"type":"codeBlock","attrs":{"language":"\"><script>"},"content":[{"type":"text","text":"</code>"}]},
            {"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell","attrs":{"rowspan":50,"colspan":0}}]},{"type":"tableRow"}]},{"type":"table"},
            {"type":"figure","attrs":{"file":"\"><script>","media":"<b>","alt":"\"><script>","size":"\"","width":"1\""},"content":[{"type":"text","text":"cap"}]},
            {"type":"bulletList","content":[{"type":"paragraph"},{"type":"listItem"}]},{"type":"orderedList","attrs":{"start":-4}},
            {"type":"unknown","content":[{"type":"text","text":"x"}]},"text",null,{}]}"##,
    )
    .unwrap();
    let options = html::HtmlOptions {
        media_url: &|file, _| Some(format!("/files/{file}")),
        note_url: &|_| None,
        scene_break: "<b>",
        heading_shift: 1,
        xhtml: true,
        lazy: true,
        footnote_start: 1,
    };
    let page = html::render(&doc, &options).html;
    common::tags("page", format!("<html xmlns:epub='x'>{page}</html>").as_bytes());
    for word in ["<script", "onclick=\"", "javascript", "url(", "<img src=x", "evil", "\u{1}"] {
        assert!(!page.contains(word), "{word}: {page}");
    }
    let mut book = novel();
    book.sections[0].doc = doc.clone();
    book.language = "\"><x".into();
    markdown::render(&doc, &|file| Some(file.to_owned()), &|_| None);
    markdown::write(&book, &|_| None);
    html::write(&book, &Files);
    for style in [DocxStyle::Book, DocxStyle::Manuscript] {
        let bytes = docx::write(&book, &Files, style).unwrap();
        for (name, part) in common::unzip(&bytes).iter().filter(|(name, _)| name.ends_with(".xml")) {
            common::tags(name, part);
        }
        docx::read(&bytes).unwrap();
    }
    for (name, part) in common::unzip(&epub::write(&book, &Files, "<id>", "today").unwrap()) {
        if name.ends_with("html") || name.ends_with(".opf") || name.ends_with(".ncx") {
            common::tags(&name, &part);
        }
    }
}
