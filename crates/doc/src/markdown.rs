//! Markdown: CommonMark with tables, footnotes, task lists and strikethrough.
//! What Markdown has no signs for is written as inline HTML.

use serde_json::Value;

use crate::{Book, Imported, ImportedMedia};

mod parse;
mod prose;
mod render;

/// Renders a document. `media_path` gives the path of a file or `None` to
/// leave it out and keep the caption, `note_url` the address of a note.
pub fn render(
    doc: &Value,
    media_path: &dyn Fn(&str) -> Option<String>,
    note_url: &dyn Fn(&str) -> Option<String>,
) -> String {
    render::document(doc, media_path, note_url)
}

/// The whole book in one file, its title and author in front matter.
pub fn write(book: &Book, media_path: &dyn Fn(&str) -> Option<String>) -> String {
    render::book(book, media_path)
}

/// One document, not split. Front matter is left out. The address of a picture
/// is as the file has it: often relative, and with `%20` for a space.
pub fn parse(markdown: &str) -> (Value, Vec<ImportedMedia>) {
    parse::document(markdown)
}

/// The same, split into sections at its headings.
pub fn read(markdown: &str) -> Imported {
    parse::read(markdown)
}
