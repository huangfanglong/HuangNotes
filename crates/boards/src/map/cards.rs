//! How large cards, free texts and the words of relations are, known before they are drawn.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T2, T3, T4};
use rune::text::{RichLayoutOptions, measure_with};
use rune::tok::TextStyle;

use crate::board::ruler::{Type, ruler};
use crate::board::space::Size;
use crate::board::wrap::wrap;

pub const CARD: f64 = 168.0;
/// Height of a cover.
pub const PICTURE: f64 = 104.0;
/// Room around a title and around a free text.
pub const TITLE: Size = Size::new(12.0, 9.0);
pub const TEXT: Size = Size::new(8.0, 4.0);
/// Room for the icon in front of a title.
const ICON: f64 = 23.0;
const LEADING: f32 = 1.35;
const MOST_LINES: usize = 3;
const WIDEST: f64 = 300.0;

/// The words of a relation: the height of their line, how wide they may get, and the room
/// beside them. Without words there is still something for the keyboard.
pub const LABEL: Label = Label { line: 20.0, widest: 190.0, x: 6.0, bare: 16.0 };

pub struct Label {
    line: f64,
    widest: f64,
    pub x: f64,
    bare: f64,
}

fn style(size: f32, weight: f32) -> TextStyle {
    TextStyle { line_height: (size * LEADING).round(), ..Type::App.style(size, weight) }
}

pub fn title_style() -> TextStyle {
    style(T3, 540.0)
}

pub fn text_style() -> TextStyle {
    style(T4, 600.0)
}

pub fn label_style() -> TextStyle {
    TextStyle { line_height: LABEL.line as f32, ..Type::App.style(T2, NORMAL) }
}

#[derive(Debug)]
pub struct Setting {
    pub lines: Vec<String>,
    pub size: Size,
}

fn card(title: &str, icon: bool, picture: bool) -> Setting {
    let (style, room) = (title_style(), CARD - 2.0 * TITLE.width - if icon { ICON } else { 0.0 });
    let width = ruler(style);
    let mut lines = wrap(title, room, &width);
    if lines.len() > MOST_LINES {
        lines.truncate(MOST_LINES);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && width(&format!("{last}…")) > room {
                last.pop();
            }
            *last = format!("{}…", last.trim_end());
        }
    }
    let height = lines.len() as f64 * f64::from(style.line_height) + if picture { PICTURE } else { 0.0 };
    Setting { lines, size: Size::new(CARD, 2.0 * TITLE.height + height) }
}

/// While somebody writes, the field may break the lines differently and need more of them.
fn text(words: &str, open: bool) -> Setting {
    let style = text_style();
    let width = ruler(style);
    let lines = wrap(words, WIDEST, &width);
    let own = (lines.iter().map(|line| width(line)).fold(0.0, f64::max).ceil() + 2.0).max(20.0);
    let mut height = lines.len() as f64 * f64::from(style.line_height);
    if open {
        let options = RichLayoutOptions::new().wrap_anywhere();
        height = height.max(f64::from(measure_with(words, &[], style, Some(own as f32), options).1));
    }
    Setting { lines, size: Size::new(own + 2.0 * TEXT.width, height + 2.0 * TEXT.height) }
}

/// Room for the words of a relation.
pub fn label(words: &str) -> Size {
    if words.is_empty() {
        return Size::new(LABEL.bare, LABEL.bare);
    }
    let width = ruler(label_style())(words).ceil() + 1.0 + 2.0 * LABEL.x;
    Size::new(width.min(LABEL.widest), LABEL.line)
}

/// What is set.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Card { icon: bool, picture: bool },
    Text,
}

/// Sets cards and texts, and remembers those it has set.
#[derive(Default)]
pub struct Typesetter {
    known: RefCell<HashMap<(Kind, String), Rc<Setting>>>,
}

impl Typesetter {
    fn once(&self, kind: Kind, words: &str, set: impl FnOnce() -> Setting) -> Rc<Setting> {
        let mut known = self.known.borrow_mut();
        known.entry((kind, words.to_owned())).or_insert_with(|| Rc::new(set())).clone()
    }

    pub fn card(&self, title: &str, icon: bool, picture: bool) -> Rc<Setting> {
        self.once(Kind::Card { icon, picture }, title, || card(title, icon, picture))
    }

    pub fn text(&self, words: &str) -> Rc<Setting> {
        self.once(Kind::Text, words, || text(words, false))
    }

    /// A text that is being written.
    pub fn open_text(&self, words: &str) -> Rc<Setting> {
        Rc::new(text(words, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::fonts;

    fn ready() -> Typesetter {
        fonts::register();
        fonts::load("Archivo SemiBold");
        Typesetter::default()
    }

    #[test]
    fn a_card_is_as_high_as_its_title_and_its_picture() {
        let set = ready();
        assert_eq!(set.card("Mai", true, false).size, Size::new(CARD, 19.0 + 18.0));
        assert_eq!(set.card("Mai", true, true).size, Size::new(CARD, 19.0 + 18.0 + PICTURE));
    }

    #[test]
    fn a_long_title_ends_after_three_lines() {
        let long = "The night in which the ferry left without her and nobody at the harbour said a word about it";
        let set = ready().card(long, true, false);
        assert!(set.lines.len() == 3 && set.lines[2].ends_with('…') && long.starts_with(&set.lines[0]));
        let width = ruler(title_style());
        assert!(set.lines.iter().all(|line| width(line) <= CARD - 24.0 - ICON));
    }

    #[test]
    fn a_text_is_as_large_as_its_words() {
        let set = ready();
        let (empty, short, long) = (set.text(""), set.text("Harbour"), set.text(&"harbour ".repeat(20)));
        assert_eq!(empty.size, Size::new(20.0 + 16.0, 22.0 + 8.0));
        assert!(short.size.width > empty.size.width && short.size.height == empty.size.height);
        assert!(long.size.width <= WIDEST + 18.0 && long.lines.len() > 3);
        assert!(set.open_text(&"harbour ".repeat(20)).size.height >= long.size.height);
    }

    #[test]
    fn words_of_a_relation_only_get_so_wide() {
        ready();
        assert_eq!((label(""), label(&"in love with ".repeat(9)).width), (Size::new(16.0, 16.0), 190.0));
        assert!(label("sister of").width > 40.0 && label("sister of").width < 90.0);
    }
}
