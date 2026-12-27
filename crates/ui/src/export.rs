//! Exports of notes that the interface knows better than the core.

use huangnotes_base::types::{Kind, Note};
use huangnotes_base::{api, attempt, with};
use serde_json::json;

use crate::editors;
use crate::files::save_text;
use crate::state::session;

/// What a note of this kind becomes, for the menu. Texts and books have a dialog of
/// their own.
pub fn drawn_as(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Sheet => Some("Export as CSV"),
        Kind::Mindmap => Some("Export as a picture"),
        _ => None,
    }
}

/// The title as the name of a file, without the characters that Windows doesn't allow.
fn file_name(title: &str) -> String {
    let name = title.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " ");
    let name = name.trim();
    if name.is_empty() { "Untitled".into() } else { name.into() }
}

pub fn export_drawn(id: String) {
    attempt(async move {
        session::flush_all().await;
        let note: Note = api::call("note.get", json!({ "id": id })).await?;
        let Some(content) = note.content else { return Ok(()) };
        let name = file_name(&note.title);
        let saved = match note.kind {
            // Without the mark at the start Excel takes the text for something other than
            // UTF-8.
            Kind::Sheet => {
                save_text(&format!("{name}.csv"), format!("\u{feff}{}", editors::sheet_as_csv(&content))).await?
            }
            Kind::Mindmap => save_text(&format!("{name}.svg"), editors::mindmap_as_svg(&content)).await?,
            _ => false,
        };
        if saved {
            with(|w, _| w.toast("Exported.")).await;
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_become_names_that_every_system_allows() {
        assert_eq!(file_name("Costs: 2026/27 <draft>"), "Costs  2026 27  draft");
        assert_eq!([file_name(" ?? "), file_name("Mưa")], ["Untitled", "Mưa"]);
    }
}
