//! The parts of a document that are the same for every book, or nearly.

use super::DocxStyle;
use crate::Book;
use crate::html::escape;

pub(super) const NAMESPACES: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
     xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"";

pub(super) const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Lengths are in twentieths of a point, 1440 to the inch.
pub(super) struct Layout {
    pub page: (i64, i64),
    pub margin: i64,
    /// Font size in half points.
    pub size: i64,
    line: i64,
    indent: i64,
    font: &'static str,
    /// Space above the title of a chapter.
    pub drop: i64,
    /// Every paragraph has an indent, also the first of a scene.
    pub always_indent: bool,
}

impl Layout {
    pub fn new(book: &Book, style: DocxStyle) -> Self {
        let is_chinese = book.is_in("zh");
        if style == DocxStyle::Book {
            // Six by nine inches, a common size for novels.
            return Self {
                page: (8640, 12_960),
                margin: 1150,
                size: 22,
                line: 300,
                indent: if is_chinese { 440 } else { 340 },
                font: "Cambria",
                drop: 1600,
                always_indent: is_chinese,
            };
        }
        let tag = book.language_tag().to_ascii_lowercase();
        let page = if matches!(&*tag, "en" | "en-us" | "en-ca") { (12_240, 15_840) } else { (11_906, 16_838) };
        Self {
            page,
            margin: 1440,
            size: 24,
            line: 480,
            indent: 720,
            font: "Times New Roman",
            // A third of the way down the page.
            drop: page.1 / 3 - 1440,
            always_indent: true,
        }
    }

    /// Width of the text.
    pub fn column(&self) -> i64 {
        self.page.0 - 2 * self.margin
    }

    /// Height of the text.
    pub fn height(&self) -> i64 {
        self.page.1 - 2 * self.margin
    }
}

/// `chapters` is how many heading levels start on a new page.
pub(super) fn styles(book: &Book, style: DocxStyle, layout: &Layout, chapters: u8) -> String {
    let is_book = style == DocxStyle::Book;
    let (asian, asian_tag) = match () {
        _ if book.is_traditional_chinese() => ("PMingLiU", "zh-TW"),
        _ if book.is_in("ja") => ("MS Mincho", "ja-JP"),
        _ if book.is_in("ko") => ("Batang", "ko-KR"),
        _ => ("SimSun", "zh-CN"),
    };
    let tag = match book.language_tag() {
        "en" => "en-US",
        "vi" => "vi-VN",
        "ja" => "ja-JP",
        "ko" => "ko-KR",
        tag if book.is_in("zh") && !tag.contains("TW") => asian_tag,
        tag => tag,
    };
    let Layout { size, line, indent, font, .. } = *layout;
    let mut out = format!(
        "{XML}<w:styles {NAMESPACES}><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:eastAsia=\"{asian}\" w:cs=\"Times New Roman\"/>\
         <w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>\
         <w:lang w:val=\"{tag}\" w:eastAsia=\"{asian_tag}\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault>\
         <w:pPrDefault><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{line}\" w:lineRule=\"auto\"/>\
         </w:pPr></w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
         <w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\">\
         <w:name w:val=\"Default Paragraph Font\"/><w:uiPriority w:val=\"1\"/><w:semiHidden/></w:style>\
         <w:style w:type=\"numbering\" w:default=\"1\" w:styleId=\"NoList\"><w:name w:val=\"No List\"/><w:semiHidden/></w:style>\
         <w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:semiHidden/>\
         <w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/>\
         <w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/>\
         </w:tblCellMar></w:tblPr></w:style>"
    );
    let mut paragraph = |id: &str, name: &str, base: &str, next: &str, pr: &str, run: &str| {
        let next = if next.is_empty() { String::new() } else { format!("<w:next w:val=\"{next}\"/>") };
        let run = if run.is_empty() { String::new() } else { format!("<w:rPr>{run}</w:rPr>") };
        out.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/>\
             <w:basedOn w:val=\"{base}\"/>{next}<w:qFormat/><w:pPr>{pr}</w:pPr>{run}</w:style>"
        ));
    };
    let first = if layout.always_indent { indent } else { 0 };
    paragraph("BodyText", "Body Text", "Normal", "", &format!("<w:ind w:firstLine=\"{indent}\"/>"), "");
    paragraph(
        "FirstParagraph",
        "First Paragraph",
        "BodyText",
        "BodyText",
        &format!("<w:ind w:firstLine=\"{first}\"/>"),
        "",
    );
    let centred = "<w:jc w:val=\"center\"/>";
    let scale = |percent: i64| {
        let size = if is_book { size * percent / 100 } else { size };
        format!("<w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>")
    };
    for level in 1..=9u8 {
        let is_chapter = level <= chapters;
        let (before, after, line) = match (is_chapter, is_book) {
            (true, true) => (0, 700, 264),
            (true, false) => (0, 480, 480),
            (false, true) => (320, 160, 264),
            (false, false) => (0, 0, 480),
        };
        let align = if is_chapter { centred } else { "" };
        let percent = match (is_chapter, level) {
            (true, 1) => 164,
            (true, _) => 146,
            (false, _) => 110,
        };
        let bold = if is_book && !is_chapter { "<w:b/><w:bCs/>" } else { "" };
        paragraph(
            &format!("Heading{level}"),
            &format!("heading {level}"),
            "Normal",
            "FirstParagraph",
            &format!(
                "<w:keepNext/><w:spacing w:before=\"{before}\" w:after=\"{after}\" w:line=\"{line}\" w:lineRule=\"auto\"/>\
                 {align}<w:outlineLvl w:val=\"{}\"/>",
                level - 1
            ),
            &format!("{bold}{}", scale(percent)),
        );
    }
    let spaced = |before: i64, after: i64, line: i64| {
        format!("<w:spacing w:before=\"{before}\" w:after=\"{after}\" w:line=\"{line}\" w:lineRule=\"auto\"/>")
    };
    // Word drops the space above a paragraph that is the first on its page, so
    // chapters begin with an empty line of that height.
    paragraph("PageSpace", "Page Space", "Normal", "", "<w:keepNext/><w:pageBreakBefore/>", "");
    let title_drop = if is_book { 0 } else { layout.page.1 / 2 - 2940 };
    paragraph(
        "Title",
        "Title",
        "Normal",
        "Author",
        &format!("{}{centred}", spaced(title_drop, 240, line)),
        &scale(236),
    );
    paragraph("Subtitle", "Subtitle", "Normal", "Author", &format!("{}{centred}", spaced(0, 240, line)), &scale(127));
    paragraph("Author", "Author", "Normal", "", &format!("{}{centred}", spaced(240, 0, line)), &scale(118));
    paragraph(
        "WordCount",
        "Word Count",
        "Normal",
        "",
        &format!("<w:tabs><w:tab w:val=\"right\" w:pos=\"{}\"/></w:tabs>{}", layout.column(), spaced(0, 0, 240)),
        "",
    );
    let gap = if is_book { line } else { 0 };
    paragraph(
        "SceneBreak",
        "Scene Break",
        "Normal",
        "FirstParagraph",
        &format!("<w:keepNext/>{}{centred}", spaced(gap, gap, line)),
        "",
    );
    let sides = "<w:ind w:left=\"480\" w:right=\"480\"/>";
    paragraph("Quote", "Quote", "Normal", "", &format!("{}{sides}", spaced(80, 80, line)), "");
    paragraph("Figure", "Figure", "Normal", "Caption", &format!("{}{centred}", spaced(240, 120, 240)), "");
    paragraph("Caption", "caption", "Normal", "BodyText", &format!("{}{centred}", spaced(0, 240, 252)), &scale(90));
    // Not a caption: that would belong to the picture before it.
    paragraph("Media", "Media", "Normal", "BodyText", &format!("{}{centred}", spaced(240, 240, 252)), &scale(90));
    paragraph("ListParagraph", "List Paragraph", "Normal", "", "", "");
    paragraph("ListContinue", "List Continue", "Normal", "", "", "");
    paragraph("TableText", "Table Text", "Normal", "", &spaced(40, 40, 252), &scale(94));
    paragraph("TableGap", "Table Gap", "Normal", "", &spaced(0, 0, 240), "");
    paragraph(
        "HTMLPreformatted",
        "HTML Preformatted",
        "Normal",
        "",
        &spaced(160, 160, 252),
        &format!("<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/><w:noProof/>{}", scale(86)),
    );
    paragraph("FootnoteText", "footnote text", "Normal", "", &spaced(0, 40, 240), &scale(82));
    paragraph("Header", "header", "Normal", "", &spaced(0, 0, 240), "");
    paragraph("Footer", "footer", "Normal", "", &format!("{}{centred}", spaced(0, 0, 240)), &scale(82));
    out.push_str(
        "<w:style w:type=\"character\" w:styleId=\"FootnoteReference\"><w:name w:val=\"footnote reference\"/>\
         <w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/>\
         <w:rPr><w:u w:val=\"single\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"HTMLCode\"><w:name w:val=\"HTML Code\"/>\
         <w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/></w:rPr></w:style>\
         <w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:basedOn w:val=\"TableNormal\"/>\
         <w:tblPr><w:tblBorders>",
    );
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        out.push_str(&format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"A0A0A0\"/>"));
    }
    out.push_str("</w:tblBorders></w:tblPr></w:style></w:styles>");
    out
}

/// Bullets are list 1. Every numbered list has a list of its own, so that it
/// begins at its own number: `starts` holds level and first number.
pub(super) fn numbering(starts: &[(usize, u64)]) -> String {
    let mut out = format!("{XML}<w:numbering {NAMESPACES}>");
    for (id, is_bullet) in [(0, true), (1, false)] {
        out.push_str(&format!(
            "<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"
        ));
        for level in 0..9 {
            let (format, text) = match is_bullet {
                true => ("bullet", ["•", "◦", "▪"][level % 3].to_owned()),
                false => ("decimal", format!("%{}.", level + 1)),
            };
            out.push_str(&format!(
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/>\
                 <w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/>\
                 <w:pPr><w:ind w:left=\"{}\" w:hanging=\"{LIST_HANG}\"/></w:pPr></w:lvl>",
                list_indent(level)
            ));
        }
        out.push_str("</w:abstractNum>");
    }
    out.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>");
    for (at, (level, start)) in starts.iter().enumerate() {
        out.push_str(&format!(
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"{level}\">\
             <w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>",
            at + 2
        ));
    }
    out.push_str("</w:numbering>");
    out
}

pub(super) const LIST_HANG: i64 = 360;

/// Where the text of a list entry begins.
pub(super) fn list_indent(level: usize) -> i64 {
    480 + 400 * level as i64
}

pub(super) fn settings() -> String {
    format!(
        "{XML}<w:settings {NAMESPACES}><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"720\"/>\
         <w:characterSpacingControl w:val=\"doNotCompress\"/>\
         <w:footnotePr><w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/></w:footnotePr>\
         <w:compat><w:compatSetting w:name=\"compatibilityMode\" \
         w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
    )
}

pub(super) fn footnotes(texts: &[String]) -> String {
    let mut out = format!("{XML}<w:footnotes {NAMESPACES}>");
    for (id, kind) in [(-1, "separator"), (0, "continuationSeparator")] {
        out.push_str(&format!(
            "<w:footnote w:type=\"{kind}\" w:id=\"{id}\"><w:p><w:pPr><w:spacing w:line=\"240\" w:lineRule=\"auto\"/>\
             </w:pPr><w:r><w:{kind}/></w:r></w:p></w:footnote>"
        ));
    }
    for (at, text) in texts.iter().enumerate() {
        out.push_str(&format!("<w:footnote w:id=\"{}\">", at + 1));
        for (line, text) in text.lines().enumerate() {
            let sign = match line {
                0 => "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteRef/></w:r>",
                _ => "",
            };
            let gap = if line == 0 { " " } else { "" };
            out.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"FootnoteText\"/></w:pPr>{sign}\
                 <w:r><w:t xml:space=\"preserve\">{gap}{}</w:t></w:r></w:p>",
                escape(text)
            ));
        }
        out.push_str("</w:footnote>");
    }
    out.push_str("</w:footnotes>");
    out
}

const PAGE_NUMBER: &str = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
     <w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
     <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r>\
     <w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";

/// "Author / TITLE / 12"
pub(super) fn header(book: &Book) -> String {
    let author = book.author.as_deref().unwrap_or("").trim();
    let names = [author.to_owned(), book.title.trim().to_uppercase()];
    let names: String =
        names.iter().filter(|name| !name.is_empty()).map(|name| format!("{} / ", escape(name))).collect();
    format!(
        "{XML}<w:hdr {NAMESPACES}><w:p><w:pPr><w:pStyle w:val=\"Header\"/><w:jc w:val=\"right\"/></w:pPr>\
         <w:r><w:t xml:space=\"preserve\">{names}</w:t></w:r>{PAGE_NUMBER}</w:p></w:hdr>"
    )
}

pub(super) fn footer() -> String {
    format!("{XML}<w:ftr {NAMESPACES}><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>{PAGE_NUMBER}</w:p></w:ftr>")
}

pub(super) fn core(book: &Book) -> String {
    let field = |name: &str, value: Option<&str>| {
        let value = value.map(str::trim).filter(|value| !value.is_empty());
        value.map_or_else(String::new, |value| format!("<dc:{name}>{}</dc:{name}>", escape(value)))
    };
    format!(
        "{XML}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{}{}{}{}</cp:coreProperties>",
        field("title", Some(&book.title)),
        field("creator", book.author.as_deref()),
        field("description", book.description.as_deref()),
        field("language", Some(book.language_tag())),
    )
}

pub(super) const APP: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
     <Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\
     <Application>HuangNotes</Application></Properties>";

pub(super) const RELATION: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn relations(entries: &str) -> String {
    format!(
        "{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         {entries}</Relationships>"
    )
}

pub(super) fn package_relations() -> String {
    relations(&format!(
        "<Relationship Id=\"document\" Type=\"{RELATION}/officeDocument\" Target=\"word/document.xml\"/>\
         <Relationship Id=\"app\" Type=\"{RELATION}/extended-properties\" Target=\"docProps/app.xml\"/>\
         <Relationship Id=\"core\" Target=\"docProps/core.xml\" \
         Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\"/>"
    ))
}

/// `margin` is the part for the head or foot of the pages. Its id is its name.
pub(super) fn document_relations(margin: &str, others: &str) -> String {
    let parts = ["styles", "settings", "numbering", "footnotes", margin];
    let entries: String = parts
        .iter()
        .map(|part| format!("<Relationship Id=\"{part}\" Type=\"{RELATION}/{part}\" Target=\"{part}.xml\"/>"))
        .collect();
    relations(&(entries + others))
}

/// Content types for the parts above and for pictures with these extensions.
pub(super) fn content_types(pictures: &[&str], margin: &str) -> String {
    let mut out = format!(
        "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>"
    );
    for (extension, kind) in [
        ("png", "png"),
        ("jpg", "jpeg"),
        ("gif", "gif"),
        ("bmp", "bmp"),
        ("tif", "tiff"),
        ("emf", "x-emf"),
        ("wmf", "x-wmf"),
    ] {
        if pictures.contains(&extension) {
            out.push_str(&format!("<Default Extension=\"{extension}\" ContentType=\"image/{kind}\"/>"));
        }
    }
    let word = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    for (part, kind) in [
        ("document", "document.main"),
        ("styles", "styles"),
        ("settings", "settings"),
        ("numbering", "numbering"),
        ("footnotes", "footnotes"),
        (margin, margin),
    ] {
        out.push_str(&format!("<Override PartName=\"/word/{part}.xml\" ContentType=\"{word}.{kind}+xml\"/>"));
    }
    out.push_str(
        "<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\
         </Types>",
    );
    out
}
