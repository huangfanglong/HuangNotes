//! Finding words in the texts of a sketch, like the search of Excalidraw 0.18 (MIT).

use rune::TextEdit;

use crate::element::{Element, Name, Text, TextAlign};
use crate::math::{Bounds, pt};
use crate::state::Sketch;
use crate::text;

/// A place where the words are.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: Name,
    /// The words with some before and after them, and where they are in that.
    pub words: String,
    pub at: std::ops::Range<usize>,
    /// Over the letters, one for each line, counted from where the text begins.
    pub boxes: Vec<Bounds>,
}

#[derive(Default)]
pub struct Search {
    pub query: TextEdit,
    pub found: Vec<Found>,
    /// The one that is shown.
    pub at: Option<usize>,
}

/// Only the letters, small, with the place in the text that each of them came from.
fn folded(text: &str) -> (String, Vec<usize>) {
    let (mut out, mut places) = (String::new(), Vec::new());
    for (at, c) in text.char_indices() {
        for small in c.to_lowercase() {
            let small = if small.is_whitespace() { ' ' } else { small };
            places.extend(std::iter::repeat_n(at, small.len_utf8()));
            out.push(small);
        }
    }
    places.push(text.len());
    (out, places)
}

/// The boxes over a part of a text as it is broken into lines.
fn boxes(element: &Element, own: &Text, part: &std::ops::Range<usize>) -> Vec<Bounds> {
    // The lines are where the original has a space or a line break, or in the middle of a word.
    let mut out = Vec::new();
    let mut from = 0;
    let step = own.size * own.line_height;
    for (at, line) in own.text.split('\n').enumerate() {
        let start = own.original[from..].find(line).map_or(from, |more| from + more);
        let end = start + line.len();
        let (a, b) = (part.start.clamp(start, end) - start, part.end.clamp(start, end) - start);
        if a < b && line.is_char_boundary(a) && line.is_char_boundary(b) {
            let width = |part: &str| text::line_width(part, &own.font, own.size);
            let left = match own.align {
                TextAlign::Center => (element.width - width(line)) / 2.0,
                TextAlign::Right => element.width - width(line),
                _ => 0.0,
            };
            let y = at as f64 * step;
            out.push(Bounds::new(left + width(&line[..a]), y, left + width(&line[..b]), y + step));
        }
        from = end.min(own.original.len());
    }
    out
}

/// A few words around the ones that were found.
fn excerpt(text: &str, part: &std::ops::Range<usize>) -> (String, std::ops::Range<usize>) {
    const AROUND: usize = 24;
    let before: Vec<(usize, char)> = text[..part.start].char_indices().rev().take(AROUND).collect();
    let start = before.last().map_or(part.start, |(at, _)| *at);
    let end = text[part.end..].char_indices().nth(AROUND).map_or(text.len(), |(at, _)| part.end + at);
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    let shift = out.len() + part.start - start;
    out.push_str(&text[start..end].replace('\n', " "));
    if end < text.len() {
        out.push('…');
    }
    (out, shift..shift + part.end - part.start)
}

impl Sketch {
    pub(crate) fn find(&mut self) {
        let Some(search) = &self.search else { return };
        let (query, _) = folded(search.query.text.trim());
        let mut found = Vec::new();
        for one in self.scene.live().filter(|_| !query.is_empty()) {
            let Some(own) = one.text() else { continue };
            let (words, places) = folded(&own.original);
            for (at, _) in words.match_indices(&query) {
                let part = places[at]..places[at + query.len()];
                let (words, at) = excerpt(&own.original, &part);
                found.push(Found { id: one.id.clone(), words, at, boxes: boxes(one, own, &part) });
            }
        }
        // From the top to the bottom, as one reads.
        found.sort_by(|a, b| {
            let place = |one: &Found| self.scene.get(&one.id).map_or(0.0, |one| one.y);
            place(a).total_cmp(&place(b))
        });
        if let Some(search) = &mut self.search {
            search.at = (!found.is_empty()).then_some(0);
            search.found = found;
        }
        self.show_found();
    }

    pub(crate) fn find_next(&mut self, back: bool) {
        let Some(search) = &mut self.search else { return };
        let count = search.found.len();
        if count == 0 {
            return;
        }
        let at = search.at.map_or(0, |at| if back { at + count - 1 } else { at + 1 } % count);
        search.at = Some(at);
        self.show_found();
    }

    /// Brings the words that were found into view.
    pub(crate) fn show_found(&mut self) {
        let Some(search) = &self.search else { return };
        let Some(found) = search.at.and_then(|at| search.found.get(at)) else { return };
        let Some(one) = self.scene.get(&found.id) else { return };
        let Some((width, height)) = self.room else { return };
        let coords = self.scene.coords(one);
        let around = found.boxes.iter().fold(Bounds::NONE, |all, one| all.join(*one)).moved(coords.start());
        let around = if around.is_empty() { coords } else { around };
        let center = around.center().turned(coords.center(), one.angle);
        let sight = self.eye.sight(width, height).grown(-40.0 / self.eye.zoom);
        // Letters that are too small to be read come closer.
        let small = one.text().is_some_and(|text| text.size * self.eye.zoom < 14.0);
        if small && let Some(text) = one.text() {
            self.eye.zoom = (14.0 / text.size).min(1.0).max(self.eye.zoom);
        }
        if small || !sight.has(center) {
            self.eye.scroll = pt(width / self.eye.zoom / 2.0 - center.x, height / self.eye.zoom / 2.0 - center.y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn words_are_found_in_all_texts() {
        let text = |id: &str, y: i32, words: &str| json!({ "id": id, "type": "text", "x": 0, "y": y, "width": 200, "height": 25, "text": words, "originalText": words, "fontSize": 20, "fontFamily": 5 });
        let elements = [text("b", 100, "The Quay at night"), text("a", 0, "A quay, and another QUAY")];
        let mut sketch = Sketch::new(&json!({ "elements": elements }), false);
        sketch.set_room(800.0, 600.0);
        sketch.search = Some(Search { query: TextEdit::new("quay"), ..Search::default() });
        sketch.find();
        let search = sketch.search.as_ref().unwrap();
        assert_eq!(search.found.iter().map(|one| &*one.id).collect::<Vec<_>>(), ["a", "a", "b"]);
        assert_eq!(&search.found[0].words[search.found[0].at.clone()], "quay");
        assert!(search.found[1].boxes[0].x1 > search.found[0].boxes[0].x2);
        sketch.find_next(true);
        assert_eq!(sketch.search.as_ref().unwrap().at, Some(2));
        sketch.find_next(false);
        assert_eq!(sketch.search.as_ref().unwrap().at, Some(0));
    }
}
