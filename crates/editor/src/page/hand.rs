//! How letters are set, and what a page gives its text. Sizes are in points.

use std::rc::Rc;

use huangnotes_base::face::Face;
use huangnotes_base::fonts::{self, MONO, SANS};
use huangnotes_base::look::{Look, Paragraphs};
use huangnotes_base::theme::Theme;
use rune::text::Alignment;
use rune::tok::TextStyle;
use rune::{Color, Family};

use crate::model::{Kind, Node};

/// How dark letters are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Full,
    /// Captions and what is set by itself.
    Second,
    /// What is done.
    Third,
}

impl Ink {
    pub fn color(self, t: &Theme) -> Color {
        match self {
            Self::Full => t.ink,
            Self::Second => t.ink_2,
            Self::Third => t.ink_3,
        }
    }
}

/// How a line is set. What stands in something else takes it over from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    pub family: Family,
    pub size: f32,
    /// Height of a line, in sizes.
    pub leading: f32,
    pub weight: f32,
    /// Space between letters, in sizes.
    pub tracking: f32,
    pub align: Alignment,
    pub ink: Ink,
    /// Crossed out, as what is done.
    pub struck: bool,
    /// How many steps smaller headings are, because others stand above the text.
    pub deeper: u32,
}

impl Hand {
    pub fn style(&self) -> TextStyle {
        TextStyle {
            family: self.family,
            line_height: self.line(),
            tracking: self.tracking * self.size,
            ..TextStyle::new(self.size, self.weight)
        }
    }

    pub fn line(&self) -> f32 {
        self.size * self.leading
    }

    /// The same, this much larger.
    pub fn times(self, factor: f32) -> Self {
        Self { size: self.size * factor, ..self }
    }
}

/// What a page gives its text. If one of these changes, everything is set anew.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// A plain paragraph.
    pub hand: Hand,
    /// Of the text, and what is free at both sides of it.
    pub width: f32,
    pub gutter: f32,
    /// Paragraphs begin with a space instead of having one between them.
    pub indent: bool,
    pub justify: bool,
    /// What stands between scenes. Nothing for a plain line.
    pub scene: Option<Rc<str>>,
    /// The typeface for letters that the chosen one puts together badly.
    pub loose: Option<Family>,
    /// How high a picture can be.
    pub tallest: f32,
    /// Pixels of the screen in a point.
    pub scale: f32,
    pub language: Option<Rc<str>>,
    /// The number of the first footnote.
    pub first_note: usize,
}

impl Frame {
    pub fn new(
        look: &Look,
        page: f32,
        window: f32,
        scale: f32,
        dark: bool,
        scene: Option<Rc<str>>,
        language: Option<Rc<str>>,
    ) -> Self {
        if let Face::Included(face) = &look.face {
            fonts::load(face.family);
        }
        let width = look.text_width(page);
        let hand = Hand {
            family: fonts::family(&look.face),
            size: look.text_size(),
            leading: look.leading,
            weight: 400.0,
            tracking: if dark { 0.004 } else { 0.0 },
            align: Alignment::Start,
            ink: Ink::Full,
            struck: false,
            deeper: 0,
        };
        let loose = matches!(&look.face, Face::Own(face) if face.loose);
        Self {
            hand,
            width,
            gutter: (page - width) / 2.0,
            indent: look.paragraphs == Paragraphs::Indent,
            justify: look.justify,
            scene,
            loose: loose.then_some(Family::Named("Literata")),
            tallest: window * 0.88,
            scale,
            language,
            first_note: 1,
        }
    }
}

/// How the text of a node is set, in something that is set like `hand`.
pub fn hand_of(node: &Node, hand: Hand, justify: bool) -> Hand {
    let align = match node.attrs().text("textAlign") {
        "center" => Alignment::Center,
        "right" => Alignment::End,
        "justify" => Alignment::Justify,
        "left" => Alignment::Start,
        _ if justify && node.kind() == Kind::Paragraph => Alignment::Justify,
        _ => hand.align,
    };
    match node.kind() {
        Kind::Heading => {
            let size = match node.attrs().number("level").unwrap_or(1.0) as u32 + hand.deeper {
                1 => 1.62,
                2 => 1.32,
                3 => 1.12,
                _ => 1.0,
            };
            Hand { leading: 1.22, weight: 640.0, tracking: -0.008, align, ..hand.times(size) }
        }
        Kind::Blockquote => hand.times(0.96),
        Kind::CodeBlock => Hand {
            family: MONO,
            leading: 1.55,
            tracking: 0.0,
            align: Alignment::Start,
            weight: 400.0,
            ..hand.times(0.82)
        },
        Kind::Table => Hand { family: SANS, leading: 1.45, tracking: 0.0, align: Alignment::Start, ..hand.times(0.8) },
        Kind::TableHeader => Hand { weight: 620.0, ..hand },
        Kind::Figure => Hand { leading: 1.45, align: Alignment::Center, ink: Ink::Second, ..hand.times(0.8) },
        Kind::TaskItem if node.attrs().flag("checked") => Hand { ink: Ink::Third, struck: true, ..hand },
        _ => Hand { align, ..hand },
    }
}
