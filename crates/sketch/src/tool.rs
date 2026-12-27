//! What can be drawn with, and what new elements look like.

use crate::element::{
    Arrowhead, BLACK, Colour, Element, FillStyle, Font, Kind, StrokeStyle, TRANSPARENT, Text, TextAlign, VerticalAlign,
};
use crate::fonts;
use crate::math::Point;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tool {
    #[default]
    Select,
    Hand,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Freedraw,
    Text,
    Image,
    Eraser,
    Frame,
    Laser,
}

impl Tool {
    /// Those in the bar, in this order. The last two are in its menu.
    pub const ALL: [Self; 13] = [
        Self::Hand,
        Self::Select,
        Self::Rectangle,
        Self::Diamond,
        Self::Ellipse,
        Self::Arrow,
        Self::Line,
        Self::Freedraw,
        Self::Text,
        Self::Image,
        Self::Eraser,
        Self::Frame,
        Self::Laser,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Hand => "Move the view",
            Self::Rectangle => "Rectangle",
            Self::Diamond => "Diamond",
            Self::Ellipse => "Ellipse",
            Self::Arrow => "Arrow",
            Self::Line => "Line",
            Self::Freedraw => "Draw",
            Self::Text => "Text",
            Self::Image => "Picture",
            Self::Eraser => "Eraser",
            Self::Frame => "Frame",
            Self::Laser => "Laser pointer",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Select => "cursor",
            Self::Hand => "hand",
            Self::Rectangle => "square",
            Self::Diamond => "diamond",
            Self::Ellipse => "circle",
            Self::Arrow => "arrow-right",
            Self::Line => "line-segment",
            Self::Freedraw => "pencil-simple",
            Self::Text => "text-t",
            Self::Image => "image",
            Self::Eraser => "eraser",
            Self::Frame => "frame-corners",
            Self::Laser => "cursor-click",
        }
    }

    /// The letter and the number that choose it.
    pub fn keys(self) -> &'static [char] {
        match self {
            Self::Select => &['v', '1'],
            Self::Hand => &['h'],
            Self::Rectangle => &['r', '2'],
            Self::Diamond => &['d', '3'],
            Self::Ellipse => &['o', '4'],
            Self::Arrow => &['a', '5'],
            Self::Line => &['l', '6'],
            Self::Freedraw => &['p', '7', 'x'],
            Self::Text => &['t', '8'],
            Self::Image => &['9'],
            Self::Eraser => &['e', '0'],
            Self::Frame => &['f'],
            Self::Laser => &['k'],
        }
    }

    /// Whether the panel has something to choose for what it draws.
    pub fn draws(self) -> bool {
        !matches!(self, Self::Select | Self::Hand | Self::Eraser | Self::Laser)
    }
}

/// How arrows go from one point to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArrowKind {
    Sharp,
    #[default]
    Round,
    Elbow,
}

/// Chosen last, and so for the next element that is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub stroke: Colour,
    pub background: Colour,
    pub fill: FillStyle,
    pub stroke_width: f64,
    pub stroke_style: StrokeStyle,
    pub roughness: f64,
    pub opacity: f64,
    pub font: Font,
    pub font_size: f64,
    pub align: TextAlign,
    /// Whether corners and lines are round.
    pub round: bool,
    pub start_head: Option<Arrowhead>,
    pub end_head: Option<Arrowhead>,
    pub arrow: ArrowKind,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            stroke: BLACK.into(),
            background: TRANSPARENT.into(),
            fill: FillStyle::Solid,
            stroke_width: 2.0,
            stroke_style: StrokeStyle::Solid,
            roughness: 1.0,
            opacity: 100.0,
            font: Font::EXCALIFONT,
            font_size: 20.0,
            align: TextAlign::Left,
            round: true,
            start_head: None,
            end_head: Some(Arrowhead::Arrow),
            arrow: ArrowKind::Round,
        }
    }
}

impl Style {
    /// A text that isn't in a shape.
    pub fn words(&self, words: &str) -> Text {
        Text {
            text: words.into(),
            original: words.into(),
            size: self.font_size,
            font: self.font.clone(),
            align: self.align.clone(),
            vertical: VerticalAlign::Top,
            container: None,
            auto_resize: true,
            line_height: fonts::metrics_of(&self.font).line_height,
        }
    }

    /// A new element that looks like this.
    pub fn draw(&self, kind: Kind, at: Point) -> Element {
        let mut one = Element::new(kind, at);
        one.stroke = self.stroke.clone();
        one.background = self.background.clone();
        one.fill = self.fill.clone();
        one.stroke_width = self.stroke_width;
        one.stroke_style = self.stroke_style.clone();
        one.roughness = self.roughness;
        one.opacity = self.opacity;
        let round = match one.kind {
            Kind::Arrow(_) => self.arrow == ArrowKind::Round,
            _ => self.round && !one.is_image(),
        };
        one.roundness = if round { one.usual_roundness() } else { None };
        if one.is_image() {
            // It has its own colours.
            one.stroke = TRANSPARENT.into();
        }
        one
    }
}
