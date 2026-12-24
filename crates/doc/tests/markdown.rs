mod common;

use common::{Random, characters, show};
use huangnotes_doc::{ImportedSource, markdown};
use serde_json::{Value, json};

fn render(doc: &Value) -> String {
    markdown::render(doc, &|file| Some(format!("media/{file}")), &|id| Some(format!("note:{id}")))
}

fn paragraph(content: Value) -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph", "content": content }] })
}

#[test]
fn writes_and_reads_every_block() {
    let text = |text: &str| json!({ "type": "text", "text": text });
    let p = |content: Value| json!({ "type": "paragraph", "content": content });
    let one = |t: &str| p(json!([text(t)]));
    let item = |blocks: Value| json!({ "type": "listItem", "content": blocks });
    let cell =
        |kind: &str, t: &str| json!({ "type": kind, "attrs": { "colspan": 1, "rowspan": 1 }, "content": [one(t)] });
    let doc = json!({ "type": "doc", "content": [
        { "type": "heading", "attrs": { "level": 2 }, "content": [text("C# and 1. more")] },
        p(json!([text("- Anh đi đâu?"), { "type": "hardBreak" }, text("1. Không biết."), { "type": "footnote", "attrs": { "text": "One.\nTwo *stars*." } }])),
        { "type": "paragraph" },
        { "type": "paragraph", "attrs": { "textAlign": "center" }, "content": [text("THE END")] },
        { "type": "paragraph", "attrs": { "textAlign": "right" }, "content": [text("Mai")] },
        { "type": "horizontalRule" },
        { "type": "blockquote", "content": [one("a"), one("b")] },
        { "type": "blockquote", "content": [one("c")] },
        { "type": "bulletList", "content": [
            item(json!([one("one"), { "type": "orderedList", "attrs": { "start": 9 }, "content": [item(json!([one("nine")])), item(json!([one("ten"), one("more")]))] }])),
            item(json!([one("two")]))] },
        { "type": "bulletList", "content": [item(json!([one("another list")]))] },
        { "type": "taskList", "content": [
            { "type": "taskItem", "attrs": { "checked": true }, "content": [one("done")] },
            { "type": "taskItem", "attrs": { "checked": false }, "content": [{ "type": "paragraph" }] }] },
        { "type": "codeBlock", "attrs": { "language": "md" }, "content": [text("```\ncode\n\n```")] },
        { "type": "table", "content": [
            { "type": "tableRow", "content": [cell("tableHeader", "A|B"), cell("tableHeader", "C")] },
            { "type": "tableRow", "content": [cell("tableCell", "d"), cell("tableCell", "e")] }] },
        { "type": "table", "content": [
            { "type": "tableRow", "content": [cell("tableCell", "no"), cell("tableCell", "head")] }, ] },
        { "type": "table", "content": [
            { "type": "tableRow", "content": [{ "type": "tableCell", "attrs": { "colspan": 2, "rowspan": 1 }, "content": [one("wide"), one("cell")] }] },
            { "type": "tableRow", "content": [cell("tableCell", "f"), cell("tableCell", "g")] }] },
        { "type": "figure", "attrs": { "file": "a", "media": "image", "alt": "A [pier]", "size": "column", "float": "none" }, "content": [text("The pier")] },
        { "type": "figure", "attrs": { "file": "b", "media": "image", "alt": "", "size": "column", "float": "none" } },
        one("After"),
        { "type": "figure", "attrs": { "file": "c", "media": "video", "size": "column", "float": "none", "loop": true }, "content": [text("A clip")] },
    ]});
    let (back, media) = markdown::parse(&render(&doc));
    let want = show(&doc)
        .replace("image a", "image import:1")
        .replace("image b", "image import:2")
        .replace("video c", "video import:3");
    assert_eq!(show(&back), want, "\n{}", render(&doc));
    assert!(matches!(&media[2].source, ImportedSource::Url(url) if url == "media/c"));
    assert_eq!(back["content"][15]["attrs"]["alt"], "A [pier]");
    assert_eq!(back["content"][18]["attrs"]["loop"], true);
}

#[test]
fn writes_plain_markdown_where_it_can() {
    let mark = |name: &str| json!([{ "type": name }]);
    let doc = paragraph(json!([
        { "type": "text", "text": "She " },
        { "type": "text", "text": "really ", "marks": mark("italic") },
        { "type": "text", "text": "ran" },
        { "type": "text", "text": "“Mai”", "marks": mark("bold") },
        { "type": "text", "text": "x", "marks": mark("comment") },
        { "type": "text", "text": " to " },
        { "type": "text", "text": "them", "marks": [{ "type": "link", "attrs": { "href": "note:abc" } }] },
        { "type": "text", "text": "." }]));
    assert_eq!(render(&doc), "She *really* ran<strong>“Mai”</strong>x to [them](note:abc).\n");
}

#[test]
fn survives_a_round_trip_whatever_the_text() {
    let words = [
        "He",
        "ran",
        " ",
        " ",
        " ",
        "“no”",
        ",",
        "。",
        "「你好」",
        "他说",
        "：",
        "*",
        "_",
        "a_b",
        "1.",
        "- ",
        "#",
        "[x]",
        "](y)",
        "<b>",
        "&amp;",
        "&",
        "`",
        "``",
        "~",
        "\\",
        "!",
        "(",
        "–",
        "…",
        "中",
        "é",
        "|",
        ">",
        "+",
        "=",
        "Trời",
        "’",
        "$",
        "http://a.vn",
        "^",
        ":",
        "\"",
    ];
    let marks = [
        json!({ "type": "bold" }),
        json!({ "type": "italic" }),
        json!({ "type": "strike" }),
        json!({ "type": "underline" }),
        json!({ "type": "superscript" }),
        json!({ "type": "code" }),
        json!({ "type": "highlight", "attrs": { "color": "3" } }),
        json!({ "type": "link", "attrs": { "href": "https://a.vn/x_(y)" } }),
        json!({ "type": "ruby", "attrs": { "rt": "か*ん" } }),
    ];
    let mut random = Random(42);
    for _ in 0..4000 {
        let mut content: Vec<Value> = Vec::new();
        for _ in 0..1 + random.below(6) {
            let mut text = String::new();
            for _ in 0..1 + random.below(4) {
                text.push_str(random.pick(&words));
            }
            let mut chosen: Vec<Value> = Vec::new();
            for _ in 0..random.below(4) {
                let mark = random.pick(&marks[..]).clone();
                let silly = mark["type"] == "ruby" && text.trim().is_empty();
                if !silly && !chosen.contains(&mark) {
                    chosen.push(mark);
                }
            }
            match random.below(24) {
                0 | 1 => content.push(json!({ "type": "hardBreak" })),
                2 => content.push(json!({ "type": "footnote", "attrs": { "text": "a [note]: *x*" } })),
                // A link or emphasis can reach over a footnote.
                3 => content.push(json!({ "type": "footnote", "attrs": { "text": "b" }, "marks": chosen })),
                _ => {}
            }
            content.push(json!({ "type": "text", "text": text, "marks": chosen }));
        }
        let doc = paragraph(content.into());
        let source = render(&doc);
        let (back, _) = markdown::parse(&source);
        if back["content"][0]["type"] == "horizontalRule" {
            let text = huangnotes_doc::text::plain(&doc);
            assert!(text.chars().all(|c| c.is_whitespace() || "*_~-–#=+".contains(c)), "{text}");
            continue;
        }
        assert_eq!(squeeze(characters(&back)), squeeze(characters(&doc)), "\n{source}\n{doc}");
    }
}

/// White space as HTML has it: single, and none at the ends of a line. Two
/// line breaks in a row are the end of a paragraph.
fn squeeze(text: Vec<(char, String)>) -> Vec<(char, String)> {
    let mut out: Vec<(char, String)> = Vec::new();
    for (c, marks) in text {
        if matches!(c, '⏎' | '¶') {
            out.pop_if(|(last, _)| *last == ' ');
        }
        match (out.last().map(|(last, _)| *last), c) {
            (None | Some(' ' | '⏎' | '¶'), ' ') | (Some('¶'), '⏎' | '¶') => {}
            (Some('⏎'), '⏎' | '¶') => out.last_mut().unwrap().0 = '¶',
            (_, ' ') => out.push((' ', String::new())),
            _ => out.push((c, marks)),
        }
    }
    while out.last().is_some_and(|(last, _)| matches!(last, ' ' | '⏎' | '¶')) {
        out.pop();
    }
    out
}

#[test]
fn reads_front_matter_and_chapters() {
    let found = markdown::read(
        "\u{feff}---\r\ntitle: \"The \\\"Old\\\" Harbour\"\r\nauthor:\r\n  - Mai Trần\r\n  - Lan\r\ntags: [a, b]\r\n---\r\n\r\n\
         # Chapter 1\r\n\r\nRain.[^n]\r\n\r\n***\r\n\r\nMore.\r\n\r\n---\r\n\r\n# Chapter 2\r\n\r\n[^n]: Heavy\r\n    rain.\r\n",
    );
    assert_eq!(found.title.as_deref(), Some("The \"Old\" Harbour"));
    assert_eq!(found.author.as_deref(), Some("Mai Trần, Lan"));
    let shown: Vec<String> =
        found.sections.iter().map(|s| format!("{} {}\n{}", s.level, s.title, show(&s.doc))).collect();
    assert_eq!(shown, ["1 Chapter 1\np: Rain.^[Heavy rain.]\nhorizontalRule\np: More.\n", "1 Chapter 2\np\n"]);
    // A scene break at the start is no front matter.
    assert_eq!(show(&markdown::parse("---\n\nHe left.\n\n---\n").0), "horizontalRule\np: He left.\nhorizontalRule\n");
}

#[test]
fn reads_prose_that_is_not_set_for_markdown() {
    for (source, want) in [
        // One line break ends a paragraph, and an empty line is a gap.
        (
            "“Where are you?”\nShe did not answer.\nThe rain fell.\n“Here.”\n\nThe next day was dry.\n“Nobody came.”\n",
            "p: “Where are you?”\np: She did not answer.\np: The rain fell.\np: “Here.”\np\np: The next day was dry.\n\
             p: “Nobody came.”\n",
        ),
        ("　　夜深了。\n　　他没有回答。\n　　“走吧。”\n", "p: 夜深了。\np: 他没有回答。\np: “走吧。”\n"),
        ("　朝が来た。\n「おはよう」\n　彼は言った。\n", "p: 　朝が来た。\np: 「おはよう」\np: 　彼は言った。\n"),
        // Indents. A dash opens speech, and a year is no number of a list.
        (
            "\tShe ran.\n\tHe *followed*.\n\n\t- Anh đi đâu?\n\t1984. That was the year.\n",
            "p: She ran.\np: He {italic|followed}.\np: - Anh đi đâu?\np: 1984. That was the year.\n",
        ),
        (
            "    The rain had fallen since\nnoon and the harbour was grey.\n    Nobody spoke of\nit.\n",
            "p: The rain had fallen since noon and the harbour was grey.\np: Nobody spoke of it.\n",
        ),
        // Scene breaks with a meaning of their own in Markdown.
        ("She left.\n---\nThe next day.\n", "p: She left.\nhorizontalRule\np: The next day.\n"),
        ("One.\n\n#\n\nTwo.\n", "p: One.\nhorizontalRule\np: Two.\n"),
        (
            "One.\n\n~~~\n\nTwo goes on.\n\n~~~\n\nThree.\n",
            "p: One.\nhorizontalRule\np: Two goes on.\nhorizontalRule\np: Three.\n",
        ),
        (
            "---\nMai: Where?\nLan: Here.\n---\nText.\n",
            "horizontalRule\np: Mai: Where?\np: Lan: Here.\nhorizontalRule\np: Text.\n",
        ),
        // What is Markdown stays so.
        (
            "The rain fell since noon and\nthe harbour was grey.\n\nNobody\nspoke.\n",
            "p: The rain fell since noon and the harbour was grey.\np: Nobody spoke.\n",
        ),
        (
            "One sentence.\nAnother one.\nA third.\n\nNext.\nAnd last.\n",
            "p: One sentence. Another one. A third.\np: Next. And last.\n",
        ),
        (
            "Rain\n---\n\nRun this:\n\n    cargo build\n    let a = 1;\n",
            "h2: Rain\np: Run this:\ncode.: cargo build\nlet a = 1;\n",
        ),
        ("~~~\ncargo build\n~~~\n", "code.: cargo build\n"),
    ] {
        assert_eq!(show(&markdown::parse(source).0), want, "{source}");
    }
}

#[test]
fn leaves_wiki_links_as_they_are() {
    // The library resolves them, and needs each inside one piece of text.
    for (source, want) in [
        ("See [[Mai  Trần|her *own*]] and [[a_b_c]].", "p: See [[Mai  Trần|her *own*]] and [[a_b_c]].\n"),
        ("[[Note]]", "p: [[Note]]\n"),
        ("![[Note]] ![[Note#Part|x]]", "p: [[Note]] [[Note#Part|x]]\n"),
        ("*see [[Note]]* `[[code]]`", "p: {italic|see [[Note]]} {code|[[code]]}\n"),
        (
            "| [[A\\|b]] | c |\n| - | - |",
            "table\n  tableRow\n    tableHeader 1x1\n      p: [[A|b]]\n    tableHeader 1x1\n      p: c\n",
        ),
        ("![[pier.jpg|300]]", "image import:1 column none\n"),
        // The usual look of a reference on a web page is no wiki link.
        ("A fact.[[1]](https://a.vn/x_y) So.", "p: A fact.{link=https://a.vn/x_y|[1]} So.\n"),
        ("A fact.[[1]](#cite)[[2]](#cite) So.", "p: A fact.[1][2] So.\n"),
    ] {
        assert_eq!(show(&markdown::parse(source).0), want, "{source}");
    }
}

#[test]
fn reads_what_others_write() {
    for (source, want) in [
        ("![A](a.png)\n*The pier*", "image import:1 column none: The pier\n"),
        ("![](a.png \"The pier\")", "image import:1 column none: The pier\n"),
        ("![](a.png)\nHe left.", "image import:1 column none\np: He left.\n"),
        ("![[pier.jpg]]", "image import:1 column none\n"),
        ("a\nb  \nc", "p: a b⏎c\n"),
        ("他说\n再见", "p: 他说再见\n"),
        ("<u>x</u> H~~2~~ `a` <span onclick=x>y</span>", "p: {underline|x} H{strike|2} {code|a} y\n"),
        ("- [x] a\n- b", "taskList\n  taskItem true\n    p: a\n  taskItem false\n    p: b\n"),
        ("[a](javascript:x) <script>x</script>", "p: a\n"),
    ] {
        assert_eq!(show(&markdown::parse(source).0), want, "{source}");
    }
}
