//! The icons of notes.

use huangnotes_base::types::{Found, Kind, Row, Trashed};

/// The icon for a note, or none for an ordinary page of text.
pub fn note_icon(kind: Kind, own: Option<&str>) -> Option<String> {
    let of_kind = match kind {
        Kind::Root | Kind::Text => None,
        Kind::Book => Some("book"),
        Kind::Sheet => Some("table"),
        Kind::Mindmap => Some("tree-structure"),
        Kind::Sketch => Some("scribble-loop"),
        Kind::Map => Some("graph"),
    };
    own.or(of_kind).map(str::to_owned)
}

/// The icon of a note in a list, where an ordinary page has one too.
pub fn list_icon(kind: Kind, own: Option<&str>, holds: bool) -> String {
    note_icon(kind, own).unwrap_or_else(|| if holds { "folder" } else { "file-text" }.into())
}

/// A lock takes the place of its own.
pub fn row_icon(row: &Row) -> String {
    match (row.protected, row.locked) {
        (true, true) => "lock-simple".into(),
        (true, false) => "lock-simple-open".into(),
        _ => list_icon(row.kind, row.icon.as_deref(), row.has_children),
    }
}

pub fn found_icon(note: &Found) -> String {
    list_icon(note.kind, note.icon.as_deref(), note.has_children)
}

pub fn trashed_icon(note: &Trashed) -> String {
    list_icon(note.kind, None, false)
}
