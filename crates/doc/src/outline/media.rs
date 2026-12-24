//! The pictures, videos and sounds an importer meets.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::book::{media_type, pixels};
use crate::{ImportedMedia, ImportedSource, node};

/// Every file once, however many figures show it.
#[derive(Default)]
pub(crate) struct Media {
    pub found: Vec<ImportedMedia>,
    places: HashMap<String, usize>,
}

/// How a figure shows its file.
pub(crate) struct Show<'a> {
    pub media: &'static str,
    pub alt: &'a str,
    pub size: &'static str,
    pub float: &'static str,
    /// Loop, autoplay, muted.
    pub playback: (bool, bool, bool),
}

impl Default for Show<'_> {
    fn default() -> Self {
        Show { media: "image", alt: "", size: "column", float: "none", playback: (false, false, false) }
    }
}

impl Media {
    /// The number of a file. `place` tells files apart, and `load` is called
    /// once for each.
    pub fn add(
        &mut self,
        place: &str,
        load: impl FnOnce() -> Option<(ImportedSource, Option<String>, String)>,
    ) -> Option<usize> {
        if let Some(&index) = self.places.get(place) {
            return Some(index);
        }
        let (source, declared, name) = load()?;
        let index = self.found.len();
        let bytes = match &source {
            ImportedSource::Bytes(bytes) => bytes.as_slice(),
            ImportedSource::Url(_) => &[],
        };
        let mime = media_type(bytes, declared.as_deref(), &name);
        let name = match (&mime, name.is_empty()) {
            (Some(mime), true) => format!("file-{}.{}", index + 1, crate::book::extension(mime)),
            (None, true) => format!("file-{}", index + 1),
            _ => name,
        };
        self.found.push(ImportedMedia { key: (index + 1).to_string(), name, mime, source });
        // Addresses that carry the file itself are too long to keep twice.
        if place.len() < 2000 {
            self.places.insert(place.to_owned(), index);
        }
        Some(index)
    }

    pub fn figure(&self, index: usize, show: &Show, caption: Vec<Value>) -> Value {
        let file = &self.found[index];
        let size = match &file.source {
            ImportedSource::Bytes(bytes) if show.media == "image" => pixels(bytes),
            _ => None,
        };
        let mut attrs = json!({
            "file": format!("import:{}", file.key),
            "media": show.media,
            "alt": show.alt,
            "size": show.size,
            "float": show.float,
            "width": size.map(|size| size.0),
            "height": size.map(|size| size.1),
        });
        if show.media == "video" {
            attrs["loop"] = show.playback.0.into();
            attrs["autoplay"] = show.playback.1.into();
            attrs["muted"] = show.playback.2.into();
        }
        node("figure", Some(attrs), caption)
    }
}
