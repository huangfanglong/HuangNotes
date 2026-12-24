mod common;

use std::collections::HashMap;

use common::{Files, novel, novel_sections, picture, sections, tags, unzip, zip};
use huangnotes_doc::docx::{self, DocxStyle};
use huangnotes_doc::{FormatError, ImportedSource};
use image::ImageFormat;

fn written(style: DocxStyle) -> Vec<u8> {
    docx::write(&novel(), &Files, style).unwrap()
}

#[test]
fn a_novel_comes_back_whole() {
    for style in [DocxStyle::Book, DocxStyle::Manuscript] {
        let found = docx::read(&written(style)).unwrap();
        assert_eq!(found.title.as_deref(), Some("Bến cảng <cũ> & \"mới\""));
        assert_eq!(found.author.as_deref(), Some("Hoàng Mai"));
        // The cover comes first in a book. A manuscript has none.
        let cover = usize::from(style == DocxStyle::Book);
        let mut want = novel_sections();
        for (_, _, text) in &mut want {
            *text = text
                .replace("code.rust", "code.")
                .replace("image still", &format!("image import:{}", cover + 1))
                .replace("image moving column", &format!("image import:{} small", cover + 2))
                // On paper a video is its caption and its name.
                .replace("video clip column none: The storm", "p.center: The storm {italic|storm.mp4}");
        }
        if cover == 1 {
            want[0].2.insert_str(0, "image import:1 column none\n");
        }
        let got = sections(&found);
        for (got, want) in got.iter().zip(&want) {
            assert_eq!(got, want);
        }
        assert_eq!(got.len(), want.len());
        let ImportedSource::Bytes(still) = &found.media[cover].source else { panic!() };
        assert_eq!(*still, picture(ImageFormat::Png));
        // The first frame of the animation, which is red.
        let ImportedSource::Bytes(moving) = &found.media[cover + 1].source else { panic!() };
        let moving = image::load_from_memory_with_format(moving, ImageFormat::Png).unwrap().into_rgba8();
        assert_eq!((moving.dimensions(), moving.get_pixel(5, 5).0), ((64, 40), [200, 0, 0, 255]));
    }
}

#[test]
fn the_package_holds_together() {
    for style in [DocxStyle::Book, DocxStyle::Manuscript] {
        let bytes = written(style);
        assert_eq!(bytes, written(style));
        let parts: HashMap<String, Vec<u8>> = unzip(&bytes).into_iter().collect();
        let xml: HashMap<&String, _> = parts
            .iter()
            .filter(|(name, _)| name.ends_with(".xml") || name.ends_with(".rels"))
            .map(|(name, bytes)| (name, tags(name, bytes)))
            .collect();
        let get = |attrs: &[(String, String)], name: &str| {
            attrs.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone())
        };
        let part = |name: &str| &xml[&name.to_owned()];

        // Every part has a type and every relation a target.
        let types = part("[Content_Types].xml");
        let named = |tag: &str, attr: &str| -> Vec<String> {
            types.iter().filter(|(name, _)| name == tag).filter_map(|(_, attrs)| get(attrs, attr)).collect()
        };
        let (extensions, overrides) = (named("Default", "Extension"), named("Override", "PartName"));
        for name in parts.keys().filter(|name| *name != "[Content_Types].xml") {
            let extension = name.rsplit('.').next().unwrap().to_owned();
            assert!(extensions.contains(&extension) || overrides.contains(&format!("/{name}")), "{name}");
        }
        for name in &overrides {
            assert!(parts.contains_key(name.trim_start_matches('/')), "{name}");
        }
        let mut ids = Vec::new();
        for (rels, folder) in [("_rels/.rels", ""), ("word/_rels/document.xml.rels", "word/")] {
            for (_, attrs) in part(rels).iter().filter(|(name, _)| name == "Relationship") {
                ids.push(get(attrs, "Id").unwrap());
                let target = get(attrs, "Target").unwrap();
                match get(attrs, "TargetMode") {
                    None => assert!(parts.contains_key(&format!("{folder}{target}")), "{target}"),
                    Some(_) => assert_eq!(target, "https://example.com/a?b=1&c=(2)"),
                }
            }
        }

        // Whatever the text refers to is there: relations, styles, lists, notes.
        let document = part("word/document.xml");
        let values = |tags: &[(String, Vec<(String, String)>)], tag: &str, attr: &str| -> Vec<String> {
            tags.iter().filter(|(name, _)| name == tag).filter_map(|(_, attrs)| get(attrs, attr)).collect()
        };
        for (_, attrs) in document {
            for name in ["r:id", "r:embed"] {
                assert!(get(attrs, name).is_none_or(|id| ids.contains(&id)));
            }
        }
        let styles = values(part("word/styles.xml"), "w:style", "w:styleId");
        for tag in ["w:pStyle", "w:rStyle", "w:tblStyle"] {
            for style in values(document, tag, "w:val") {
                assert!(styles.contains(&style), "{style}");
            }
        }
        for style in ["Heading1", "Heading2", "Heading3", "Title", "Caption"] {
            assert!(styles.contains(&style.to_owned()));
        }
        let lists = values(part("word/numbering.xml"), "w:num", "w:numId");
        assert!(values(document, "w:numId", "w:val").iter().all(|list| lists.contains(list)));
        let notes = values(part("word/footnotes.xml"), "w:footnote", "w:id");
        assert!(values(document, "w:footnoteReference", "w:id").iter().all(|note| notes.contains(note)));

        let text = String::from_utf8(parts["word/document.xml"].clone()).unwrap();
        assert!(!text.contains("PRIVATE") && !text.contains("note:abc"));
        let has = |piece: &str| assert!(text.contains(piece), "{piece}");
        // Breaks between scenes, and no indent after them.
        match style {
            DocxStyle::Book => {
                has("<w:pStyle w:val=\"SceneBreak\"/></w:pPr><w:r><w:t xml:space=\"preserve\">* * *</w:t>");
                has("* * *</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val=\"FirstParagraph\"/>");
            }
            DocxStyle::Manuscript => {
                has("<w:pStyle w:val=\"SceneBreak\"/></w:pPr><w:r><w:t xml:space=\"preserve\">#</w:t>");
                has("khoảng 100 từ");
                let header = String::from_utf8(parts["word/header.xml"].clone()).unwrap();
                assert!(header.contains("Hoàng Mai / BẾN CẢNG &lt;CŨ&gt; &amp; &quot;MỚI&quot; / </w:t>"));
                assert!(header.contains(" PAGE "));
            }
        }
    }
}

const RELS: (&str, &str) = (
    "_rels/.rels",
    "<Relationships><Relationship Id='1' Type='http://x/officeDocument' Target='word/document.xml'/></Relationships>",
);

fn read(body: &str, others: &[(&str, &str)]) -> String {
    let document = format!("<w:document><w:body>{body}</w:body></w:document>");
    let rels: String = ["styles", "numbering", "footnotes", "comments"]
        .iter()
        .map(|kind| format!("<Relationship Id='{kind}' Type='http://x/{kind}' Target='{kind}.xml'/>"))
        .collect();
    let rels = format!(
        "<Relationships>{rels}<Relationship Id='link' Type='http://x/hyperlink' Target='https://a.vn/' TargetMode='External'/></Relationships>"
    );
    let mut files = vec![RELS, ("word/document.xml", &document), ("word/_rels/document.xml.rels", &rels)];
    files.extend(others);
    let found = docx::read(&zip(&files)).unwrap();
    sections(&found).iter().map(|(level, title, text)| format!("{level} {title}\n{text}")).collect()
}

const STYLES: (&str, &str) = (
    "word/styles.xml",
    "<w:styles>
      <w:style w:type='paragraph' w:default='1' w:styleId='Normal'><w:name w:val='Normal'/></w:style>
      <w:style w:type='paragraph' w:styleId='H1'><w:name w:val='heading 1'/><w:pPr><w:numPr><w:numId w:val='7'/></w:numPr><w:outlineLvl w:val='0'/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
      <w:style w:type='paragraph' w:styleId='ChapterTitle'><w:name w:val='Chapter Title'/><w:basedOn w:val='H1'/><w:pPr><w:numPr><w:numId w:val='0'/></w:numPr></w:pPr></w:style>
      <w:style w:type='paragraph' w:styleId='Thought'><w:name w:val='Thought'/><w:basedOn w:val='Normal'/><w:rPr><w:i/></w:rPr></w:style>
      <w:style w:type='character' w:styleId='Emphasis'><w:name w:val='Emphasis'/><w:rPr><w:i/></w:rPr></w:style>
      <w:style w:type='paragraph' w:styleId='TOC1'><w:name w:val='toc 1'/></w:style>
      <w:style w:type='character' w:styleId='Hyperlink'><w:name w:val='Hyperlink'/><w:rPr><w:u w:val='single'/></w:rPr></w:style>
    </w:styles>",
);

#[test]
fn follows_styles_and_joins_runs() {
    let got = read(
        "<w:p><w:pPr><w:pStyle w:val='TOC1'/></w:pPr><w:r><w:t>Chapter 1</w:t></w:r><w:r><w:tab/><w:t>3</w:t></w:r></w:p>
         <w:p><w:pPr><w:pStyle w:val='H1'/></w:pPr><w:r><w:t>Rain</w:t></w:r></w:p>
         <w:p><w:r><w:t>He </w:t></w:r><w:r><w:rPr><w:i/><w:lang w:val='x'/></w:rPr><w:t>re</w:t></w:r><w:proofErr/>
           <w:r><w:rPr><w:i w:val='1'/></w:rPr><w:t>al</w:t></w:r><w:r><w:rPr><w:rStyle w:val='Emphasis'/></w:rPr><w:t>ly</w:t></w:r><w:r><w:rPr><w:i w:val='false'/><w:b w:val='0'/></w:rPr><w:t xml:space='preserve'> ran.</w:t></w:r></w:p>
         <w:p><w:pPr><w:pStyle w:val='Thought'/></w:pPr><w:r><w:t>What if </w:t></w:r><w:r><w:rPr><w:rStyle w:val='Emphasis'/></w:rPr><w:t>she</w:t></w:r><w:r><w:t> knew?</w:t></w:r></w:p>
         <w:p><w:r><w:tab/><w:t>Indented.</w:t><w:br/><w:t>Next line.</w:t><w:br w:type='page'/></w:r></w:p>
         <w:p/><w:p/><w:p><w:r><w:br w:type='page'/></w:r></w:p>
         <w:p><w:pPr><w:pStyle w:val='H1'/></w:pPr></w:p>
         <w:p><w:pPr><w:pStyle w:val='ChapterTitle'/><w:jc w:val='center'/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Epilogue</w:t></w:r></w:p>
         <w:p><w:pPr><w:jc w:val='right'/></w:pPr><w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r><w:r><w:t>End</w:t></w:r></w:p>",
        &[STYLES, (
            "word/numbering.xml",
            "<w:numbering><w:abstractNum w:abstractNumId='1'><w:lvl w:ilvl='0'><w:numFmt w:val='cardinalText'/><w:lvlText w:val='Chapter %1'/><w:pStyle w:val='H1'/></w:lvl></w:abstractNum><w:num w:numId='7'><w:abstractNumId w:val='1'/></w:num></w:numbering>",
        )],
    );
    assert_eq!(
        got,
        "1 Chapter One: Rain\n\
         p: He {italic|really} ran.\n\
         p: {italic|What if }she{italic| knew?}\n\
         p: Indented.⏎Next line.\n\
         1 Chapter Two\n\
         1 Epilogue\n\
         p.right: End\n"
    );
}

#[test]
fn takes_tracked_changes_as_accepted() {
    let got = read(
        "<w:p><w:r><w:t>One </w:t></w:r><w:del><w:r><w:delText>old</w:delText></w:r></w:del><w:ins><w:r><w:t>new</w:t></w:r></w:ins><w:r><w:t> word.</w:t></w:r></w:p>
         <w:p><w:pPr><w:rPr><w:del w:id='1'/></w:rPr></w:pPr><w:r><w:t>Joined </w:t></w:r></w:p>
         <w:p><w:r><w:t>to this.</w:t></w:r></w:p>
         <w:p><w:pPr><w:rPr><w:del w:id='2'/></w:rPr></w:pPr><w:del><w:r><w:delText>All gone.</w:delText></w:r></w:del></w:p>
         <w:moveFrom><w:r><w:t>x</w:t></w:r></w:moveFrom>
         <w:p><w:moveFrom><w:r><w:t>Was here.</w:t></w:r></w:moveFrom><w:moveTo><w:r><w:t>Now here.</w:t></w:r></w:moveTo><w:r><w:rPr><w:rPrChange><w:rPr><w:b/></w:rPr></w:rPrChange></w:rPr><w:t> Plain.</w:t></w:r></w:p>
         <w:tbl><w:tr><w:trPr><w:del/></w:trPr><w:tc><w:p><w:r><w:t>gone</w:t></w:r></w:p></w:tc></w:tr>
           <w:tr><w:tc><w:p><w:r><w:t>left</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>",
        &[],
    );
    assert_eq!(
        got,
        "1 \np: One new word.\np: Joined to this.\np: Now here. Plain.\ntable\n  tableRow\n    \
         tableCell 1x1\n      p: left\n    tableCell 1x1\n      p\n"
    );
}

#[test]
fn a_blank_line_between_scenes_stays_a_scene_break() {
    let mut book = novel();
    book.scene_break.clear();
    let found = docx::read(&docx::write(&book, &Files, DocxStyle::Book).unwrap()).unwrap();
    let text = &sections(&found)[2].2;
    assert_eq!(text.matches("horizontalRule\n").count(), 2, "{text}");
}

#[test]
fn loses_nothing_where_markup_is_odd() {
    // The end of the last paragraph is deleted.
    let end = "<w:p><w:pPr><w:rPr><w:del/></w:rPr></w:pPr><w:r><w:t>Last words.</w:t></w:r></w:p>";
    assert_eq!(read(end, &[]), "1 \np: Last words.\n");
    // A field whose code never ends, and a comment that ends in deleted text.
    let got = read(
        "<w:p><w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r></w:p>
         <w:p><w:commentRangeStart w:id='1'/><w:r><w:t>One</w:t></w:r><w:del><w:commentRangeEnd w:id='1'/><w:r><w:delText>x</w:delText></w:r></w:del><w:r><w:t> two</w:t></w:r></w:p>
         <w:p><w:commentRangeStart w:id='2'/><w:r><w:t>three</w:t></w:r><w:r><w:commentReference w:id='2'/></w:r><w:r><w:t> four</w:t></w:r></w:p>",
        &[("word/comments.xml", "<w:comments><w:comment w:id='1'><w:p><w:r><w:t>A</w:t></w:r></w:p></w:comment><w:comment w:id='2'><w:p><w:r><w:t>B</w:t></w:r></w:p></w:comment></w:comments>")],
    );
    assert_eq!(got, "1 \np: {comment=A|One} two\np: {comment=B|three} four\n");
    // Styles that are named but not described, a title of two lines, code with
    // an empty line, and a row that is covered by the one above it.
    let styled = |style: &str, text: &str| {
        format!("<w:p><w:pPr><w:pStyle w:val='{style}'/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
    };
    let row = |merge: &str| {
        format!("<w:tr><w:tc><w:tcPr><w:vMerge{merge}/></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr>")
    };
    let got = read(
        &[
            styled("Title", "The"),
            styled("Title", "Harbour"),
            styled("Heading1", "Rain"),
            styled("HTMLPreformatted", "a"),
            styled("HTMLPreformatted", ""),
            styled("HTMLPreformatted", "b"),
            styled("Heading1", "Sun"),
            format!("<w:tbl>{}{}<w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>", row(" w:val='restart'"), row("")),
        ]
        .concat(),
        &[(
            "word/styles.xml",
            "<w:styles><w:style w:type='paragraph' w:styleId='HTMLPreformatted'><w:name w:val='HTML Preformatted'/></w:style></w:styles>",
        )],
    );
    assert_eq!(
        got,
        "1 Rain\ncode.: a\n\nb\n1 Sun\ntable\n  tableRow\n    tableCell 1x1\n      p: a\n  tableRow\n    tableCell 1x1\n      p\n"
    );
}

#[test]
fn reads_comments_notes_links_and_fields() {
    let got = read(
        "<w:p><w:r><w:t>A </w:t></w:r><w:commentRangeStart w:id='1'/><w:commentRangeStart w:id='2'/><w:r><w:t>long</w:t></w:r><w:commentRangeEnd w:id='1'/><w:commentRangeEnd w:id='2'/>
           <w:r><w:commentReference w:id='1'/></w:r><w:r><w:commentReference w:id='2'/></w:r><w:r><w:t> day</w:t></w:r><w:r><w:commentReference w:id='3'/></w:r><w:r><w:t>.</w:t></w:r>
           <w:r><w:footnoteReference w:id='5'/></w:r><w:r><w:footnoteReference w:customMarkFollows='1' w:id='6'/><w:t>*</w:t></w:r></w:p>
         <w:p><w:hyperlink r:id='link'><w:r><w:rPr><w:rStyle w:val='Hyperlink'/></w:rPr><w:t>here</w:t></w:r></w:hyperlink><w:r><w:t> and </w:t></w:r>
           <w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText> HYPERLINK \"https://b.vn/\" \\o \"tip\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r><w:r><w:t>there</w:t></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>
           <w:r><w:t> on page </w:t></w:r><w:fldSimple w:instr='PAGE'><w:r><w:t>7</w:t></w:r></w:fldSimple><w:r><w:noBreakHyphen/><w:sym w:font='Wingdings' w:char='F04A'/></w:r></w:p>",
        &[STYLES,
          ("word/footnotes.xml", "<w:footnotes><w:footnote w:type='separator' w:id='0'/><w:footnote w:id='5'><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t> First.</w:t></w:r></w:p><w:p><w:r><w:t>Second.</w:t></w:r></w:p></w:footnote><w:footnote w:id='6'><w:p><w:r><w:t>Star.</w:t></w:r></w:p></w:footnote></w:footnotes>"),
          ("word/comments.xml", "<w:comments><w:comment w:id='1' w:author='Mai' w:date='2024-02-29T12:00:00Z'><w:p><w:r><w:t>Too long?</w:t></w:r></w:p></w:comment><w:comment w:id='2' w:author='Lan' w:date='2024-03-01T00:00:00Z'><w:p><w:r><w:t>No.</w:t></w:r></w:p></w:comment><w:comment w:id='3'><w:p><w:r><w:t>Which?</w:t></w:r></w:p></w:comment></w:comments>")],
    );
    assert_eq!(
        got,
        "1 \np: A {comment=Mai: Too long?\nLan: No.|long}{comment=Which?| day}.^[First.\nSecond.]^[Star.]\n\
         p: {link=https://a.vn/|here} and {link=https://b.vn/|there} on page 7\u{2011}☺\n"
    );
    let document =
        "<w:document><w:body><w:p><w:commentRangeStart w:id='1'/><w:r><w:t>x</w:t></w:r></w:p></w:body></w:document>";
    let rels = "<Relationships><Relationship Id='c' Type='http://x/comments' Target='comments.xml'/></Relationships>";
    let comments = "<w:comments><w:comment w:id='1' w:date='2024-02-29T12:00:01Z'/></w:comments>";
    let found = docx::read(&zip(&[
        RELS,
        ("word/document.xml", document),
        ("word/_rels/document.xml.rels", rels),
        ("word/comments.xml", comments),
    ]))
    .unwrap();
    let mark = &found.sections[0].doc["content"][0]["content"][0]["marks"][0];
    assert_eq!(mark["attrs"]["at"], 1_709_208_001_000_i64);
}

#[test]
fn reads_pictures_and_text_boxes() {
    let inline = |id: &str, alt: &str| {
        format!(
            "<w:r><w:drawing><wp:inline><wp:extent cx='5943600' cy='1'/><wp:docPr descr='{alt}'/><a:blip r:embed='{id}'/></wp:inline></w:drawing></w:r>"
        )
    };
    let beside = "<w:r><w:drawing><wp:anchor><wp:positionH><wp:align>right</wp:align></wp:positionH><wp:extent cx='1000000' cy='1'/>\
                  <a:blip r:embed='p1'/></wp:anchor></w:drawing></w:r>";
    let old = "<w:r><w:pict><v:shape alt='old'><v:imagedata r:id='p2'/></v:shape></w:pict></w:r>";
    let linked = "<w:r><w:drawing><wp:inline><a:blip r:link='web'/></wp:inline></w:drawing></w:r>";
    let text_box = "<w:txbxContent><w:p><w:r><w:t>A sign</w:t></w:r></w:p></w:txbxContent>";
    let document = format!(
        "<w:document><w:body>
         <w:p><w:r><w:t>Before </w:t></w:r>{}<w:r><w:t> after.</w:t></w:r></w:p>
         <w:p><w:r><w:t>She read</w:t></w:r><w:r><mc:AlternateContent><mc:Choice><w:drawing><wps:txbx>{text_box}</wps:txbx></w:drawing></mc:Choice>\
           <mc:Fallback><w:pict><v:textbox>{text_box}</v:textbox></w:pict></mc:Fallback></mc:AlternateContent></w:r><w:r><w:t> it.</w:t></w:r></w:p>
         <w:p>{beside}<w:r><w:t>Text around it.</w:t></w:r></w:p><w:p>{old}</w:p><w:p>{linked}</w:p>
         <w:p>{}</w:p></w:body></w:document>",
        inline("p1", "The harbour"),
        inline("gone", "")
    );
    let rels = "<Relationships><Relationship Id='p1' Type='x/image' Target='media/a.png'/><Relationship Id='p2' Type='x/image' Target='/word/media/b.jpeg'/>
                <Relationship Id='gone' Type='x/image' Target='media/gone.png'/>
                <Relationship Id='web' Type='x/image' Target='https://a.vn/c.gif' TargetMode='External'/></Relationships>";
    let found = docx::read(&zip(&[
        RELS,
        ("word/document.xml", &document),
        ("word/_rels/document.xml.rels", rels),
        ("word/media/a.png", "one"),
        ("word/media/b.jpeg", "two"),
    ]))
    .unwrap();
    assert_eq!(
        sections(&found)[0].2,
        "p: Before\nimage import:1 column none\np: after.\np: She read it.\np: A sign\nimage import:1 small right\n\
         p: Text around it.\nimage import:2 column none\nimage import:3 column none\n"
    );
    let media: Vec<String> = found.media.iter().map(|media| format!("{} {:?}", media.name, media.source)).collect();
    let bytes = |text: &str| format!("Bytes({:?})", text.as_bytes());
    let want = [
        format!("a.png {}", bytes("one")),
        format!("b.jpeg {}", bytes("two")),
        "c.gif Url(\"https://a.vn/c.gif\")".into(),
    ];
    assert_eq!(media, want);
    assert!(found.sections[0].doc.to_string().contains("\"alt\":\"The harbour\""));
}

#[test]
fn says_what_is_wrong() {
    let read = |files: &[(&str, &str)]| docx::read(&zip(files)).map(|_| ()).unwrap_err();
    assert!(matches!(docx::read(b"hello").unwrap_err(), FormatError::NotDocx));
    assert!(matches!(read(&[("mimetype", "application/epub+zip")]), FormatError::NotDocx));
    // An encrypted document is a container of the older kind.
    let mut locked = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1];
    assert!(matches!(docx::read(&locked).unwrap_err(), FormatError::NotDocx));
    locked.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
    assert!(matches!(docx::read(&locked).unwrap_err(), FormatError::Password));
    let cut = "<w:document><w:body><w:p><w:r><w:t>Half a sen";
    assert!(matches!(read(&[RELS, ("word/document.xml", cut)]), FormatError::Damaged(_)));
    let master = "<w:document><w:body><w:subDoc r:id='1'/></w:body></w:document>";
    let error = read(&[RELS, ("word/document.xml", master)]);
    assert!(matches!(error, FormatError::Scattered));
    assert!(error.to_string().ends_with('.'));
}
