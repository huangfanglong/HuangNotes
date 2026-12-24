//! A book as an EPUB file.

use std::cell::RefCell;

use crate::book::{Chapter, extension};
use crate::docx::package::PackageWriter;
use crate::html::page::{Entry, entries};
use crate::html::{HtmlOptions, escape, render::render};
use crate::{Book, FormatError, MediaSource};

const STYLE: &str = include_str!("style.css");

/// Paragraphs of Chinese novels all have an indent of two characters.
const CHINESE_STYLE: &str = "section > p:not([style]):not(.scene-break) { text-indent: 2em; }\n";

const CONTAINER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
     <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
     <rootfiles>\n<rootfile full-path=\"EPUB/package.opf\" media-type=\"application/oebps-package+xml\"/>\n\
     </rootfiles>\n</container>\n";

/// A file in the package. Its path is relative to the package document.
struct Item {
    id: String,
    path: String,
    mime: String,
    properties: &'static str,
    bytes: Vec<u8>,
}

/// The pictures, videos and sounds of a book, each file once.
struct Shelf<'a> {
    media: &'a dyn MediaSource,
    /// Hash of the file and its place in `items`, if readers can show it.
    known: Vec<(String, Option<usize>)>,
    items: Vec<Item>,
}

impl Shelf<'_> {
    fn path(&mut self, file: &str) -> Option<String> {
        let known = self.known.iter().find(|(hash, _)| hash == file).map(|(_, item)| *item);
        let item = known.unwrap_or_else(|| {
            let item = self.load(file);
            self.known.push((file.to_owned(), item));
            item
        });
        item.map(|item| self.items[item].path.clone())
    }

    fn load(&mut self, file: &str) -> Option<usize> {
        let loaded = self.media.load(file)?;
        let mime = loaded.media_type();
        // Other types need a second version that every reader knows.
        let is_known = mime.starts_with("video/")
            || matches!(
                &*mime,
                "image/png"
                    | "image/jpeg"
                    | "image/gif"
                    | "image/webp"
                    | "image/svg+xml"
                    | "audio/mpeg"
                    | "audio/mp4"
                    | "audio/ogg"
            );
        if !is_known {
            return None;
        }
        let number = self.items.len() + 1;
        self.items.push(Item {
            id: format!("m{number}"),
            path: format!("media/{number}.{}", extension(&mime)),
            mime,
            properties: "",
            bytes: loaded.bytes,
        });
        Some(number - 1)
    }
}

pub(super) fn write(book: &Book, media: &dyn MediaSource, id: &str, modified: &str) -> Result<Vec<u8>, FormatError> {
    let chapters = book.chapters();
    let title = title(book, &chapters);
    let shelf = RefCell::new(Shelf { media, known: Vec::new(), items: Vec::new() });
    let mut pages: Vec<Item> = Vec::new();
    let mut page = |id: String, path: String, text: String| {
        let mime = "application/xhtml+xml".to_owned();
        pages.push(Item { id, path, mime, properties: "", bytes: text.into_bytes() });
    };

    let cover = book.cover.as_deref().and_then(|cover| shelf.borrow_mut().path(cover));
    if let Some(cover) = &cover {
        let body = format!("<p class=\"cover\"><img src=\"{cover}\" alt=\"{}\" /></p>\n", escape(&title));
        let text = document(book, book.labels().cover, " epub:type=\"cover\"", &body);
        page("cover".into(), "cover.xhtml".into(), text);
        if let Some(item) = shelf.borrow_mut().items.first_mut() {
            item.properties = "cover-image";
        }
    }
    let text = document(book, &title, " epub:type=\"frontmatter\"", &title_page(book, &title));
    page("title".into(), "title.xhtml".into(), text);
    let media_url = |file: &str, _: &str| shelf.borrow_mut().path(file);
    for (number, chapter) in chapters.iter().enumerate() {
        let next = chapters.get(number + 1);
        let is_part = next.is_some_and(|next| next.level > chapter.level);
        let body = chapter_body(book, chapter, is_part, &media_url);
        let name = chapter.title.unwrap_or(&title);
        let text = document(book, name, " epub:type=\"bodymatter\"", &body);
        page(format!("c{}", number + 1), chapter_path(number), text);
    }

    let mut contents = entries(&chapters);
    if contents.is_empty() {
        contents.push(Entry { title: &title, chapter: 0, inner: Vec::new() });
    }
    let first = if chapters.is_empty() { "title.xhtml".into() } else { chapter_path(0) };
    let path = |number: usize| if chapters.is_empty() { first.clone() } else { chapter_path(number) };
    let style = if book.is_in("zh") { format!("{STYLE}{CHINESE_STYLE}") } else { STYLE.to_owned() };
    let item = |id: &str, path: &str, mime: &str, properties, text: String| Item {
        id: id.into(),
        path: path.into(),
        mime: mime.into(),
        properties,
        bytes: text.into_bytes(),
    };
    let id = identifier(id);
    let mut files = vec![
        item("nav", "nav.xhtml", "application/xhtml+xml", "nav", navigation(book, &contents, &path, &first)),
        item("ncx", "toc.ncx", "application/x-dtbncx+xml", "", ncx(&title, &id, &contents, &path)),
        item("css", "style.css", "text/css", "", style),
    ];
    let spine: Vec<String> = pages.iter().map(|page| page.id.clone()).collect();
    files.append(&mut pages);
    let media = shelf.into_inner().items;
    let opf = package_document(book, &title, &id, modified, files.iter().chain(&media), &spine);

    let mut package = PackageWriter::new();
    // Readers look for this at a fixed place, so it is the first and not packed.
    package.store("mimetype", b"application/epub+zip")?;
    package.add("META-INF/container.xml", CONTAINER.as_bytes())?;
    package.add("EPUB/package.opf", opf.as_bytes())?;
    for file in &files {
        package.add(&format!("EPUB/{}", file.path), &file.bytes)?;
    }
    for file in &media {
        package.store(&format!("EPUB/{}", file.path), &file.bytes)?;
    }
    package.finish()
}

fn chapter_path(number: usize) -> String {
    format!("chapter-{:03}.xhtml", number + 1)
}

/// A book has to have a title.
fn title(book: &Book, chapters: &[Chapter]) -> String {
    let own = Some(book.title.trim()).filter(|title| !title.is_empty());
    let other = || chapters.iter().find_map(|chapter| chapter.title);
    own.or_else(other).unwrap_or("…").to_owned()
}

fn identifier(id: &str) -> String {
    let id = id.trim();
    let is_uuid = id.len() == 36
        && id.char_indices().all(|(at, c)| match at {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    if is_uuid { format!("urn:uuid:{id}") } else { id.to_owned() }
}

/// `2026-12-24T10:00:00Z`, whatever comes after the seconds.
fn timestamp(modified: &str) -> String {
    let start = modified.get(..19).unwrap_or("");
    let is_valid = start.len() == 19
        && start.bytes().zip(b"0000-00-00T00:00:00").all(|(byte, like)| match like {
            b'0' => byte.is_ascii_digit(),
            _ => byte == *like,
        });
    format!("{}Z", if is_valid { start } else { "2000-01-01T00:00:00" })
}

fn document(book: &Book, title: &str, kind: &str, body: &str) -> String {
    let language = book.language_tag();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" \
         lang=\"{language}\" xml:lang=\"{language}\">\n<head>\n<title>{}</title>\n\
         <link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\" />\n</head>\n\
         <body{kind}>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

fn title_page(book: &Book, title: &str) -> String {
    let mut out = format!("<section class=\"title-page\" epub:type=\"titlepage\">\n<h1>{}</h1>\n", escape(title));
    for (class, text) in [("subtitle", &book.subtitle), ("author", &book.author)] {
        if let Some(text) = text.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
            out.push_str(&format!("<p class=\"{class}\">{}</p>\n", escape(text)));
        }
    }
    out.push_str("</section>\n");
    out
}

fn chapter_body(
    book: &Book,
    chapter: &Chapter,
    is_part: bool,
    media_url: &dyn Fn(&str, &str) -> Option<String>,
) -> String {
    let kind = if is_part { "part" } else { "chapter" };
    let mut out = match chapter.title {
        Some(title) => format!(
            "<section epub:type=\"{kind}\" role=\"doc-{kind}\" aria-labelledby=\"title\">\n\
             <h{level} class=\"chapter-title\" id=\"title\">{}</h{level}>\n",
            escape(title),
            level = chapter.level.min(6)
        ),
        None => "<section>\n".into(),
    };
    let rendered = render(
        &chapter.blocks,
        &HtmlOptions {
            media_url,
            note_url: &|_| None,
            scene_break: &book.scene_break,
            heading_shift: book.deepest_level(),
            xhtml: true,
            lazy: false,
            footnote_start: 1,
        },
    );
    out.push_str(&rendered.html);
    for (number, note) in (1..).zip(&rendered.footnotes) {
        out.push_str(&format!(
            "<aside epub:type=\"footnote\" role=\"doc-footnote\" id=\"fn{number}\">\
             <p><a href=\"#fnref{number}\" role=\"doc-backlink\">{number}</a> {note}</p></aside>\n"
        ));
    }
    out.push_str("</section>\n");
    out
}

fn navigation(book: &Book, entries: &[Entry], path: &dyn Fn(usize) -> String, first: &str) -> String {
    let label = book.labels().contents;
    let list = Entry::list(entries, path);
    let start = escape(entries.first().map_or(label, |entry| entry.title));
    // Links may lead only to pages in the spine, which this one is not.
    let body = format!(
        "<nav epub:type=\"toc\" role=\"doc-toc\" id=\"toc\">\n<h1>{label}</h1>\n{list}</nav>\n\
         <nav epub:type=\"landmarks\" hidden=\"hidden\">\n<ol>\n\
         <li><a epub:type=\"bodymatter\" href=\"{first}\">{start}</a></li>\n</ol>\n</nav>\n"
    );
    document(book, label, "", &body)
}

/// The table of contents for readers of the older EPUB 2.
fn ncx(title: &str, id: &str, entries: &[Entry], path: &dyn Fn(usize) -> String) -> String {
    fn points(entries: &[Entry], path: &dyn Fn(usize) -> String, order: &mut usize, out: &mut String) -> usize {
        let mut depth = 0;
        for entry in entries {
            *order += 1;
            out.push_str(&format!(
                "<navPoint id=\"p{order}\" playOrder=\"{order}\"><navLabel><text>{}</text></navLabel>\
                 <content src=\"{}\"/>\n",
                escape(entry.title),
                path(entry.chapter)
            ));
            depth = depth.max(1 + points(&entry.inner, path, order, out));
            out.push_str("</navPoint>\n");
        }
        depth
    }
    let mut map = String::new();
    let depth = points(entries, path, &mut 0, &mut map);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n<head>\n\
         <meta name=\"dtb:uid\" content=\"{}\"/>\n<meta name=\"dtb:depth\" content=\"{depth}\"/>\n\
         <meta name=\"dtb:totalPageCount\" content=\"0\"/>\n<meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n\
         </head>\n<docTitle><text>{}</text></docTitle>\n<navMap>\n{map}</navMap>\n</ncx>\n",
        escape(id),
        escape(title)
    )
}

fn package_document<'a>(
    book: &Book,
    title: &str,
    id: &str,
    modified: &str,
    items: impl Iterator<Item = &'a Item>,
    spine: &[String],
) -> String {
    let language = book.language_tag();
    let some = |text: &Option<String>| text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(escape);
    let mut meta = format!(
        "<dc:identifier id=\"book-id\">{}</dc:identifier>\n<dc:title id=\"book-title\">{}</dc:title>\n\
         <meta refines=\"#book-title\" property=\"title-type\">main</meta>\n",
        escape(id),
        escape(title)
    );
    if let Some(subtitle) = some(&book.subtitle) {
        meta.push_str(&format!(
            "<dc:title id=\"book-subtitle\">{subtitle}</dc:title>\n\
             <meta refines=\"#book-subtitle\" property=\"title-type\">subtitle</meta>\n"
        ));
    }
    if let Some(author) = some(&book.author) {
        meta.push_str(&format!(
            "<dc:creator id=\"book-author\">{author}</dc:creator>\n\
             <meta refines=\"#book-author\" property=\"role\" scheme=\"marc:relators\">aut</meta>\n"
        ));
    }
    meta.push_str(&format!("<dc:language>{language}</dc:language>\n"));
    if let Some(description) = some(&book.description) {
        meta.push_str(&format!("<dc:description>{description}</dc:description>\n"));
    }
    meta.push_str(&format!("<meta property=\"dcterms:modified\">{}</meta>\n", timestamp(modified)));

    let mut manifest = String::new();
    let mut has_pictures = false;
    for item in items {
        let properties = match item.properties {
            "" => String::new(),
            properties => format!(" properties=\"{properties}\""),
        };
        if item.properties == "cover-image" {
            // Where older readers look for the cover.
            meta.push_str(&format!("<meta name=\"cover\" content=\"{}\"/>\n", item.id));
        }
        has_pictures |= item.mime.starts_with("image/");
        manifest.push_str(&format!(
            "<item id=\"{}\" href=\"{}\" media-type=\"{}\"{properties}/>\n",
            item.id, item.path, item.mime
        ));
    }
    let mut facts = vec![
        ("accessMode", "textual"),
        ("accessibilityFeature", "tableOfContents"),
        ("accessibilityFeature", "readingOrder"),
        ("accessibilityFeature", "structuralNavigation"),
        ("accessibilityHazard", "unknown"),
    ];
    if has_pictures {
        facts.insert(1, ("accessMode", "visual"));
    }
    for (property, value) in facts {
        meta.push_str(&format!("<meta property=\"schema:{property}\">{value}</meta>\n"));
    }
    let spine: String = spine.iter().map(|id| format!("<itemref idref=\"{id}\"/>\n")).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book-id\" \
         xml:lang=\"{language}\">\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n{meta}</metadata>\n\
         <manifest>\n{manifest}</manifest>\n<spine toc=\"ncx\">\n{spine}</spine>\n</package>\n"
    )
}
