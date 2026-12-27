//! How large texts are, and how they sit in shapes and at arrows: `textElement.ts` and
//! `textMeasurements.ts` of Excalidraw 0.18 (MIT).

use std::f64::consts::SQRT_2;

use crate::element::{Element, Font, Kind, Name, Text, TextAlign, VerticalAlign};
use crate::math::{Point, pt, round};
use crate::scene::Scene;
use crate::{fonts, wrap};

/// Between the edge of a shape and its text.
pub const PADDING: f64 = 5.0;
/// The part of an arrow that its text can take, and the least in sizes of its letters.
const ARROW_PART: f64 = 0.7;
const ARROW_LETTERS: f64 = 11.0;

/// Texts have no tabs, and only one kind of line break.
pub fn clean(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "        ")
}

pub fn line_width(line: &str, font: &Font, size: f64) -> f64 {
    if line.is_empty() {
        return 0.0;
    }
    f64::from(rune::text::measure(line, &[], fonts::style(font, size, 1.25), None).0)
}

/// The size of a text as it is broken into lines.
pub fn size(text: &str, font: &Font, size: f64, line_height: f64) -> (f64, f64) {
    let text = clean(text);
    let width = |line: &str| line_width(if line.is_empty() { " " } else { line }, font, size);
    let width = text.split('\n').map(width).fold(0.0, f64::max);
    (width, text.split('\n').count() as f64 * size * line_height)
}

pub fn size_of(text: &Text) -> (f64, f64) {
    size(&text.text, &text.font, text.size, text.line_height)
}

pub fn wrapped(text: &str, font: &Font, size: f64, width: f64) -> String {
    wrap::wrap(text, &|line| line_width(line, font, size), width)
}

/// The narrowest that a text can be made by hand.
pub fn least_width(text: &Text) -> f64 {
    size("", &text.font, text.size, text.line_height).0 + PADDING * 2.0
}

/// The narrowest shape for a text: one of its widest letters.
pub fn least_container_width(text: &Text) -> f64 {
    let widest = ('A'..='Z').chain('0'..='9').map(|c| line_width(c.encode_utf8(&mut [0; 4]), &text.font, text.size));
    widest.fold(0.0, f64::max) + PADDING * 2.0
}

pub fn least_container_height(text: &Text) -> f64 {
    text.size * text.line_height + PADDING * 2.0
}

/// How wide a text in this container can be.
pub fn most_width(container: &Element, text: &Text) -> f64 {
    let width = container.width;
    match container.kind {
        Kind::Arrow(_) => (ARROW_PART * width).max(text.size * ARROW_LETTERS),
        Kind::Ellipse => round(width / 2.0 * SQRT_2) - PADDING * 2.0,
        Kind::Diamond => round(width / 2.0) - PADDING * 2.0,
        _ => width - PADDING * 2.0,
    }
}

pub fn most_height(container: &Element, text_height: f64) -> f64 {
    let height = container.height;
    match container.kind {
        Kind::Arrow(_) if height - PADDING * 16.0 <= 0.0 => text_height,
        Kind::Arrow(_) => height,
        Kind::Ellipse => round(height / 2.0 * SQRT_2) - PADDING * 2.0,
        Kind::Diamond => round(height / 2.0) - PADDING * 2.0,
        _ => height - PADDING * 2.0,
    }
}

/// How long the side of a container has to be for a text with this side.
pub fn container_side(side: f64, container: &Element) -> f64 {
    let (side, padding) = (side.ceil(), PADDING * 2.0);
    match container.kind {
        Kind::Ellipse => round((side + padding) / SQRT_2 * 2.0),
        Kind::Arrow(_) => side + padding * 8.0,
        Kind::Diamond => 2.0 * (side + padding),
        _ => side + padding,
    }
}

/// Where the room for a text begins in its container.
pub fn container_start(container: &Element) -> Point {
    let (w, h) = (container.width, container.height);
    let more = match container.kind {
        Kind::Ellipse => pt(w / 2.0 * (1.0 - SQRT_2 / 2.0), h / 2.0 * (1.0 - SQRT_2 / 2.0)),
        Kind::Diamond => pt(w / 4.0, h / 4.0),
        _ => pt(0.0, 0.0),
    };
    pt(container.x + PADDING + more.x, container.y + PADDING + more.y)
}

/// Where a text of this size goes in a shape or at an arrow.
pub fn place_in(scene: &Scene, container: &Element, text: &Text, width: f64, height: f64) -> Point {
    if container.is_arrow() {
        let middle = scene.label_middle(container);
        return pt(middle.x - width / 2.0, middle.y - height / 2.0);
    }
    let start = container_start(container);
    let (most_width, most_height) = (most_width(container, text), most_height(container, height));
    let x = match text.align {
        TextAlign::Left => 0.0,
        TextAlign::Right => most_width - width,
        _ => most_width / 2.0 - width / 2.0,
    };
    let y = match text.vertical {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Bottom => most_height - height,
        _ => most_height / 2.0 - height / 2.0,
    };
    start + pt(x, y)
}

impl Scene {
    /// Breaks a text anew and gives it its size and place. Its container grows if it has to.
    pub fn redraw_text(&mut self, id: &str) {
        let Some(element) = self.get(id).cloned() else { return };
        let Some(text) = element.text() else { return };
        let container = self.container_of(&element).cloned();
        let mut words = text.text.clone();
        if container.is_some() || !text.auto_resize {
            let most = container.as_ref().map_or(element.width, |container| most_width(container, text));
            words = wrapped(&text.original, &text.font, text.size, most).into();
        }
        let (width, height) = size(&words, &text.font, text.size, text.line_height);
        let mut place = element.at();
        let mut angle = element.angle;
        if let Some(container) = container {
            angle = container.angle;
            if !container.is_arrow() && height > most_height(&container, height) {
                let height = container_side(height, &container);
                self.change(&container.id, |container| container.height = height);
            }
            if width > most_width(&container, text) {
                let width = container_side(width, &container);
                self.change(&container.id, |container| container.width = width);
            }
            if let Some(container) = self.get(&container.id) {
                place = place_in(self, container, text, width, height);
            }
        }
        self.change(id, |element| {
            (element.x, element.y, element.angle, element.height) = (place.x, place.y, angle, height);
            if let Some(text) = element.text_mut() {
                text.text = words;
                if text.auto_resize {
                    element.width = width;
                }
            }
        });
    }

    /// The text of a container follows after that was made larger or smaller. Only the
    /// upper and the lower edge leave the lines as they are.
    pub fn follow_container(&mut self, id: &str, sides: bool, from_top: bool) {
        let Some(container) = self.get(id).cloned() else { return };
        let Some(label) = self.label_of(&container).cloned() else { return };
        let Some(text) = label.text().filter(|text| !text.text.is_empty()) else { return };
        let (mut words, mut width, mut height) = (text.text.clone(), label.width, label.height);
        if sides {
            words = wrapped(&text.original, &text.font, text.size, most_width(&container, text)).into();
            (width, height) = size(&words, &text.font, text.size, text.line_height);
        }
        if height > most_height(&container, label.height) {
            let needed = container_side(height, &container);
            let more = needed - container.height;
            self.change(id, |container| {
                container.height = needed;
                if from_top && !container.is_arrow() {
                    container.y -= more;
                }
            });
        }
        let Some(container) = self.get(id).cloned() else { return };
        let place = (!container.is_arrow()).then(|| place_in(self, &container, text, width, height));
        self.change(&label.id, |label| {
            (label.width, label.height) = (width, height);
            if let Some(place) = place {
                (label.x, label.y) = (place.x, place.y);
            }
            if let Some(text) = label.text_mut() {
                text.text = words;
            }
        });
    }
}

/// The words of several elements, as they are copied.
pub fn words_of<'a>(elements: impl IntoIterator<Item = &'a Element>) -> String {
    let words: Vec<Name> = elements.into_iter().filter_map(|one| Some(one.text()?.text.clone())).collect();
    words.join("\n\n")
}
