//! What notes are called on boards, and their icons.

use huangnotes_base::types::{Found, GraphNode, Kind};

pub fn name_of(title: &str, locked: bool) -> &str {
    match title {
        _ if locked => "Protected note",
        "" => "Untitled",
        _ => title,
    }
}

pub fn name(note: &GraphNode) -> &str {
    name_of(&note.title, note.locked)
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Root => "",
        Kind::Text => "Note",
        Kind::Book => "Book",
        Kind::Sheet => "Spreadsheet",
        Kind::Mindmap => "Mind map",
        Kind::Sketch => "Sketch",
        Kind::Map => "Relation map",
    }
}

fn kind_icon(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Book => Some("book"),
        Kind::Sheet => Some("table"),
        Kind::Mindmap => Some("tree-structure"),
        Kind::Sketch => Some("scribble-loop"),
        Kind::Map => Some("graph"),
        Kind::Root | Kind::Text => None,
    }
}

/// The icon of a note, or none for an ordinary page of text.
pub fn note_icon(kind: Kind, own: Option<&str>) -> Option<&str> {
    own.or(kind_icon(kind))
}

/// Its icon on a board, where a lock takes the place of its own.
pub fn board_icon(note: &GraphNode) -> Option<&str> {
    if note.locked { Some("lock-simple") } else { note_icon(note.kind, note.icon.as_deref()) }
}

/// The icon in a list, where an ordinary page has one too.
pub fn list_icon(kind: Kind, own: Option<&str>, holds: bool) -> &str {
    note_icon(kind, own).unwrap_or(if holds { "folder" } else { "file-text" })
}

pub fn found_icon(note: &Found) -> &str {
    list_icon(note.kind, note.icon.as_deref(), note.has_children)
}
