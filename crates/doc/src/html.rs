//! HTML: the text of web pages and clipboards in, books and note pages out.

use serde_json::Value;

use crate::{Book, Imported, ImportedMedia, MediaSource, children, outline};
use css::Sheet;
use dom::{Dom, Id};
use notes::Page;
use outline::media::Media;
use parse::Reader;

pub(crate) mod css;
pub(crate) mod dom;
pub(crate) mod notes;
pub(crate) mod page;
pub(crate) mod parse;
pub(crate) mod render;
pub(crate) mod url;

pub(crate) use css::highlight;
pub(crate) use parse::joins;
pub(crate) use render::escape;

pub struct HtmlOptions<'a> {
    /// (file hash, media kind) -> URL. `None` leaves the media out and keeps
    /// the caption.
    pub media_url: &'a dyn Fn(&str, &str) -> Option<String>,
    /// Note id -> URL. `None` renders the link's text only.
    pub note_url: &'a dyn Fn(&str) -> Option<String>,
    /// Text for a scene break. Empty for blank space.
    pub scene_break: &'a str,
    /// Heading level n renders as h(n + shift), at most h6.
    pub heading_shift: u8,
    /// Well-formed XHTML for EPUB.
    pub xhtml: bool,
    /// Pictures and videos load when they come near the screen.
    pub lazy: bool,
    /// Number of the first footnote.
    pub footnote_start: usize,
}

pub struct Rendered {
    pub html: String,
    /// The text of each footnote as escaped HTML. Number n is referred to by a
    /// link to `#fn<n>`, which has the id `fnref<n>`.
    pub footnotes: Vec<String>,
}

/// Renders a document. Only what the document format knows is written, and
/// links lead to `http`, `https`, `mailto` or what `note_url` returns.
pub fn render(doc: &Value, options: &HtmlOptions) -> Rendered {
    render::render(&children(doc).iter().collect::<Vec<_>>(), options)
}

/// The footnotes of a rendered page as a list to put at its end. `start` is
/// the number of the first one.
pub fn render_footnotes(footnotes: &[String], start: usize) -> String {
    if footnotes.is_empty() {
        return String::new();
    }
    let mut out = format!("<section class=\"footnotes\" role=\"doc-endnotes\">\n<hr>\n<ol start=\"{start}\">\n");
    for (number, text) in (start..).zip(footnotes) {
        out.push_str(&format!(
            "<li id=\"fn{number}\"><p>{text} \
             <a href=\"#fnref{number}\" role=\"doc-backlink\">↩</a></p></li>\n"
        ));
    }
    out.push_str("</ol>\n</section>\n");
    out
}

/// The whole book in one file, with its media, a table of contents and styles.
pub fn write(book: &Book, media: &dyn MediaSource) -> String {
    page::write(book, media)
}

/// Any web page, pasted fragment or `.html` file. One document, not split.
/// Figures carry `import:<key>` in `file`, like those of `read`.
pub fn parse(html: &str) -> (Value, Vec<ImportedMedia>) {
    let (blocks, found) = import(html);
    (outline::document(blocks), found.media)
}

/// The same, split into sections at its headings.
pub fn read(html: &str) -> Imported {
    let (blocks, found) = import(html);
    outline::split(blocks, found)
}

/// The blocks of a page that is text from top to bottom.
pub(crate) fn import_body(html: &str) -> (Vec<Value>, Media) {
    let page = Page::new(String::new(), Dom::parse(html, false));
    let notes = notes::find(std::slice::from_ref(&page)).pop().unwrap_or_default();
    let mut media = Media::default();
    let blocks = Reader::new(&page, &notes, &mut media, None).blocks(Dom::ROOT);
    (blocks, media)
}

fn import(html: &str) -> (Vec<Value>, Imported) {
    // The Windows clipboard puts a few lines about offsets before the markup.
    let start = if html.starts_with("Version:") { html.find('<').unwrap_or(0) } else { 0 };
    let page = Page::new(String::new(), Dom::parse(&html[start..], false));
    let dom = &page.dom;
    let title = dom.find(Dom::ROOT, "title").map(|id| dom.content(id));
    let author = dom
        .descendants(Dom::ROOT)
        .find(|&id| dom.name(id) == "meta" && dom.attr(id, "name").is_some_and(|n| n.eq_ignore_ascii_case("author")));
    let author = author.and_then(|id| dom.attr(id, "content")).map(str::to_owned);
    let notes = notes::find(std::slice::from_ref(&page)).pop().unwrap_or_default();
    let mut media = Media::default();
    let blocks = Reader::new(&page, &notes, &mut media, None).blocks(main_part(dom));
    (blocks, Imported { title, author, media: media.found, ..Imported::default() })
}

impl Page {
    fn new(path: String, dom: Dom) -> Self {
        let mut sheet = Sheet::default();
        for id in dom.descendants(Dom::ROOT).filter(|&id| dom.name(id) == "style") {
            sheet.add(&dom.content(id));
        }
        Page { path, dom, sheet: sheet.into() }
    }
}

/// The element that holds the text of a page: the article where there is one,
/// without the menus and comments around it. Chapters can be articles too, so
/// nothing that reads like text may stay outside.
fn main_part(dom: &Dom) -> Id {
    let mut part = dom.find(Dom::ROOT, "body").unwrap_or(Dom::ROOT);
    for role in ["main", "article"] {
        let fits = |&id: &Id| dom.name(id) == role || dom.attr(id, "role") == Some(role);
        let weighed = dom.descendants(part).filter(fits).map(|id| (prose(dom, id, None), id));
        let Some((inside, id)) = weighed.max() else { continue };
        let others = dom.descendants(part).filter(fits).filter(|&other| !is_within(dom, other, id));
        let has_equal = others.map(|other| prose(dom, other, Some(id))).any(|length| length > 200);
        if !has_equal && prose(dom, part, Some(id)) * 5 < inside {
            part = id;
        }
    }
    part
}

/// The length of the text in an element, apart from `except`, links, and what
/// pages have around their text.
fn prose(dom: &Dom, id: Id, except: Option<Id>) -> usize {
    if except == Some(id) {
        return 0;
    }
    if let Some(text) = dom.text(id) {
        return text.trim().len();
    }
    let holds_it = except.is_some_and(|except| is_within(dom, except, id));
    if !holds_it && is_furniture(dom, id) {
        return 0;
    }
    dom.children(id).iter().map(|&child| prose(dom, child, except)).sum()
}

fn is_within(dom: &Dom, id: Id, outer: Id) -> bool {
    std::iter::successors(Some(id), |&id| dom.parent(id)).any(|id| id == outer)
}

fn is_furniture(dom: &Dom, id: Id) -> bool {
    const NAMES: &[&str] = &[
        "comment",
        "comments",
        "respond",
        "related",
        "recommended",
        "sidebar",
        "widget",
        "share",
        "sharing",
        "social",
        "promo",
        "teaser",
        "newsletter",
        "subscribe",
        "cookie",
        "consent",
        "breadcrumb",
        "breadcrumbs",
        "menu",
        "footer",
    ];
    let named = |name: &str| {
        let words = dom.attr(id, name).unwrap_or("").split(|c: char| !c.is_ascii_alphabetic());
        words.into_iter().any(|word| NAMES.iter().any(|name| name.eq_ignore_ascii_case(word)))
    };
    matches!(
        dom.name(id),
        "nav"
            | "aside"
            | "header"
            | "footer"
            | "form"
            | "button"
            | "select"
            | "script"
            | "style"
            | "noscript"
            | "template"
    ) || dom.name(id) == "a" && dom.attr(id, "href").is_some()
        || named("class")
        || named("id")
}
