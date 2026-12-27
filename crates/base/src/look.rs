//! How a text is set. What a note leaves open comes from a note above it or from
//! the settings.

use serde_json::{Map, Value, json};

use crate::face::{Face, number};

/// Characters in a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measure {
    Characters(f32),
    /// As wide as the page.
    Full,
}

/// How a paragraph is told from the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paragraphs {
    Indent,
    #[default]
    Space,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub face: Face,
    /// Size of the letters in pixels.
    pub size: f32,
    /// Height of a line in sizes.
    pub leading: f32,
    pub measure: Measure,
    pub paragraphs: Paragraphs,
    pub justify: bool,
    /// Words that aren't in a dictionary are marked.
    pub spelling: bool,
}

/// What a note has chosen for itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnLook {
    pub face: Option<Face>,
    pub size: Option<f32>,
    pub leading: Option<f32>,
    pub measure: Option<Measure>,
    pub paragraphs: Option<Paragraphs>,
    pub justify: Option<bool>,
    pub spelling: Option<bool>,
    /// Also for the notes inside. For a book that goes without saying.
    pub inside: Option<bool>,
}

/// Smallest and largest. A line can have more characters than any window holds.
pub const SIZE: (f32, f32) = (13.0, 32.0);
pub const LEADING: (f32, f32) = (1.3, 2.2);
pub const MEASURE: (f32, f32) = (45.0, 1000.0);

impl Measure {
    pub fn read(value: &Value) -> Option<Self> {
        match value {
            Value::String(all) if all == "full" => Some(Self::Full),
            _ => Some(Self::Characters((value.as_f64()? as f32).clamp(MEASURE.0, MEASURE.1))),
        }
    }

    pub fn write(self) -> Value {
        match self {
            Self::Full => json!("full"),
            Self::Characters(n) => number(n),
        }
    }
}

impl OwnLook {
    /// What can be used of text settings that may come from another device.
    pub fn read(value: Option<&Value>) -> Self {
        let Some(Value::Object(given)) = value else { return Self::default() };
        let within = |name: &str, (min, max): (f32, f32)| {
            given.get(name).and_then(Value::as_f64).map(|n| (n as f32).clamp(min, max))
        };
        let flag = |name: &str| given.get(name).and_then(Value::as_bool);
        Self {
            face: given.get("face").and_then(Face::read),
            size: within("size", SIZE),
            leading: within("leading", LEADING),
            measure: given.get("measure").and_then(Measure::read),
            paragraphs: match given.get("paragraphs").and_then(Value::as_str) {
                Some("indent") => Some(Paragraphs::Indent),
                Some("space") => Some(Paragraphs::Space),
                _ => None,
            },
            justify: flag("justify"),
            spelling: flag("spelling"),
            inside: flag("inside"),
        }
    }

    /// As the note stores it, or nothing if everything is as usual.
    pub fn write(&self) -> Value {
        let mut out = Map::new();
        let mut put =
            |name: &str, value: Option<Value>| value.into_iter().for_each(|value| drop(out.insert(name.into(), value)));
        put("face", self.face.as_ref().map(Face::write));
        put("size", self.size.map(number));
        put("leading", self.leading.map(number));
        put("measure", self.measure.map(Measure::write));
        put("paragraphs", self.paragraphs.map(|p| json!(if p == Paragraphs::Indent { "indent" } else { "space" })));
        put("justify", self.justify.map(Value::Bool));
        put("spelling", self.spelling.map(Value::Bool));
        put("inside", self.inside.map(Value::Bool));
        if out.is_empty() { Value::Null } else { Value::Object(out) }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Look {
    /// The same with what somebody chose.
    pub fn with(mut self, own: &OwnLook) -> Self {
        self.face = own.face.clone().unwrap_or(self.face);
        self.size = own.size.unwrap_or(self.size);
        self.leading = own.leading.unwrap_or(self.leading);
        self.measure = own.measure.unwrap_or(self.measure);
        self.paragraphs = own.paragraphs.unwrap_or(self.paragraphs);
        self.justify = own.justify.unwrap_or(self.justify);
        self.spelling = own.spelling.unwrap_or(self.spelling);
        self
    }

    /// Size of the letters so that all typefaces look about as large.
    pub fn text_size(&self) -> f32 {
        (self.size * self.face.scale() * 100.0).round() / 100.0
    }

    /// Width of an average letter.
    fn letter(&self) -> f32 {
        0.468 * self.text_size()
    }

    /// The characters in a line that goes from edge to edge of a page.
    pub fn widest(&self, page: f32) -> f32 {
        (room(page) / self.letter()).floor()
    }

    /// How wide the text is on a page this wide.
    pub fn text_width(&self, page: f32) -> f32 {
        match self.measure {
            Measure::Full => room(page),
            Measure::Characters(n) => (n * self.letter()).min(room(page)),
        }
    }

    /// What makes a text this wide. The numbers end where the page does.
    pub fn measure_for(&self, width: f32, page: f32) -> Measure {
        let characters = width / self.letter();
        if characters >= self.widest(page) { Measure::Full } else { Measure::Characters(characters.max(MEASURE.0)) }
    }
}

/// What a text can take of a page. The rest stays free at both sides.
pub fn room(page: f32) -> f32 {
    page - 2.0 * margin(page)
}

pub fn margin(page: f32) -> f32 {
    (page * 0.05).clamp(28.0, 64.0)
}

/// The width of a page on which a text can take this much.
pub fn page_for(room: f32) -> f32 {
    (room + 56.0).max(room / 0.9).min(room + 128.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_found_for_every_text() {
        for width in [200.0, 504.0, 596.0, 720.0, 1152.0, 1800.0] {
            assert!((room(page_for(width)) - width).abs() < 0.01, "{width}: {}", room(page_for(width)));
        }
    }

    fn usual() -> Look {
        Look {
            face: Face::default(),
            size: 19.0,
            leading: 1.7,
            measure: Measure::Characters(66.0),
            paragraphs: Paragraphs::Space,
            justify: false,
            spelling: true,
        }
    }

    #[test]
    fn settings_from_elsewhere_stay_within_reason() {
        let own = OwnLook::read(Some(
            &json!({ "size": 90, "leading": "wide", "measure": "full", "paragraphs": "indent", "face": "nope", "inside": true }),
        ));
        assert_eq!((own.size, own.leading, own.measure), (Some(32.0), None, Some(Measure::Full)));
        assert_eq!((own.paragraphs, own.face.clone(), own.inside), (Some(Paragraphs::Indent), None, Some(true)));
        assert_eq!(own.write(), json!({ "size": 32, "measure": "full", "paragraphs": "indent", "inside": true }));
        assert_eq!(OwnLook::read(Some(&json!(7))).write(), Value::Null);
        let own = OwnLook::read(Some(&json!({ "spelling": false, "justify": "no" })));
        assert_eq!((own.write(), usual().with(&own).spelling), (json!({ "spelling": false }), false));
    }

    #[test]
    fn a_text_is_as_wide_as_asked_or_as_its_page() {
        let look = usual();
        assert!((look.text_width(1200.0) - 66.0 * 0.468 * 19.0).abs() < 0.01);
        assert_eq!(look.text_width(500.0), 500.0 - 2.0 * 28.0);
        assert_eq!(look.measure_for(5000.0, 1200.0), Measure::Full);
        let Measure::Characters(n) = look.measure_for(look.text_width(1200.0), 1200.0) else { panic!() };
        assert!((n - 66.0).abs() < 0.01);
        assert_eq!(look.measure_for(10.0, 1200.0), Measure::Characters(45.0));
    }
}
