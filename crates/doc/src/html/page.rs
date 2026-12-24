//! A book as one HTML file that needs nothing else.

use super::render::{escape, render};
use super::{HtmlOptions, render_footnotes, url};
use crate::book::Chapter;
use crate::{Book, MediaSource};

const STYLE: &str = include_str!("page.css");

pub(super) fn write(book: &Book, media: &dyn MediaSource) -> String {
    let media_url = |file: &str, _: &str| media.load(file).map(|file| url::to_data(&file.media_type(), &file.bytes));
    let chapters = book.chapters();
    let mut text = String::new();
    let mut notes = 0;
    for (number, chapter) in chapters.iter().enumerate() {
        let rendered = render(
            &chapter.blocks,
            &HtmlOptions {
                media_url: &media_url,
                note_url: &|_| None,
                scene_break: &book.scene_break,
                heading_shift: book.deepest_level() + 1,
                xhtml: false,
                lazy: true,
                footnote_start: notes + 1,
            },
        );
        text.push_str(&format!("<section id=\"s{}\">\n", number + 1));
        if let Some(title) = chapter.title {
            let level = (chapter.level + 1).min(6);
            text.push_str(&format!("<h{level}>{}</h{level}>\n", escape(title)));
        }
        text.push_str(&rendered.html);
        text.push_str(&render_footnotes(&rendered.footnotes, notes + 1));
        text.push_str("</section>\n");
        notes += rendered.footnotes.len();
    }

    let title = escape(&book.title);
    let line = |class: &str, text: &Option<String>| {
        let text = text.as_deref().map(str::trim).filter(|text| !text.is_empty());
        text.map_or_else(String::new, |t| format!("<p class=\"{class}\">{}</p>\n", escape(t)))
    };
    let cover = book.cover.as_deref().and_then(|cover| media_url(cover, "image"));
    let cover = cover.map(|url| format!("<img class=\"cover\" src=\"{url}\" alt=\"\">\n"));
    let author = book
        .author
        .as_deref()
        .map_or_else(String::new, |author| format!("<meta name=\"author\" content=\"{}\">\n", escape(author)));
    format!(
        "<!DOCTYPE html>\n<html lang=\"{language}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n{author}<style>\n{STYLE}body {{ font-family: {fonts}; }}\n</style>\n\
         </head>\n<body>\n<header>\n{cover}<h1>{title}</h1>\n{subtitle}{by}</header>\n\
         {contents}<main>\n{text}</main>\n</body>\n</html>\n",
        language = book.language_tag(),
        fonts = fonts(book),
        cover = cover.unwrap_or_default(),
        subtitle = line("subtitle", &book.subtitle),
        by = line("author", &book.author),
        contents = contents(book, &chapters),
    )
}

/// Faces with Vietnamese letters first, then those of the book's language.
fn fonts(book: &Book) -> String {
    let own = match () {
        _ if book.is_traditional_chinese() => "\"Songti TC\", \"Noto Serif TC\", PMingLiU, ",
        _ if book.is_in("zh") => "\"Songti SC\", \"Noto Serif SC\", SimSun, ",
        _ if book.is_in("ja") => "\"Hiragino Mincho ProN\", \"Yu Mincho\", \"Noto Serif JP\", ",
        _ => "",
    };
    format!("ui-serif, \"Palatino Linotype\", Cambria, \"Noto Serif\", {own}\"Times New Roman\", serif")
}

fn contents(book: &Book, chapters: &[Chapter]) -> String {
    let entries = entries(chapters);
    if entries.iter().map(Entry::count).sum::<usize>() < 2 {
        return String::new();
    }
    let label = book.labels().contents;
    let list = Entry::list(&entries, &|number| format!("#s{}", number + 1));
    format!("<nav aria-label=\"{label}\">\n<h2>{label}</h2>\n{list}</nav>\n")
}

/// A line in a table of contents.
pub(crate) struct Entry<'a> {
    pub title: &'a str,
    /// The number of the chapter, from zero.
    pub chapter: usize,
    pub inner: Vec<Entry<'a>>,
}

/// The titles of a book, nested by level.
pub(crate) fn entries<'a>(chapters: &[Chapter<'a>]) -> Vec<Entry<'a>> {
    fn fill<'a>(titles: &[(usize, u8, &'a str)]) -> Vec<Entry<'a>> {
        let mut out = Vec::new();
        let mut rest = titles;
        while let [(chapter, level, title), after @ ..] = rest {
            let inside = after.iter().take_while(|(_, inner, _)| inner > level).count();
            out.push(Entry { title, chapter: *chapter, inner: fill(&after[..inside]) });
            rest = &after[inside..];
        }
        out
    }
    let titles = chapters.iter().enumerate();
    let titles: Vec<_> = titles.filter_map(|(i, c)| Some((i, c.level, c.title?))).collect();
    fill(&titles)
}

impl Entry<'_> {
    pub fn count(&self) -> usize {
        1 + self.inner.iter().map(Entry::count).sum::<usize>()
    }

    pub fn list(entries: &[Entry], address: &dyn Fn(usize) -> String) -> String {
        let mut out = String::from("<ol>\n");
        for entry in entries {
            let title = escape(entry.title);
            out.push_str(&format!("<li><a href=\"{}\">{title}</a>", address(entry.chapter)));
            if !entry.inner.is_empty() {
                out.push('\n');
                out.push_str(&Entry::list(&entry.inner, address));
            }
            out.push_str("</li>\n");
        }
        out.push_str("</ol>\n");
        out
    }
}
