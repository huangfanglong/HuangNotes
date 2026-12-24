//! A book as a Word document.

use std::collections::HashMap;
use std::io::Cursor;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde_json::Value;

use super::DocxStyle;
use super::package::PackageWriter;
use super::parts::{self, LIST_HANG, Layout, NAMESPACES, RELATION, XML, list_indent};
use crate::book::{Chapter, extension, pixels};
use crate::html::{escape, url};
use crate::inline::{Marker, marks};
use crate::text::{block_text, count, count_doc, plain};
use crate::{Book, FormatError, MediaFile, MediaSource, attr, children, kind};

/// Units of a drawing in a twentieth of a point, and in a pixel.
const EMU: i64 = 635;
const EMU_PER_PIXEL: i64 = 9525;

/// Word does not open a file with a wider table.
const MAX_COLUMNS: usize = 63;

pub(super) fn write(book: &Book, media: &dyn MediaSource, style: DocxStyle) -> Result<Vec<u8>, FormatError> {
    let layout = Layout::new(book, style);
    let mut writer = Writer {
        media,
        layout: &layout,
        deepest: book.deepest_level(),
        scene_break: match style {
            DocxStyle::Book => book.scene_break.trim(),
            DocxStyle::Manuscript => "#",
        },
        out: String::new(),
        footnotes: Vec::new(),
        links: Vec::new(),
        lists: Vec::new(),
        pictures: Vec::new(),
        known: HashMap::new(),
        drawings: 0,
        first: true,
        ends_in_table: false,
    };
    // The page number stands at the foot of a book, and beside the names at
    // the head of a manuscript.
    let (margin, margin_part) = match style {
        DocxStyle::Book => ("footer", parts::footer()),
        DocxStyle::Manuscript => ("header", parts::header(book)),
    };
    writer.title_page(book, style);
    for chapter in book.chapters() {
        writer.chapter(&chapter);
    }
    writer.close();
    writer.section(Some(margin));

    let document = format!("{XML}<w:document {NAMESPACES}><w:body>{}</w:body></w:document>", writer.out);
    let mut package = PackageWriter::new();
    let mut add = |name: &str, text: String| package.add(name, text.as_bytes());
    add("[Content_Types].xml", parts::content_types(&writer.extensions(), margin))?;
    add("_rels/.rels", parts::package_relations())?;
    add("docProps/core.xml", parts::core(book))?;
    add("docProps/app.xml", parts::APP.to_owned())?;
    add("word/document.xml", document)?;
    add("word/_rels/document.xml.rels", parts::document_relations(margin, &writer.own_relations()))?;
    add("word/styles.xml", parts::styles(book, style, &layout, writer.deepest))?;
    add("word/settings.xml", parts::settings())?;
    add("word/numbering.xml", parts::numbering(&writer.lists))?;
    add("word/footnotes.xml", parts::footnotes(&writer.footnotes))?;
    add(&format!("word/{margin}.xml"), margin_part)?;
    for (at, picture) in writer.pictures.iter().enumerate() {
        package.store(&format!("word/{}", picture.path(at)), &picture.bytes)?;
    }
    package.finish()
}

struct Picture {
    bytes: Vec<u8>,
    extension: &'static str,
    size: (i64, i64),
}

impl Picture {
    fn path(&self, at: usize) -> String {
        format!("media/image{}.{}", at + 1, self.extension)
    }
}

/// Where a block stands.
#[derive(Clone, Copy)]
struct Place {
    /// The style of paragraphs, or an empty string for that of the body.
    style: &'static str,
    /// Space on the left, and the width that is left for pictures.
    indent: i64,
    width: i64,
    /// How many lists are around.
    lists: usize,
}

/// What a paragraph has apart from its style.
#[derive(Default)]
struct Format<'a> {
    keep_next: bool,
    /// Level and id of its list.
    list: Option<(usize, usize)>,
    /// Space on the left, and how far the first line sticks out.
    indent: Option<(i64, i64)>,
    align: Option<&'a str>,
}

struct Writer<'a> {
    media: &'a dyn MediaSource,
    layout: &'a Layout,
    deepest: u8,
    scene_break: &'a str,
    out: String,
    footnotes: Vec<String>,
    links: Vec<String>,
    /// Level and first number of every numbered list.
    lists: Vec<(usize, u64)>,
    pictures: Vec<Picture>,
    /// Pictures by the hash of their file. `None` for what Word cannot show.
    known: HashMap<String, Option<usize>>,
    drawings: usize,
    /// The next paragraph opens a chapter or a scene.
    first: bool,
    ends_in_table: bool,
}

impl Writer<'_> {
    fn title_page(&mut self, book: &Book, style: DocxStyle) {
        let text = |text: Option<&str>| text.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
        let (title, author) = (text(Some(&book.title)), text(book.author.as_deref()));
        if style == DocxStyle::Manuscript {
            let line = format!("{}\t{}", author.clone().unwrap_or_default(), length(book));
            self.line("WordCount", &line);
        } else if let Some(cover) = book.cover.as_deref()
            && let Some(cover) = self.picture(cover)
        {
            self.open("Figure", Format::default());
            self.draw(cover, "", self.layout.column(), self.layout.height() * 92 / 100);
            self.end();
        }
        if let Some(title) = &title {
            if style == DocxStyle::Book {
                self.page_space(self.layout.drop * 2);
            }
            self.line("Title", title);
        }
        if let Some(subtitle) = text(book.subtitle.as_deref()) {
            self.line("Subtitle", &subtitle);
        }
        if let Some(author) = &author {
            let by = style == DocxStyle::Manuscript && book.is_in("en");
            self.line("Author", &if by { format!("by {author}") } else { author.clone() });
        }
        if !self.out.is_empty() {
            // The pages before the text have no page numbers.
            self.out.push_str("<w:p><w:pPr>");
            self.section(None);
            self.out.push_str("</w:pPr></w:p>");
        }
    }

    /// Ends a section with its page size and what stands in its margin.
    fn section(&mut self, margin: Option<&str>) {
        let Layout { page: (width, height), margin: side, .. } = *self.layout;
        self.out.push_str("<w:sectPr>");
        if let Some(margin) = margin {
            self.out.push_str(&format!("<w:{margin}Reference w:type=\"default\" r:id=\"{margin}\"/>"));
        }
        self.out.push_str(&format!(
            "<w:type w:val=\"nextPage\"/><w:pgSz w:w=\"{width}\" w:h=\"{height}\"/>\
             <w:pgMar w:top=\"{side}\" w:right=\"{side}\" w:bottom=\"{side}\" w:left=\"{side}\" \
             w:header=\"720\" w:footer=\"640\" w:gutter=\"0\"/>"
        ));
        if margin.is_some() {
            self.out.push_str("<w:pgNumType w:start=\"1\"/>");
        }
        self.out.push_str("</w:sectPr>");
    }

    fn chapter(&mut self, chapter: &Chapter) {
        self.close();
        if let Some(title) = chapter.title {
            self.page_space(self.layout.drop);
            self.line(&format!("Heading{}", chapter.level.min(9)), title);
        }
        self.first = true;
        let width = self.layout.column();
        self.blocks(&chapter.blocks, Place { style: "", indent: 0, width, lists: 0 });
    }

    /// Begins a page with empty space.
    fn page_space(&mut self, height: i64) {
        self.out.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"PageSpace\"/>\
             <w:spacing w:line=\"{height}\" w:lineRule=\"exact\"/></w:pPr></w:p>"
        ));
    }

    /// Word joins two tables that touch, and wants a paragraph at the end.
    fn close(&mut self) {
        if std::mem::take(&mut self.ends_in_table) {
            self.out.push_str("<w:p><w:pPr><w:pStyle w:val=\"TableGap\"/></w:pPr></w:p>");
        }
    }

    fn open(&mut self, style: &str, format: Format) {
        self.ends_in_table = false;
        self.out.push_str(&format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>"));
        if format.keep_next {
            self.out.push_str("<w:keepNext/>");
        }
        if let Some((level, list)) = format.list {
            self.out.push_str(&format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>"));
        }
        if let Some((left, hanging)) = format.indent {
            self.out.push_str(&format!("<w:ind w:left=\"{left}\" w:hanging=\"{hanging}\"/>"));
        } else if matches!(format.align, Some("center" | "right")) {
            self.out.push_str("<w:ind w:firstLine=\"0\"/>");
        }
        if let Some(align) = format.align {
            let align = if align == "justify" { "both" } else { align };
            self.out.push_str(&format!("<w:jc w:val=\"{align}\"/>"));
        }
        self.out.push_str("</w:pPr>");
    }

    fn end(&mut self) {
        self.out.push_str("</w:p>");
    }

    fn line(&mut self, style: &str, text: &str) {
        self.open(style, Format::default());
        self.text(text, "");
        self.end();
    }

    fn blocks(&mut self, blocks: &[&Value], place: Place) {
        for block in blocks {
            self.block(block, place);
        }
    }

    fn inner(&mut self, holder: &Value, place: Place) {
        self.blocks(&children(holder).iter().collect::<Vec<_>>(), place);
    }

    fn block(&mut self, block: &Value, place: Place) {
        match kind(block) {
            "paragraph" => self.paragraph(block, place),
            "heading" => {
                let level = attr(block, "level").as_u64().unwrap_or(1).clamp(1, 9) as u8;
                let level = self.deepest.saturating_add(level).min(9);
                self.open(&format!("Heading{level}"), Format { align: align(block), ..Format::default() });
                self.runs(children(block));
                self.end();
                self.first = true;
            }
            "horizontalRule" => {
                let text = self.scene_break;
                self.line("SceneBreak", text);
                self.first = true;
            }
            "blockquote" => self.inner(block, Place { style: "Quote", ..place }),
            "bulletList" | "orderedList" | "taskList" => self.list(block, place),
            "codeBlock" => {
                self.open("HTMLPreformatted", indented(place));
                self.text(&block_text(block), "");
                self.end();
            }
            "table" => self.table(block, place),
            "figure" => self.figure(block, place),
            _ => {}
        }
    }

    fn paragraph(&mut self, block: &Value, place: Place) {
        let first = std::mem::take(&mut self.first);
        let style = match place.style {
            "" if first => "FirstParagraph",
            "" => "BodyText",
            style => style,
        };
        self.open(style, Format { align: align(block), ..indented(place) });
        self.runs(children(block));
        self.end();
    }

    fn list(&mut self, list: &Value, place: Place) {
        let level = place.lists.min(8);
        let id = if kind(list) == "orderedList" {
            let start = attr(list, "start").as_u64().unwrap_or(1).min(30_000);
            self.lists.push((level, start));
            self.lists.len() + 1
        } else {
            1
        };
        let indent = list_indent(level);
        let inside = Place { style: "ListContinue", indent, width: place.width - LIST_HANG, lists: place.lists + 1 };
        for item in children(list) {
            let mut blocks = children(item);
            let (is_task, checked) = (kind(item) == "taskItem", attr(item, "checked") == true);
            // The first paragraph carries the bullet, even if it is empty.
            let first = blocks.first().filter(|block| kind(block) == "paragraph");
            if first.is_some() {
                blocks = &blocks[1..];
            }
            let format = match is_task {
                true => Format { indent: Some((indent, LIST_HANG)), ..Format::default() },
                false => Format { list: Some((level, id)), ..Format::default() },
            };
            self.first = false;
            self.open("ListParagraph", Format { align: first.and_then(align), ..format });
            if is_task {
                let font = "<w:rFonts w:ascii=\"MS Gothic\" w:hAnsi=\"MS Gothic\" w:eastAsia=\"MS Gothic\"/>";
                self.text(if checked { "☑" } else { "☐" }, font);
                self.text(" ", "");
            }
            self.runs(first.map_or(&[], children));
            self.end();
            self.blocks(&blocks.iter().collect::<Vec<_>>(), inside);
        }
    }

    fn table(&mut self, table: &Value, place: Place) {
        let rows = grid(table);
        let columns = rows.iter().map(|row| row.iter().map(Slot::span).sum()).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        if columns > MAX_COLUMNS {
            for row in children(table) {
                let cells: Vec<String> = children(row).iter().map(plain).collect();
                self.line("TableText", &cells.join("\t"));
            }
            return;
        }
        self.close();
        let widths = column_widths(table, columns, place.width);
        self.out.push_str(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/>\
             </w:tblPr><w:tblGrid>",
        );
        for width in &widths {
            self.out.push_str(&format!("<w:gridCol w:w=\"{width}\"/>"));
        }
        self.out.push_str("</w:tblGrid>");
        let is_head = |cell: &Value| kind(cell) == "tableHeader";
        let head = children(table).iter().take_while(|row| children(row).iter().all(is_head)).count();
        for (number, row) in rows.iter().enumerate() {
            self.out.push_str("<w:tr>");
            if number < head {
                self.out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            let mut column = 0;
            for slot in row {
                let span = slot.span();
                let width: i64 = widths[column..].iter().take(span).sum();
                column += span;
                self.out.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>"));
                if span > 1 {
                    self.out.push_str(&format!("<w:gridSpan w:val=\"{span}\"/>"));
                }
                match slot {
                    Slot::Cell { reaches_down: true, .. } => {
                        self.out.push_str("<w:vMerge w:val=\"restart\"/>");
                    }
                    Slot::Under { .. } => self.out.push_str("<w:vMerge/>"),
                    _ => {}
                }
                let cell = if let Slot::Cell { cell, .. } = slot { Some(*cell) } else { None };
                if cell.is_some_and(is_head) {
                    self.out.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EFEFEF\"/>");
                }
                self.out.push_str("</w:tcPr>");
                let start = self.out.len();
                if let Some(cell) = cell {
                    let width = (width - 216).max(400);
                    self.inner(cell, Place { style: "TableText", indent: 0, width, lists: 0 });
                }
                self.close();
                if self.out.len() == start {
                    self.line("TableText", "");
                }
                self.out.push_str("</w:tc>");
            }
            self.out.push_str("</w:tr>");
        }
        self.out.push_str("</w:tbl>");
        self.ends_in_table = true;
    }

    fn figure(&mut self, figure: &Value, place: Place) {
        let file = attr(figure, "file").as_str().unwrap_or("");
        let caption = children(figure);
        let is_picture = !matches!(attr(figure, "media").as_str(), Some("video" | "audio"));
        let picture = if is_picture { self.picture(file) } else { None };
        if let Some(picture) = picture {
            let keep_next = !caption.is_empty();
            self.open("Figure", Format { keep_next, ..Format::default() });
            let width = match attr(figure, "size").as_str() {
                Some("small") => place.width * 45 / 100,
                _ => place.width,
            };
            let alt = attr(figure, "alt").as_str().unwrap_or("");
            self.draw(picture, alt, width, self.layout.height() * 80 / 100);
            self.end();
        }
        // What cannot be shown on paper is named.
        let name = match picture {
            Some(_) => None,
            None => self.media.load(file).map(|file| file.name).filter(|name| !name.is_empty()),
        };
        if caption.is_empty() && name.is_none() {
            return;
        }
        self.open(if picture.is_some() { "Caption" } else { "Media" }, Format::default());
        self.runs(caption);
        if let Some(name) = name {
            self.text(if caption.is_empty() { "" } else { " " }, "");
            self.text(&name, "<w:i/><w:iCs/>");
        }
        self.end();
    }

    /// The number of a picture, if Word can show the file.
    fn picture(&mut self, file: &str) -> Option<usize> {
        if let Some(known) = self.known.get(file) {
            return *known;
        }
        let picture = self.media.load(file).and_then(printable);
        let number = picture.map(|picture| {
            self.pictures.push(picture);
            self.pictures.len() - 1
        });
        self.known.insert(file.to_owned(), number);
        number
    }

    fn draw(&mut self, picture: usize, alt: &str, width: i64, height: i64) {
        self.drawings += 1;
        let id = self.drawings;
        let (own_width, own_height) = self.pictures[picture].size;
        let (own_width, own_height) = (own_width.max(1), own_height.max(1));
        // Down to the space there is, and never beyond the size of the file.
        let cx = (width * EMU).min(height * EMU * own_width / own_height).min(own_width * EMU_PER_PIXEL).max(1);
        let cy = (cx * own_height / own_width).max(1);
        let alt = escape(alt);
        let graphics = "http://schemas.openxmlformats.org/drawingml/2006/main";
        let pictures = "http://schemas.openxmlformats.org/drawingml/2006/picture";
        self.out.push_str(&format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{alt}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"{graphics}\" noChangeAspect=\"1\"/>\
             </wp:cNvGraphicFramePr><a:graphic xmlns:a=\"{graphics}\"><a:graphicData uri=\"{pictures}\">\
             <pic:pic xmlns:pic=\"{pictures}\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"Picture {id}\"/>\
             <pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"image{}\"/><a:stretch><a:fillRect/>\
             </a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/>\
             </a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData>\
             </a:graphic></wp:inline></w:drawing></w:r>",
            picture + 1
        ));
    }

    fn runs(&mut self, nodes: &[Value]) {
        let value = |node: &Value, name: &str, field: &str| {
            let mark = marks(node).iter().find(|mark| kind(mark) == name)?;
            attr(mark, field).as_str().map(str::to_owned)
        };
        let link = |node: &Value| {
            let href = value(node, "link", "href").filter(|href| !href.starts_with("note:"))?;
            url::link(&href, None)
        };
        let ruby = |node: &Value| value(node, "ruby", "rt").filter(|rt| !rt.is_empty());
        let mut rest = nodes;
        while let Some(node) = rest.first() {
            let (href, rt) = (link(node), ruby(node));
            let same = |n: &&Value| link(n) == href && ruby(n) == rt;
            let (now, after) = rest.split_at(rest.iter().take_while(same).count().max(1));
            rest = after;
            if let Some(href) = &href {
                self.links.push(href.clone());
                self.out.push_str(&format!("<w:hyperlink r:id=\"link{}\" w:history=\"1\">", self.links.len()));
            }
            match rt {
                Some(rt) => self.ruby(now, &rt, href.is_some()),
                None => now.iter().for_each(|node| self.run(node, href.is_some())),
            }
            if href.is_some() {
                self.out.push_str("</w:hyperlink>");
            }
        }
    }

    fn run(&mut self, node: &Value, is_link: bool) {
        match kind(node) {
            "text" => self.text(node["text"].as_str().unwrap_or(""), &look(node, is_link)),
            "hardBreak" => self.out.push_str("<w:r><w:br/></w:r>"),
            "footnote" => {
                let text = attr(node, "text").as_str().unwrap_or("").trim();
                self.footnotes.push(if text.is_empty() { " ".into() } else { text.to_owned() });
                self.out.push_str(&format!(
                    "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr>\
                     <w:footnoteReference w:id=\"{}\"/></w:r>",
                    self.footnotes.len()
                ));
            }
            _ => {}
        }
    }

    fn ruby(&mut self, nodes: &[Value], rt: &str, is_link: bool) {
        let size = self.layout.size;
        self.out.push_str(&format!(
            "<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"distributeSpace\"/><w:hps w:val=\"{}\"/>\
             <w:hpsRaise w:val=\"{}\"/><w:hpsBaseText w:val=\"{size}\"/><w:lid w:val=\"ja-JP\"/></w:rubyPr><w:rt>",
            size / 2,
            size * 9 / 10
        ));
        self.text(rt, &format!("<w:sz w:val=\"{}\"/>", size / 2));
        self.out.push_str("</w:rt><w:rubyBase>");
        for node in nodes.iter().filter(|node| kind(node) == "text") {
            self.run(node, is_link);
        }
        self.out.push_str("</w:rubyBase></w:ruby></w:r>");
        for node in nodes.iter().filter(|node| kind(node) != "text") {
            self.run(node, is_link);
        }
    }

    /// A run of text, with tabs and line breaks as elements.
    fn text(&mut self, text: &str, look: &str) {
        if text.is_empty() {
            return;
        }
        self.out.push_str("<w:r>");
        if !look.is_empty() {
            self.out.push_str(&format!("<w:rPr>{look}</w:rPr>"));
        }
        for (number, line) in text.split('\n').enumerate() {
            if number > 0 {
                self.out.push_str("<w:br/>");
            }
            for (number, piece) in line.split('\t').enumerate() {
                if number > 0 {
                    self.out.push_str("<w:tab/>");
                }
                if !piece.is_empty() {
                    self.out.push_str("<w:t xml:space=\"preserve\">");
                    self.out.push_str(&escape(piece));
                    self.out.push_str("</w:t>");
                }
            }
        }
        self.out.push_str("</w:r>");
    }

    fn extensions(&self) -> Vec<&'static str> {
        let mut out: Vec<&str> = self.pictures.iter().map(|picture| picture.extension).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Relations to pictures and links, which the parts of every document do
    /// not have.
    fn own_relations(&self) -> String {
        let mut out = String::new();
        for (at, picture) in self.pictures.iter().enumerate() {
            out.push_str(&format!(
                "<Relationship Id=\"image{}\" Type=\"{RELATION}/image\" Target=\"{}\"/>",
                at + 1,
                picture.path(at)
            ));
        }
        for (at, link) in self.links.iter().enumerate() {
            out.push_str(&format!(
                "<Relationship Id=\"link{}\" Type=\"{RELATION}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                at + 1,
                escape(&url::encode(link))
            ));
        }
        out
    }
}

fn indented(place: Place) -> Format<'static> {
    let indent = (place.indent > 0).then_some((place.indent, 0));
    Format { indent, ..Format::default() }
}

fn align(block: &Value) -> Option<&str> {
    attr(block, "textAlign").as_str().filter(|align| matches!(*align, "center" | "right" | "justify"))
}

/// The properties of a run, in the order that Word asks for.
fn look(node: &Value, is_link: bool) -> String {
    let has = |name: &str| marks(node).iter().any(|mark| kind(mark) == name);
    let mut out = String::new();
    if has("code") {
        out.push_str("<w:rStyle w:val=\"HTMLCode\"/>");
    } else if is_link {
        out.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
    }
    if has("bold") {
        out.push_str("<w:b/><w:bCs/>");
    }
    if has("italic") {
        out.push_str("<w:i/><w:iCs/>");
    }
    if has("strike") {
        out.push_str("<w:strike/>");
    }
    if has("underline") {
        out.push_str("<w:u w:val=\"single\"/>");
    }
    if let Some(mark) = marks(node).iter().find(|mark| kind(mark) == "highlight") {
        let color = Marker::of(mark).color().trim_start_matches('#').to_uppercase();
        out.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{color}\"/>"));
    }
    match () {
        _ if has("superscript") => out.push_str("<w:vertAlign w:val=\"superscript\"/>"),
        _ if has("subscript") => out.push_str("<w:vertAlign w:val=\"subscript\"/>"),
        _ => {}
    }
    out
}

/// "about 90,300 words"
fn length(book: &Book) -> String {
    let titles = book.sections.iter().filter_map(|section| section.title.as_deref());
    let words = titles.map(|title| count(title).words).sum::<u32>()
        + book.sections.iter().map(|section| count_doc(&section.doc).words).sum::<u32>();
    let digits = ((words + 50) / 100 * 100).max(100).to_string();
    let separator = match () {
        _ if ["vi", "de", "es"].iter().any(|language| book.is_in(language)) => ".",
        _ if book.is_in("fr") => "\u{202f}",
        _ => ",",
    };
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            grouped.push_str(separator);
        }
        grouped.push(digit);
    }
    book.labels().length.replace("{}", &grouped)
}

/// A file as a picture that every version of Word can show.
fn printable(file: MediaFile) -> Option<Picture> {
    let mime = file.media_type();
    let size = pixels(&file.bytes).or(file.width.zip(file.height));
    let decode = |bytes: &[u8]| {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        let mut decoder = reader.into_decoder().ok()?;
        let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        // Of an animated picture this is the first frame.
        let mut picture = DynamicImage::from_decoder(decoder).ok()?;
        picture.apply_orientation(turn);
        Some(picture)
    };
    let encode = |picture: DynamicImage, format: ImageFormat, extension: &'static str| {
        let size = (picture.width().into(), picture.height().into());
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).ok()?;
        Some(Picture { bytes: bytes.into_inner(), extension, size })
    };
    match &*mime {
        "image/webp" => return encode(decode(&file.bytes)?, ImageFormat::Png, "png"),
        // Word shows a photo the way it is stored, which can be on its side.
        "image/jpeg" if is_turned(&file.bytes) => {
            let picture = DynamicImage::ImageRgb8(decode(&file.bytes)?.into_rgb8());
            return encode(picture, ImageFormat::Jpeg, "jpg");
        }
        "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/tiff" | "image/x-emf" | "image/x-wmf" => {}
        _ => return None,
    }
    let (width, height) = size?;
    let size = (width.into(), height.into());
    Some(Picture { bytes: file.bytes, extension: extension(&mime), size })
}

fn is_turned(jpeg: &[u8]) -> bool {
    let reader = ImageReader::with_format(Cursor::new(jpeg), ImageFormat::Jpeg);
    let turn = reader.into_decoder().and_then(|mut decoder| decoder.orientation());
    turn.is_ok_and(|turn| turn != Orientation::NoTransforms)
}

/// A place in the grid of a table.
enum Slot<'a> {
    Cell {
        cell: &'a Value,
        span: usize,
        reaches_down: bool,
    },
    /// Covered by a cell further up.
    Under {
        span: usize,
    },
    Empty,
}

impl Slot<'_> {
    fn span(&self) -> usize {
        match self {
            Slot::Cell { span, .. } | Slot::Under { span } => *span,
            Slot::Empty => 1,
        }
    }
}

/// Lays out the cells of a table. Every row comes out equally wide.
fn grid(table: &Value) -> Vec<Vec<Slot<'_>>> {
    let span = |cell: &Value, name: &str| attr(cell, name).as_u64().unwrap_or(1).clamp(1, 100) as usize;
    let mut rows: Vec<Vec<Slot>> = Vec::new();
    // Rows still to cover and width, by the column where a cell begins.
    let mut reaching: HashMap<usize, (usize, usize)> = HashMap::new();
    let count = children(table).len();
    for (number, row) in children(table).iter().enumerate() {
        let mut cells = children(row).iter();
        let mut out = Vec::new();
        let mut column = 0;
        loop {
            if let Some((left, width)) = reaching.get_mut(&column).filter(|(left, _)| *left > 0) {
                *left -= 1;
                out.push(Slot::Under { span: *width });
                column += *width;
                continue;
            }
            let Some(cell) = cells.next() else {
                // Nothing more in this row, unless a cell reaches in further on.
                let more = reaching.iter().any(|(&at, (left, _))| at > column && *left > 0);
                if !more {
                    break;
                }
                out.push(Slot::Empty);
                column += 1;
                continue;
            };
            let next = reaching.iter().filter(|(at, (left, _))| **at > column && *left > 0);
            let room = next.map(|(&at, _)| at - column).min().unwrap_or(usize::MAX);
            let width = span(cell, "colspan").min(room);
            let down = span(cell, "rowspan").min(count - number);
            reaching.insert(column, (down - 1, width));
            out.push(Slot::Cell { cell, span: width, reaches_down: down > 1 });
            column += width;
        }
        rows.push(out);
    }
    let widest = rows.iter().map(|row| row.iter().map(Slot::span).sum::<usize>()).max().unwrap_or(0);
    for row in &mut rows {
        let missing = widest - row.iter().map(Slot::span).sum::<usize>();
        row.extend((0..missing).map(|_| Slot::Empty));
    }
    rows
}

/// The width of each column: as in the editor if all are known, else equal.
fn column_widths(table: &Value, columns: usize, width: i64) -> Vec<i64> {
    let first = children(table).first().map_or(&[][..], children);
    let known: Vec<i64> = first
        .iter()
        .flat_map(|cell| attr(cell, "colwidth").as_array().into_iter().flatten())
        .filter_map(|width| width.as_i64().filter(|width| (1..10_000).contains(width)))
        .collect();
    let all: i64 = known.iter().sum();
    if known.len() == columns {
        return known.iter().map(|own| (own * width / all).max(200)).collect();
    }
    vec![(width / columns as i64).max(200); columns]
}
