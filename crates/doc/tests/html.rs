mod common;

use common::{Files, novel, novel_sections, sections, show};
use huangnotes_doc::html::HtmlOptions;
use huangnotes_doc::{ImportedSource, html};
use serde_json::json;

fn parsed(html: &str) -> String {
    show(&html::parse(html).0)
}

#[test]
fn collapses_white_space_as_a_browser_does() {
    for (html, want) in [
        ("<p>Hello <i> world</i> !</p>", "p: Hello {italic|world} !\n"),
        ("<p>one<b>\n two </b>\n three</p>", "p: one{bold| two }three\n"),
        ("<p>\n  a\n  b\n</p>", "p: a b\n"),
        ("<p>un<i>believ</i>able</p>", "p: un{italic|believ}able\n"),
        ("<p><i>a</i> <i>b</i></p>", "p: {italic|a} {italic|b}\n"),
        ("<p>黄昏时分，\n他走了。</p>", "p: 黄昏时分，他走了。\n"),
        ("<p>他说：\n“你好。”\n然后走了</p>", "p: 他说：“你好。”然后走了\n"),
        ("<p>用 Rust\n写的</p>", "p: 用 Rust 写的\n"),
        ("<p>Trời\nđã sáng</p>", "p: Trời đã sáng\n"),
        ("<p>10&nbsp;km. &nbsp;Then</p>", "p: 10\u{a0}km.  Then\n"),
        ("<p>&nbsp;&nbsp; Indented</p>", "p: Indented\n"),
        ("<p>a&shy;b\u{200b}c\u{7}</p>", "p: abc\n"),
        ("<span style='white-space:pre-wrap'>a  b\nc</span>", "p: a  b⏎c\n"),
    ] {
        assert_eq!(parsed(html), want, "{html}");
    }
}

#[test]
fn finds_paragraphs() {
    for (html, want) in [
        ("plain", "p: plain\n"),
        ("a<br>b<br><br>c<br><br><br>d<br>", "p: a⏎b\np: c\np\np: d\n"),
        ("<div>a<div>b</div>c</div>", "p: a\np: b\np: c\n"),
        ("<div>a</div><div><br></div><div>b</div>", "p: a\np\np: b\n"),
        ("<p>a</p><p></p><p>&nbsp;</p><p>b</p>", "p: a\np\np: b\n"),
        ("<i>a<p>b</p>c</i>", "p: {italic|a}\np: {italic|b}\np: {italic|c}\n"),
        ("<p>　　第一段。<br>　　第二段。</p>", "p: 第一段。\np: 第二段。\n"),
        ("<p>a</p><p>* * *</p><p>b</p>", "p: a\nhorizontalRule\np: b\n"),
        ("<p>a</p><p class='SceneBreak'>oOo</p><p>b</p>", "p: a\nhorizontalRule\np: b\n"),
        ("<h2>One<br>Two</h2><h2><b>Bold</b></h2>", "h2: One⏎Two\nh2: Bold\n"),
        ("<h1><div>Chapter 1</div><div>Rain</div></h1>", "h1: Chapter 1⏎Rain\n"),
        ("<center>The End</center>", "p.center: The End\n"),
        ("<p>He said <q>go</q>.</p>", "p: He said “go”.\n"),
        ("", "p\n"),
    ] {
        assert_eq!(parsed(html), want, "{html}");
    }
}

#[test]
fn reads_word_clipboard() {
    let html = r##"Version:1.0
StartHTML:0000000105
<html xmlns:o="urn:schemas-microsoft-com:office:office"><head><meta charset=utf-8>
<!--[if gte mso 9]><xml><w:WordDocument/></xml><![endif]-->
<style><!--
 /* Font Definitions */ @font-face {font-family:"Cambria Math"; panose-1:2 4;}
 p.MsoNormal, li.MsoNormal {mso-style-unhide:no; margin:0in; font-size:12.0pt;}
 h1 {mso-style-priority:9; font-style:italic}
 span.Thought {mso-style-name:Thought; font-style:italic;}
 span.MsoHyperlink {color:blue; text-decoration:underline;}
 @list l0:level1 {mso-level-number-format:bullet;} --></style></head>
<body lang=EN-US style='tab-interval:.5in'><!--StartFragment-->
<h1>Chapter One<o:p></o:p></h1>
<p class=MsoNormal>She said <i style='mso-bidi-font-style:normal'>no</i>,<span
style='mso-spacerun:yes'>&nbsp; </span>and <span class=Thought>left</span> with
<b style='mso-bidi-font-weight:normal'><u>him</u></b>.<o:p></o:p></p>
<p class=MsoNormal><o:p>&nbsp;</o:p></p>
<p class=MsoNormal align=center style='text-align:center'>#<o:p></o:p></p>
<p class=MsoNormal>See <a href="https://example.com/a"><span class=MsoHyperlink>this</span></a>
and <span style='background:yellow;mso-highlight:yellow'>that</span>.<a style='mso-footnote-id:ftn1'
href="#_ftn1" name="_ftnref1" title=""><span class=MsoFootnoteReference><span
style='mso-special-character:footnote'><![if !supportFootnotes]>[1]<![endif]></span></span></a> Next.</p>
<p class=MsoListParagraphCxSpFirst style='text-indent:-.25in;mso-list:l0 level1 lfo1'><![if !supportLists]><span
style='font-family:Symbol'><span style='mso-list:Ignore'>·<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp;&nbsp;
</span></span></span><![endif]>One<o:p></o:p></p>
<p class=MsoListParagraphCxSpMiddle style='mso-list:l0 level2 lfo1'><![if !supportLists]><span><span
style='mso-list:Ignore'>1.<span>&nbsp;&nbsp; </span></span></span><![endif]>Inner</p>
<p class=MsoListParagraphCxSpLast style='mso-list:l0 level1 lfo1'><![if !supportLists]><span
style='mso-list:Ignore'>·<span>&nbsp; </span></span><![endif]>Two</p>
<p class=MsoNormal><ins cite="mailto:Mai" datetime="2024-01-01T10:00">new</ins><del cite="mailto:Mai"
datetime="2024-01-01T10:00">old</del> text</p>
<!--EndFragment-->
<div style='mso-element:footnote-list'><![if !supportFootnotes]><br clear=all><hr align=left size=1
width="33%"><![endif]><div style='mso-element:footnote' id=ftn1><p class=MsoFootnoteText><a
style='mso-footnote-id:ftn1' href="#_ftnref1" name="_ftn1" title=""><span
class=MsoFootnoteReference>[1]</span></a> An old <i>custom</i>.<o:p></o:p></p></div></div>
</body></html>"##;
    assert_eq!(
        parsed(html),
        "h1: Chapter One\n\
         p: She said {italic|no},  and {italic|left} with {bold,underline|him}.\n\
         horizontalRule\n\
         p: See {link=https://example.com/a|this} and {highlight=4|that}.^[An old custom.] Next.\n\
         bulletList\n  listItem\n    p: One\n    orderedList 1\n      listItem\n        p: Inner\n  \
         listItem\n    p: Two\n\
         p: new text\n"
    );
}

#[test]
fn reads_google_docs_clipboard() {
    let span = |style: &str, text: &str| {
        format!(
            "<span style=\"font-size:11pt;font-family:Arial,sans-serif;color:#000000;\
             background-color:transparent;font-weight:400;font-style:normal;font-variant:normal;\
             text-decoration:none;vertical-align:baseline;white-space:pre-wrap;{style}\">{text}</span>"
        )
    };
    let html = format!(
        "<meta charset='utf-8'><b style=\"font-weight:normal;\" id=\"docs-internal-guid-1\">\
         <h2 dir=\"ltr\">{}</h2><p dir=\"ltr\">{}{}{}</p><br /><p dir=\"ltr\">{}{}</p>\
         <ul><li dir=\"ltr\"><p dir=\"ltr\" role=\"presentation\">{}</p></li><ul><li><p>{}</p></li></ul></ul>\
         </b><br class=\"Apple-interchange-newline\">",
        span("font-weight:700;", "Chapter 1"),
        span("", "He "),
        span("font-style:italic;", "really"),
        span("", " ran."),
        span("font-weight:700;text-decoration:underline;", "Stop!"),
        span("vertical-align:super;", "th"),
        span("", "One"),
        span("", "Inner"),
    );
    assert_eq!(
        parsed(&html),
        "h2: Chapter 1\np: He {italic|really} ran.\np\np: {bold,underline|Stop!}{superscript|th}\n\
         bulletList\n  listItem\n    p: One\n    bulletList\n      listItem\n        p: Inner\n"
    );
}

#[test]
fn reads_styles_from_classes() {
    // "Download as web page" in Google Docs, and most e-books.
    let html = "<html><head><title>My Novel</title><meta name=Author content='Mai Trần'>\
        <style>.c1{font-style:italic}.c2{font-weight:700}p.c3{text-align:right}</style></head>\
        <body class=c9><h1 class=c2>One</h1><p class=c3><span class=c1>For </span><span class='c1 c2'>Lan</span></p></body></html>";
    assert_eq!(parsed(html), "h1: One\np.right: {italic|For }{bold,italic|Lan}\n");
    let found = html::read(html);
    assert_eq!((found.title.as_deref(), found.author.as_deref()), (Some("My Novel"), Some("Mai Trần")));
    assert_eq!(found.sections[0].title, "One");
}

#[test]
fn takes_the_article_from_a_page() {
    let text = "It was a long night. ".repeat(20);
    let html = format!(
        "<body><header>Site</header><nav><a href=/>Home</a></nav><main><article><h1>Rain</h1><p>{text}</p>\
         <figure><img src='/a.jpg' alt='The pier'><figcaption>The <em>old</em> pier</figcaption></figure>\
         <script>track()</script></article></main><aside>Ads</aside><footer>© 2024</footer></body>"
    );
    let (doc, media) = html::parse(&html);
    let text = text.trim();
    assert_eq!(show(&doc), format!("h1: Rain\np: {text}\nimage import:1 column none: The {{italic|old}} pier\n"));
    assert!(matches!(&media[0].source, ImportedSource::Url(url) if url == "/a.jpg"));
}

#[test]
fn reads_media() {
    let html = "<p>before <img src='data:image/gif;base64,R0lGODlhAQABAAAAACw=' alt='A lamp'> after</p>\
        <video loop muted><source src=clip.mp4 type=video/mp4>No video</video>\
        <audio src='https://a.vn/x/rain%20.mp3'></audio>\
        <p>Hello <img class=emoji alt='😀' src=x.png>!</p>\
        <p><img src=drop.png alt=T>here</p>\
        <p>Wrapped <img src=left.png style='float:left'>text</p>\
        <img src='data:image/gif;base64,AA==' data-src='https://a.vn/real.webp'>\
        <img width=1 height=1 src=pixel.gif>\
        <svg><image xlink:href='cover.jpg'/></svg>";
    let (doc, media) = html::parse(html);
    assert_eq!(
        show(&doc),
        "p: before\nimage import:1 column none\np: after\nvideo import:2 column none\n\
         audio import:3 column none\np: Hello 😀!\np: There\nimage import:4 small left\n\
         p: Wrapped text\nimage import:5 column none\nimage import:6 column none\n"
    );
    assert_eq!(doc["content"][1]["attrs"]["alt"], "A lamp");
    assert_eq!(doc["content"][3]["attrs"]["loop"], true);
    assert_eq!(doc["content"][3]["attrs"]["autoplay"], false);
    let names: Vec<&str> = media.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["file-1.gif", "clip.mp4", "rain .mp3", "left.png", "real.webp", "cover.jpg"]);
    assert!(matches!(&media[0].source, ImportedSource::Bytes(bytes) if bytes.starts_with(b"GIF89a")));
    assert_eq!(media[2].mime.as_deref(), Some("audio/mpeg"));
}

#[test]
fn reads_lists_tables_code_and_ruby() {
    let html = "<ol start=3><li>a<li><p>b</p><p>c</p></ol>\
        <ul><li><input type=checkbox checked> done</li><li><label><input type=checkbox></label> open</li></ul>\
        <table><caption>Crew</caption><thead><tr><th>Name<th>Age</thead><tr><td colspan=2><p>x<p>y<tr><td rowspan=2>z<td></table>\
        <pre><code class='hljs language-rust'>fn main() {\n    run();\n}\n</code></pre>\
        <p><ruby>漢<rp>(</rp><rt>かん</rt><rp>)</rp>字<rt>じ</rt></ruby>と\
        <ruby><rb>東</rb><rb>京</rb><rt>とう</rt><rt>きょう</rt></ruby></p>\
        <blockquote><p>q</p></blockquote>\
        <p>H<sub>2</sub>O <s>x</s> <kbd>k</kbd></p>";
    assert_eq!(
        parsed(html),
        "orderedList 3\n  listItem\n    p: a\n  listItem\n    p: b\n    p: c\n\
         taskList\n  taskItem true\n    p: done\n  taskItem false\n    p: open\n\
         p: Crew\n\
         table\n  tableRow\n    tableHeader 1x1\n      p: Name\n    tableHeader 1x1\n      p: Age\n  \
         tableRow\n    tableCell 2x1\n      p: x\n      p: y\n  \
         tableRow\n    tableCell 1x2\n      p: z\n    tableCell 1x1\n      p\n\
         code.rust: fn main() {\n    run();\n}\n\
         p: {ruby=かん|漢}{ruby=じ|字}と{ruby=とう|東}{ruby=きょう|京}\n\
         blockquote\n  p: q\n\
         p: H{subscript|2}O {strike|x} {code|k}\n"
    );
}

#[test]
fn reads_footnotes_in_the_usual_forms() {
    for html in [
        // Wikipedia
        "<p>Text<sup id=cite_ref-1 class=reference><a href='#cite_note-1'>[1]</a></sup> goes on.</p>\
         <h2>References</h2><ol><li id=cite_note-1><span>^ <a href='#cite_ref-1'><b>a</b></a></span> <span>A note.</span></li></ol>",
        // Pandoc and GitHub
        "<p>Text<a href='#fn1' class=footnote-ref id=fnref1 role=doc-noteref><sup>1</sup></a> goes on.</p>\
         <section class=footnotes><hr><ol><li id=fn1><p>A note.<a href='#fnref1' role=doc-backlink>↩︎</a></p></li></ol></section>",
        // LibreOffice
        "<p>Text<a class=sdfootnoteanc name=sdfootnote1anc href='#sdfootnote1sym'><sup>1</sup></a> goes on.</p>\
         <div id=sdfootnote1><p class=sdfootnote><a class=sdfootnotesym name=sdfootnote1sym href='#sdfootnote1anc'>1</a> A note.</p></div>",
        // Several notes in one paragraph
        "<p>Text<sup><a href='#n1'>1</a></sup> goes on.</p><p><a id=n1></a>1. A note.<br><a id=n2></a>2. Another.</p>",
    ] {
        let got = parsed(html);
        assert!(got.starts_with("p: Text^[A note."), "{got}");
        assert!(got.contains("] goes on."), "{got}");
        assert!(!got.contains("References") && !got.contains("horizontalRule"), "{got}");
    }
    let note = "<a href='#n' role=doc-noteref>1</a>";
    for (html, want) in [
        (format!("<p>Text {note}goes on.<p id=n>A note."), "p: Text ^[A note.]goes on.\n"),
        (format!("<p>他说\n{note}\n的<p id=n>注。"), "p: 他说^[注。]的\n"),
        (format!("<p>Text<sup>[{note}] </sup>goes on.<p id=n>A note."), "p: Text^[A note.] goes on.\n"),
        (format!("<p>Text<sup>.{note}</sup><p id=n>A note."), "p: Text{superscript|.}^[A note.]\n"),
    ] {
        assert_eq!(parsed(&html), want);
    }
    // Links to chapters are not footnotes.
    let html =
        "<p><a href='#c1'>1</a> <a href='#c2'>2</a></p><h2 id=c1>1</h2><p>a</p><div id=c2><h2>2</h2><p>b</p></div>";
    assert_eq!(parsed(html), "p: 1 2\nh2: 1\np: a\nh2: 2\np: b\n");
}

#[test]
fn reads_a_page_that_word_saved() {
    let found = html::read(
        "<div class=WordSection1><p class=MsoTitle>The Harbour</p>\
         <p class=MsoToc1>Chapter 1&nbsp;&nbsp; Rain......... 1</p><p class=MsoToc1>Chapter 2&nbsp; Sun......... 2</p>\
         <h1><a name='_Toc1'>Chapter 1<span style='font:7.0pt \"Times New Roman\"'>&nbsp;&nbsp; </span>Rain</a></h1>\
         <p class=MsoNormal><span class=msoDel><del datetime='2026-12-24T16:13'>Old </del></span><span class=msoIns><ins \
         datetime='2026-12-24T16:13'>New </ins></span>words <a>stay</a><span class=MsoCommentReference><a class=msocomanchor \
         href='#_msocom_1'>[A1]</a>&nbsp;</span> here.</p><h1>Chapter 2 Sun</h1><p>End.</p></div>\
         <div><hr class=msocomoff align=left size=1 width='33%'><div id='_com_1' class=msocomtxt><a name='_msocom_1'></a>\
         <p class=MsoCommentText>Is this right?</p></div></div>",
    );
    assert_eq!(found.title.as_deref(), Some("The Harbour"));
    let shown: Vec<String> = sections(&found).iter().map(|(_, title, text)| format!("{title}|{text}")).collect();
    assert_eq!(shown, ["Chapter 1 Rain|p: New words stay here.\n", "Chapter 2 Sun|p: End.\n"]);
}

#[test]
fn a_footnote_takes_nothing_but_its_own_words() {
    // Text and notes in one element, as in many old pages.
    let flat = "<div>One.<sup><a href='#n1'>1</a></sup><br><br>Two.<a href='#n2'>[2]</a><br><br><a name=n1></a>1. First note.<br>\
                <a name=n2></a>2. Second note.<br><br>The end.</div>";
    assert_eq!(parsed(flat), "p: One.^[First note.]\np: Two.^[Second note.]\np: The end.\n");
    // The numbers in a table of contents.
    let contents = "<p><a id=t1 href='#c1'>1</a> Rain</p><p><a id=t2 href='#c2'>2</a> Sun</p>\
                    <div id=c1><p><a href='#t1'>1</a></p><p>It rained.</p></div><div id=c2><p><a href='#t2'>2</a></p><p>It shone.</p></div>";
    assert_eq!(parsed(contents), "p: 1 Rain\np: 2 Sun\np: 1\np: It rained.\np: 2\np: It shone.\n");
    // Only another note, or a part that is not shown, refers to it.
    let hidden = "<nav>See<sup><a href='#n3'>3</a></sup></nav><p>Text<sup><a href='#n1'>1</a></sup>.</p>\
                  <p id=n1>1. See<sup><a href='#n2'>2</a></sup> below.</p><p id=n2>2. Another note.</p><p id=n3>3. A third.</p>";
    let text = parsed(hidden);
    assert!(["below.", "Another note.", "A third."].iter().all(|words| text.contains(words)), "{text}");
    // A picture among the notes is not part of one.
    let picture = "<p>Text<sup><a href='#n1'>1</a></sup></p><ol><li id=n1>A map: <img src=map.png></li></ol>";
    assert_eq!(parsed(picture), "p: Text^[A map:]\norderedList 1\n  listItem\n    p\n    image import:1 column none\n");
}

#[test]
fn chapters_can_be_articles() {
    let prose = "The rain had not stopped for three days. ".repeat(30);
    let chapter =
        |title: &str, times: usize| format!("<article><h2>{title}</h2><p>{}</p></article>", prose.repeat(times));
    let page = chapter("One", 9) + &chapter("Two", 1) + "<div>" + &chapter("Three", 1) + "</div>";
    let titles: Vec<String> = html::read(&page).sections.into_iter().map(|section| section.title).collect();
    assert_eq!(titles, ["One", "Two", "Three"]);
}

#[test]
fn drops_everything_that_can_run() {
    let html = "<p onclick='x()'>a <a href='javascript:alert(1)'>link</a></p>\
        <script>alert(1)</script><style>p{}</style><iframe src='https://evil.example'></iframe>\
        <img src=x onerror='alert(1)'><img src='javascript:alert(1)'>\
        <img src='data:text/html;base64,PHNjcmlwdD4='><img src='file:///C:/Users/x/secret.png'>\
        <a href='data:text/html,<script>alert(1)</script>'>data</a>\
        <svg onload='alert(1)'><script>alert(1)</script></svg>\
        <object data='evil.swf'><embed src='evil.swf'></object><template><p>hidden</p></template>\
        <p style='display:none'>hidden</p>&lt;script&gt;\
        <math><mtext></form><form><mglyph><style></math><img src onerror=alert(1)>";
    let (doc, media) = html::parse(html);
    let text = doc.to_string();
    for word in ["alert", "javascript", "evil", "hidden", "onerror", "C:/"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
    assert!(text.contains("<script>"), "escaped markup is text: {text}");
    assert_eq!(media.len(), 1);
}

fn options<'a>() -> HtmlOptions<'a> {
    HtmlOptions {
        media_url: &|file, _| Some(format!("/files/{file}")),
        note_url: &|id| Some(format!("/note/{id}")),
        scene_break: "* * *",
        heading_shift: 0,
        xhtml: false,
        lazy: false,
        footnote_start: 1,
    }
}

#[test]
fn renders_what_it_can_read_again() {
    let book = novel();
    for section in &book.sections {
        for xhtml in [false, true] {
            let rendered = html::render(&section.doc, &HtmlOptions { xhtml, ..options() });
            let page = rendered.html + &html::render_footnotes(&rendered.footnotes, 1);
            let want = show(&section.doc)
                .replace("still", "import:1")
                .replace("moving", "import:1")
                .replace("clip", "import:2")
                .replace("comment=PRIVATE,", "")
                .replace("{link=note:abc|Lan}", "Lan");
            assert_eq!(parsed(&page), want, "{page}");
        }
    }
}

#[test]
fn renders_with_its_options() {
    let doc = json!({ "type": "doc", "content": [
        { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "A & B" }] },
        { "type": "horizontalRule" },
        { "type": "figure", "attrs": { "file": "a", "media": "video", "alt": "x\"y", "size": "wide", "float": "left", "loop": true, "width": 4, "height": 3 },
          "content": [{ "type": "text", "text": "Clip" }] },
        { "type": "figure", "attrs": { "file": "gone", "media": "image" }, "content": [{ "type": "text", "text": "Lost" }] },
        { "type": "figure", "attrs": { "file": "gone", "media": "image" } },
        { "type": "paragraph", "content": [
            { "type": "text", "text": "See", "marks": [{ "type": "link", "attrs": { "href": "note:n1" } }] },
            { "type": "text", "text": "this", "marks": [{ "type": "link", "attrs": { "href": "note:gone" } }] },
            { "type": "footnote", "attrs": { "text": "a<b\nc" } }, { "type": "hardBreak" }, { "type": "text", "text": "  in verse" }] },
        { "type": "noteEmbed", "attrs": { "note": "n1" } }] });
    let known = |id: &str| (id != "gone").then(|| format!("/n/{id}"));
    let rendered = html::render(
        &doc,
        &HtmlOptions {
            media_url: &|file, _| known(file),
            note_url: &known,
            scene_break: "",
            heading_shift: 5,
            lazy: true,
            footnote_start: 7,
            ..options()
        },
    );
    assert_eq!(
        rendered.html,
        "<h6>A &amp; B</h6>\n\
         <p class=\"scene-break\" style=\"text-align: center\"><br></p>\n\
         <figure class=\"figure-wide figure-left\">\n\
         <video src=\"/n/a\" controls width=\"4\" height=\"3\" loop preload=\"metadata\"><p>x&quot;y</p></video>\n\
         <figcaption>Clip</figcaption>\n</figure>\n\
         <figure class=\"figure-column\">\n<figcaption>Lost</figcaption>\n</figure>\n\
         <p><a href=\"/n/n1\">See</a>this<sup class=\"footnote-ref\"><a role=\"doc-noteref\" href=\"#fn7\" id=\"fnref7\">7</a></sup><br>\u{a0}\u{a0}in verse</p>\n\
         <p class=\"note-embed\"><a href=\"/n/n1\">/n/n1</a></p>\n"
    );
    assert_eq!(rendered.footnotes, ["a&lt;b<br>c"]);
}

#[test]
fn no_link_is_inside_another() {
    let link = json!([{ "type": "link", "attrs": { "href": "https://a.vn/" } }, { "type": "italic" }]);
    let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
        { "type": "text", "text": "See", "marks": link }, { "type": "footnote", "attrs": { "text": "Note." }, "marks": link },
        { "type": "text", "text": " this", "marks": link }] }] });
    let page = html::render(&doc, &options()).html;
    let note = "<sup class=\"footnote-ref\"><a role=\"doc-noteref\" href=\"#fn1\" id=\"fnref1\">1</a></sup>";
    let want = format!("<p><em><a href=\"https://a.vn/\">See</a>{note}<a href=\"https://a.vn/\"> this</a></em></p>\n");
    assert_eq!(page, want);
}

#[test]
fn a_book_is_one_file_that_reads_back() {
    let page = html::write(&novel(), &Files);
    assert!(!page.contains("PRIVATE") && !page.contains("src=\"/") && !page.contains("src=\"http"));
    assert!(page.contains("src=\"data:image/webp;base64,") && page.contains("src=\"data:video/mp4;base64,"));
    assert!(page.contains("<html lang=\"vi\">") && page.contains("<nav aria-label=\"Mục lục\">"));
    let found = html::read(&page);
    assert_eq!(found.title.as_deref(), Some("Bến cảng <cũ> & \"mới\""));
    assert_eq!(found.author.as_deref(), Some("Hoàng Mai"));
    let mut want = novel_sections();
    for (_, _, text) in &mut want {
        *text = text.replace("still", "import:1").replace("moving", "import:2").replace("clip", "import:3");
    }
    assert_eq!(sections(&found), want);
}
