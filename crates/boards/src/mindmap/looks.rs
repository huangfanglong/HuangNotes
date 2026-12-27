//! How topics are set at each depth, and how large that makes them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use huangnotes_base::fonts::{FIRM, NORMAL, STRONG, T3, T4, T5};
use rune::text::{RichLayoutOptions, measure_with};
use rune::tok::TextStyle;

use crate::board::ruler::{Type, ruler};
use crate::board::space::{Size, round};
use crate::board::wrap::{balance, wrap};

pub struct Look {
    pub size: f32,
    pub weight: f32,
    leading: f64,
    /// Room around the text.
    pub x: f64,
    pub y: f64,
}

const LOOKS: [Look; 3] = [
    Look { size: T5, weight: STRONG, leading: 1.3, x: 20.0, y: 12.0 },
    Look { size: T4, weight: FIRM, leading: 1.35, x: 13.0, y: 7.0 },
    Look { size: T3, weight: NORMAL, leading: 1.42, x: 8.0, y: 4.0 },
];

fn level(depth: usize) -> usize {
    depth.min(LOOKS.len() - 1)
}

pub fn look(depth: usize) -> &'static Look {
    &LOOKS[level(depth)]
}

/// Shown in the root while it has no text.
const UNNAMED: &str = "Central topic";
/// Room for the sign of a linked note, after the text.
pub const SIGN: f64 = 22.0;
const WIDEST: f64 = 260.0;
/// An empty topic still has to be seen.
const EMPTY: f64 = 28.0;

#[derive(Debug)]
pub struct Setting {
    pub lines: Vec<String>,
    /// Height of a line.
    pub line: f64,
    pub size: Size,
}

/// What stands in a topic.
#[derive(Clone, Copy, Debug)]
pub struct Text<'a> {
    pub text: &'a str,
    pub linked: bool,
    /// While it is written, the lines break where the field breaks them.
    pub open: bool,
}

/// Sets topics in one typeface, and remembers those it has set.
#[derive(Default)]
pub struct Typesetter {
    kind: Type,
    known: RefCell<HashMap<(usize, bool, String), Rc<Setting>>>,
}

impl Typesetter {
    pub fn new(kind: Type) -> Self {
        Self { kind, ..Self::default() }
    }

    /// The type of a topic. `line` is the height of its lines.
    pub fn style(&self, depth: usize) -> TextStyle {
        let look = look(depth);
        let line = round(f64::from(look.size) * look.leading) as f32;
        TextStyle { line_height: line, ..self.kind.style(look.size, look.weight) }
    }

    fn compute(&self, text: Text, depth: usize) -> Setting {
        let (look, style) = (look(depth), self.style(depth));
        let width = ruler(style);
        let shown = if text.text.is_empty() && depth == 0 { UNNAMED } else { text.text };
        let sign = if text.linked { SIGN } else { 0.0 };
        let room = WIDEST - 2.0 * look.x - sign;
        let lines = (if text.open { wrap } else { balance })(shown, room, &width);
        let widest = lines.iter().map(|line| width(line)).fold(0.0, f64::max);
        let line = f64::from(style.line_height);
        // One more pixel, because text is rounded up here and there.
        let own = if shown.is_empty() { EMPTY } else { widest.ceil() + 1.0 };
        let mut height = lines.len().max(1) as f64 * line;
        if text.open {
            // The field may break its lines differently.
            let options = RichLayoutOptions::new().wrap_anywhere();
            height = height.max(f64::from(measure_with(shown, &[], style, Some(own as f32), options).1));
        }
        Setting { lines, line, size: Size::new(own + 2.0 * look.x + sign, height + 2.0 * look.y) }
    }

    pub fn set(&self, text: Text, depth: usize) -> Rc<Setting> {
        if text.open {
            return Rc::new(self.compute(text, depth));
        }
        let key = (level(depth), text.linked, text.text.to_owned());
        if let Some(known) = self.known.borrow().get(&key) {
            return known.clone();
        }
        let set = Rc::new(self.compute(text, depth));
        self.known.borrow_mut().insert(key, set.clone());
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::fonts;

    fn set(text: &str, depth: usize, linked: bool, open: bool) -> Rc<Setting> {
        fonts::register();
        fonts::load("Archivo SemiBold");
        Typesetter::default().set(Text { text, linked, open }, depth)
    }

    #[test]
    fn topics_get_smaller_further_out() {
        let heights = [0, 1, 2, 9].map(|depth| set("Mai", depth, false, false).size.height);
        assert_eq!(heights, [25.0 + 24.0, 22.0 + 14.0, 20.0 + 8.0, 28.0]);
    }

    #[test]
    fn a_long_topic_breaks_into_even_lines_and_never_gets_wider_than_it_may() {
        let long = "She had promised herself never to go back to the harbour after dark";
        let set = set(long, 1, false, false);
        assert!(set.lines.len() == 3 && set.size.width <= WIDEST + 1.0, "{set:?}");
        assert_eq!(set.lines.join(" "), long);
        assert_eq!(set.size.height, 3.0 * 22.0 + 14.0);
    }

    #[test]
    fn there_is_room_for_the_sign_of_a_note_and_for_an_empty_topic() {
        assert_eq!(set("Mai", 2, true, false).size.width - set("Mai", 2, false, false).size.width, SIGN);
        assert_eq!(set("", 2, false, false).size, Size::new(EMPTY + 16.0, 28.0));
        assert_eq!(set("", 0, false, false).lines, ["Central topic"]);
    }

    #[test]
    fn what_is_written_is_as_high_as_the_field_needs() {
        assert_eq!(set("one\ntwo\n", 2, false, true).size.height, 3.0 * 20.0 + 8.0);
        let long = "a".repeat(80);
        let set = set(&long, 2, false, true);
        assert!(set.size.height >= set.lines.len() as f64 * 20.0 + 8.0 && set.lines.len() > 1);
    }
}
