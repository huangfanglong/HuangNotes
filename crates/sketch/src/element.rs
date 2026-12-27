//! What a sketch is made of, with the names and defaults of Excalidraw 0.18 (MIT).
//! `format.rs` reads and writes it.
//!
//! An element isn't changed where others may still hold it: `Scene::change` puts a new
//! one in its place. So copies have to be cheap, and what is long is shared.

use std::ops::Deref;
use std::rc::Rc;

use serde_json::{Map, Value};

use crate::math::{Bounds, Point, pt};

pub type Name = Rc<str>;
/// As in CSS.
pub type Colour = Rc<str>;

/// Words of the format. One that this version doesn't know stays as it is.
macro_rules! words {
    ($(#[$about:meta])* $name:ident { $first:ident = $first_word:literal $(, $variant:ident = $word:literal)* $(,)? }) => {
        $(#[$about])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
        pub enum $name {
            #[default]
            $first,
            $($variant,)*
            Other(Name),
        }

        impl $name {
            pub const ALL: &[Self] = &[Self::$first $(, Self::$variant)*];

            pub fn word(&self) -> &str {
                match self {
                    Self::$first => $first_word,
                    $(Self::$variant => $word,)*
                    Self::Other(word) => word,
                }
            }
        }

        impl From<&str> for $name {
            fn from(word: &str) -> Self {
                match word {
                    $first_word => Self::$first,
                    $($word => Self::$variant,)*
                    _ => Self::Other(word.into()),
                }
            }
        }
    };
}

words!(FillStyle { Solid = "solid", Hachure = "hachure", CrossHatch = "cross-hatch", Zigzag = "zigzag" });
words!(StrokeStyle { Solid = "solid", Dashed = "dashed", Dotted = "dotted" });
words!(TextAlign { Left = "left", Center = "center", Right = "right" });
words!(VerticalAlign { Top = "top", Middle = "middle", Bottom = "bottom" });
words!(ImageStatus { Pending = "pending", Saved = "saved", Error = "error" });
words!(Arrowhead {
    Arrow = "arrow",
    Bar = "bar",
    Dot = "dot",
    Circle = "circle",
    CircleOutline = "circle_outline",
    Triangle = "triangle",
    TriangleOutline = "triangle_outline",
    Diamond = "diamond",
    DiamondOutline = "diamond_outline",
    CrowfootOne = "crowfoot_one",
    CrowfootMany = "crowfoot_many",
    CrowfootOneOrMany = "crowfoot_one_or_many",
});

/// A list of points that is shared between the versions of an element.
#[derive(Clone, Debug, Default)]
pub struct Points(Rc<[Point]>);

impl Deref for Points {
    type Target = [Point];
    fn deref(&self) -> &[Point] {
        &self.0
    }
}
impl From<Vec<Point>> for Points {
    fn from(points: Vec<Point>) -> Self {
        Self(points.into())
    }
}
impl PartialEq for Points {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Points {
    pub fn size(&self) -> (f64, f64) {
        let all = Bounds::of(self.iter().copied());
        if all.is_empty() { (0.0, 0.0) } else { (all.width(), all.height()) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roundness {
    /// One of the constants below.
    pub kind: i64,
    pub value: Option<f64>,
}

impl Roundness {
    /// Rectangles of old sketches.
    pub const LEGACY: i64 = 1;
    /// A quarter of the shorter side: lines and diamonds.
    pub const PROPORTIONAL: i64 = 2;
    /// The same number of pixels at all sizes, except for small ones.
    pub const ADAPTIVE: i64 = 3;

    pub const fn new(kind: i64) -> Self {
        Self { kind, value: None }
    }
}

/// Something that goes along with an element: its text, or an arrow that leads to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub id: Name,
    pub text: bool,
}

/// What an end of an arrow holds on to.
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub to: Name,
    /// Where it points to, from -1 to 1 across the element.
    pub focus: f64,
    /// Between the end and the outline.
    pub gap: f64,
    /// For arrows with corners: the place on the element, as parts of its sides.
    pub fixed: Option<Point>,
    pub rest: Map<String, Value>,
}

/// A piece of an arrow with corners that was put where it is by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedSegment {
    pub index: usize,
    pub start: Point,
    pub end: Point,
}

/// What only arrows with corners have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Elbow {
    pub fixed: Option<Vec<FixedSegment>>,
    /// Then the first piece is hidden for now, see Excalidraw's `ExcalidrawElbowArrowElement`.
    pub start_is_special: Option<bool>,
    pub end_is_special: Option<bool>,
}

/// Lines and arrows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Linear {
    /// From the place of the element. The first is always 0, 0.
    pub points: Points,
    pub start: Option<Binding>,
    pub end: Option<Binding>,
    pub start_head: Option<Arrowhead>,
    pub end_head: Option<Arrowhead>,
    pub elbow: Option<Elbow>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Freedraw {
    pub points: Points,
    pub pressures: Rc<[f64]>,
    /// The pointer had no pressure, so it follows from the speed.
    pub simulate: bool,
}

/// The fonts of the tool have numbers, all others are named.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Own(i64),
    Named(Name),
}

impl Font {
    pub const VIRGIL: Self = Self::Own(1);
    pub const EXCALIFONT: Self = Self::Own(5);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// With the line breaks that it was given to fit.
    pub text: Name,
    /// As it was written.
    pub original: Name,
    pub size: f64,
    pub font: Font,
    pub align: TextAlign,
    pub vertical: VerticalAlign,
    /// What it is written in or at.
    pub container: Option<Name>,
    /// Otherwise it is broken to the width it was given.
    pub auto_resize: bool,
    /// In sizes of the letters.
    pub line_height: f64,
}

/// The part of a picture that shows, in the picture's own pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub natural_width: f64,
    pub natural_height: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub file: Option<Name>,
    pub status: ImageStatus,
    /// Below zero it is mirrored.
    pub scale: (f64, f64),
    pub crop: Option<Crop>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Rectangle,
    Diamond,
    Ellipse,
    Line(Linear),
    Arrow(Linear),
    Freedraw(Freedraw),
    Text(Text),
    Image(Image),
    /// With its name.
    Frame(Option<Name>),
    MagicFrame(Option<Name>),
    Embeddable,
    Iframe,
    /// From a later version of the tool. It can't be shown and stays as it is.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub id: Name,
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Around its middle, with the clock.
    pub angle: f64,
    pub stroke: Colour,
    pub background: Colour,
    pub fill: FillStyle,
    pub stroke_width: f64,
    pub stroke_style: StrokeStyle,
    pub roughness: f64,
    /// From 0 to 100.
    pub opacity: f64,
    pub roundness: Option<Roundness>,
    /// What its hand-drawn lines grow out of.
    pub seed: i64,
    pub version: i64,
    pub nonce: i64,
    /// Its place among the others, see `order.rs`.
    pub index: Option<Name>,
    /// Kept as long as the sketch is open, because it can come back.
    pub deleted: bool,
    /// From the innermost to the outermost.
    pub groups: Vec<Name>,
    pub frame: Option<Name>,
    pub bound: Vec<Bound>,
    pub updated: i64,
    pub link: Option<Name>,
    pub locked: bool,
    pub custom: Option<Map<String, Value>>,
    /// Whatever else it had.
    pub rest: Map<String, Value>,
}

pub const BLACK: &str = "#1e1e1e";
pub const TRANSPARENT: &str = "transparent";

/// Nothing shows in this colour. The tool writes it in two ways.
pub fn is_transparent(colour: &str) -> bool {
    colour == TRANSPARENT
        || (colour.len() == 5 && colour.starts_with('#') && colour.ends_with('0'))
        || (colour.len() == 9 && colour.starts_with('#') && colour.ends_with("00"))
}

impl Element {
    pub fn new(kind: Kind, at: Point) -> Self {
        Self {
            id: crate::chance::id(),
            kind,
            x: at.x,
            y: at.y,
            width: 0.0,
            height: 0.0,
            angle: 0.0,
            stroke: BLACK.into(),
            background: TRANSPARENT.into(),
            fill: FillStyle::Solid,
            stroke_width: 2.0,
            stroke_style: StrokeStyle::Solid,
            roughness: 1.0,
            opacity: 100.0,
            roundness: None,
            seed: crate::chance::integer(),
            version: 1,
            nonce: 0,
            index: None,
            deleted: false,
            groups: Vec::new(),
            frame: None,
            bound: Vec::new(),
            updated: huangnotes_base::time::now(),
            link: None,
            locked: false,
            custom: None,
            rest: Map::new(),
        }
    }

    pub fn at(&self) -> Point {
        pt(self.x, self.y)
    }

    /// The box before it is turned.
    pub fn frame_box(&self) -> Bounds {
        Bounds::new(self.x, self.y, self.x + self.width, self.y + self.height)
    }

    /// The middle of that box.
    pub fn middle(&self) -> Point {
        pt(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn linear(&self) -> Option<&Linear> {
        match &self.kind {
            Kind::Line(linear) | Kind::Arrow(linear) => Some(linear),
            _ => None,
        }
    }

    pub fn linear_mut(&mut self) -> Option<&mut Linear> {
        match &mut self.kind {
            Kind::Line(linear) | Kind::Arrow(linear) => Some(linear),
            _ => None,
        }
    }

    /// Those of lines, arrows and freehand strokes.
    pub fn points(&self) -> Option<&Points> {
        match &self.kind {
            Kind::Line(linear) | Kind::Arrow(linear) => Some(&linear.points),
            Kind::Freedraw(stroke) => Some(&stroke.points),
            _ => None,
        }
    }

    /// Gives it other points and the size that goes with them.
    pub fn set_points(&mut self, points: Points) {
        let (width, height) = points.size();
        match &mut self.kind {
            Kind::Line(linear) | Kind::Arrow(linear) => linear.points = points,
            Kind::Freedraw(stroke) => stroke.points = points,
            _ => return,
        }
        (self.width, self.height) = (width, height);
    }

    pub fn text(&self) -> Option<&Text> {
        if let Kind::Text(text) = &self.kind { Some(text) } else { None }
    }

    pub fn text_mut(&mut self) -> Option<&mut Text> {
        if let Kind::Text(text) = &mut self.kind { Some(text) } else { None }
    }

    pub fn image(&self) -> Option<&Image> {
        if let Kind::Image(image) = &self.kind { Some(image) } else { None }
    }

    pub fn image_mut(&mut self) -> Option<&mut Image> {
        if let Kind::Image(image) = &mut self.kind { Some(image) } else { None }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, Kind::Text(_))
    }

    pub fn is_image(&self) -> bool {
        matches!(self.kind, Kind::Image(_))
    }

    pub fn is_arrow(&self) -> bool {
        matches!(self.kind, Kind::Arrow(_))
    }

    pub fn is_linear(&self) -> bool {
        matches!(self.kind, Kind::Line(_) | Kind::Arrow(_))
    }

    pub fn is_freedraw(&self) -> bool {
        matches!(self.kind, Kind::Freedraw(_))
    }

    /// An arrow that goes around corners.
    pub fn is_elbow(&self) -> bool {
        matches!(&self.kind, Kind::Arrow(Linear { elbow: Some(_), .. }))
    }

    pub fn is_frame(&self) -> bool {
        matches!(self.kind, Kind::Frame(_) | Kind::MagicFrame(_))
    }

    /// Pages of other sites. Sketches of this app never show them.
    pub fn is_embed(&self) -> bool {
        matches!(self.kind, Kind::Embeddable | Kind::Iframe)
    }

    /// What the text is written in or at.
    pub fn container(&self) -> Option<&Name> {
        self.text()?.container.as_ref()
    }

    /// Whether arrows can hold on to it.
    pub fn can_be_bound(&self) -> bool {
        match &self.kind {
            Kind::Text(text) => text.container.is_none(),
            Kind::Line(_) | Kind::Arrow(_) | Kind::Freedraw(_) | Kind::Unknown => false,
            _ => true,
        }
    }

    /// Whether a text can be written in or at it.
    pub fn can_hold_text(&self) -> bool {
        matches!(self.kind, Kind::Rectangle | Kind::Diamond | Kind::Ellipse | Kind::Arrow(_))
    }

    /// The text that is written in or at it.
    pub fn label(&self) -> Option<&Name> {
        self.bound.iter().find(|bound| bound.text).map(|bound| &bound.id)
    }

    /// The colour doesn't matter for a line around something that is filled.
    pub fn has_background(&self) -> bool {
        !is_transparent(&self.background)
    }

    pub fn is_adaptive(&self) -> bool {
        matches!(self.kind, Kind::Rectangle | Kind::Embeddable | Kind::Iframe | Kind::Image(_))
    }

    /// The way in which the corners of such an element are rounded.
    pub fn usual_roundness(&self) -> Option<Roundness> {
        match self.kind {
            Kind::Line(_) | Kind::Arrow(_) | Kind::Diamond => Some(Roundness::new(Roundness::PROPORTIONAL)),
            _ if self.is_adaptive() => Some(Roundness::new(Roundness::ADAPTIVE)),
            _ => None,
        }
    }

    /// How round the corners of something with sides this long are.
    pub fn corner_radius(&self, side: f64) -> f64 {
        const PART: f64 = 0.25;
        const PIXELS: f64 = 32.0;
        match self.roundness {
            Some(Roundness { kind: Roundness::PROPORTIONAL | Roundness::LEGACY, .. }) => side * PART,
            Some(Roundness { kind: Roundness::ADAPTIVE, value }) => {
                let radius = value.unwrap_or(PIXELS);
                if side <= radius / PART { side * PART } else { radius }
            }
            _ => 0.0,
        }
    }

    /// Too small to be seen or caught.
    pub fn is_nothing(&self) -> bool {
        match self.points() {
            Some(points) => points.len() < 2,
            None => self.kind != Kind::Unknown && self.width == 0.0 && self.height == 0.0,
        }
    }

    pub fn is_in_group(&self, group: &str) -> bool {
        self.groups.iter().any(|one| &**one == group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_words_stay() {
        assert_eq!(FillStyle::from("zigzag"), FillStyle::Zigzag);
        assert_eq!(FillStyle::from("dots").word(), "dots");
        assert_eq!(Arrowhead::ALL.len(), 12);
    }

    #[test]
    fn corners_are_round_by_their_side() {
        let mut one = Element::new(Kind::Rectangle, pt(0.0, 0.0));
        assert_eq!(one.corner_radius(100.0), 0.0);
        one.roundness = one.usual_roundness();
        assert_eq!((one.corner_radius(100.0), one.corner_radius(400.0)), (25.0, 32.0));
        one.roundness = Some(Roundness::new(Roundness::LEGACY));
        assert_eq!(one.corner_radius(400.0), 100.0);
    }

    #[test]
    fn some_colours_show_nothing() {
        assert!(is_transparent("transparent") && is_transparent("#fff0") && is_transparent("#11223300"));
        assert!(!is_transparent("#ffffff") && !is_transparent("#fff"));
    }
}
