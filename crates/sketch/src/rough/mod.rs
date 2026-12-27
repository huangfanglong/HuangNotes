//! Hand-drawn lines, ported from Rough.js 4.6.4 and the packages it uses (hachure-fill,
//! points-on-curve, points-on-path), all of them MIT, Copyright (c) Preet Shihn.
//!
//! The same seed has to give the same lines there and here. So every number is counted
//! in the order in which Rough.js counts it, because each of them takes the next one from
//! the generator of random numbers.

mod curves;
mod fill;
mod lines;

use crate::element::{Colour, FillStyle};
use crate::math::{Point, pt};

pub use curves::simplify;

/// The same numbers after the same seed on every device.
struct Random(i32);

impl Random {
    fn next(&mut self) -> f64 {
        if self.0 == 0 {
            // Without a seed Rough.js takes any number.
            return crate::chance::integer() as f64 / 2f64.powi(31);
        }
        self.0 = self.0.wrapping_mul(48271);
        f64::from(self.0 & 0x7FFF_FFFF) / 2f64.powi(31)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub seed: i64,
    pub roughness: f64,
    /// Nothing draws no outline.
    pub stroke: Option<Colour>,
    pub stroke_width: f64,
    pub dash: Option<[f64; 2]>,
    pub fill: Option<Colour>,
    pub fill_style: FillStyle,
    pub fill_weight: f64,
    pub hachure_gap: f64,
    pub hachure_angle: f64,
    /// Every line once instead of twice.
    pub single: bool,
    /// Lines end exactly in the corners.
    pub keep_corners: bool,
    /// One keeps an ellipse as large as it is meant to be.
    pub curve_fitting: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            seed: 0,
            roughness: 1.0,
            stroke: Some("#000".into()),
            stroke_width: 1.0,
            dash: None,
            fill: None,
            fill_style: FillStyle::Hachure,
            fill_weight: -1.0,
            hachure_gap: -1.0,
            hachure_angle: -41.0,
            single: false,
            keep_corners: false,
            curve_fitting: 0.95,
        }
    }
}

const BOWING: f64 = 1.0;
/// How far a line can miss its ends.
const OFFSET: f64 = 2.0;
const STEPS: f64 = 9.0;
/// The outline of a filled area is drawn a little rougher than the line around it.
const FILL_GAIN: f64 = 0.8;

/// A step of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
}

impl Op {
    pub fn end(&self) -> Point {
        match self {
            Self::Move(p) | Self::Line(p) | Self::Curve(_, _, p) => *p,
        }
    }

    pub fn map(self, f: impl Fn(Point) -> Point) -> Self {
        match self {
            Self::Move(p) => Self::Move(f(p)),
            Self::Line(p) => Self::Line(f(p)),
            Self::Curve(a, b, p) => Self::Curve(f(a), f(b), f(p)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// A line in the colour of the stroke.
    Stroke,
    /// An area in the colour of the fill.
    Area,
    /// Lines that fill an area.
    Hatching,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub used: Use,
    pub ops: Vec<Op>,
}

/// What a shape was made of. It decides how areas are filled that cross themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Rectangle,
    Ellipse,
    Line,
    Curve,
    Polygon,
    Path,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub made: Made,
    pub parts: Vec<Part>,
    pub options: Options,
}

impl Drawing {
    /// The outline, which is what an element is measured by.
    pub fn outline(&self) -> &[Op] {
        self.parts.iter().find(|part| part.used == Use::Stroke).or(self.parts.first()).map_or(&[], |part| &part.ops)
    }

    /// How thick the lines are that fill it.
    pub fn hatching_width(&self) -> f64 {
        let Options { fill_weight, stroke_width, .. } = self.options;
        if fill_weight < 0.0 { stroke_width / 2.0 } else { fill_weight }
    }
}

/// A piece of a path that is to be drawn by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

impl Segment {
    /// With one handle, as `Q` in an SVG.
    pub fn quadratic(from: Point, handle: Point, to: Point) -> Self {
        let near = |p: Point| pt(p.x + 2.0 * (handle.x - p.x) / 3.0, p.y + 2.0 * (handle.y - p.y) / 3.0);
        Self::Curve(near(from), near(to), to)
    }
}

struct Pen {
    o: Options,
    random: Random,
}

impl Pen {
    fn new(o: &Options) -> Self {
        Self { o: o.clone(), random: Random(o.seed as i32) }
    }

    /// Does something with other options, and goes on with the same random numbers.
    fn with<R>(&mut self, change: impl FnOnce(&mut Options), draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.o.clone();
        change(&mut self.o);
        let result = draw(self);
        self.o = before;
        result
    }

    fn between(&mut self, min: f64, max: f64, gain: f64) -> f64 {
        self.o.roughness * gain * (self.random.next() * (max - min) + min)
    }

    fn off(&mut self, by: f64) -> f64 {
        self.between(-by, by, 1.0)
    }

    /// A single outline, a trace rougher, for an area without hatching.
    fn plain_area(&mut self, draw: impl FnOnce(&mut Self) -> Vec<Op>) -> Part {
        let rougher = |o: &mut Options| {
            o.single = true;
            o.roughness = if o.roughness == 0.0 { 0.0 } else { o.roughness + FILL_GAIN };
        };
        let mut ops = self.with(rougher, draw);
        // As one path, so without the moves in between.
        let mut first = true;
        ops.retain(|op| std::mem::take(&mut first) || !matches!(op, Op::Move(_)));
        Part { used: Use::Area, ops }
    }

    fn is_solid(&self) -> bool {
        self.o.fill_style == FillStyle::Solid
    }

    fn finish(self, made: Made, fill: Option<Part>, outline: Vec<Op>) -> Drawing {
        let outline = self.o.stroke.is_some().then_some(Part { used: Use::Stroke, ops: outline });
        Drawing { made, parts: fill.into_iter().chain(outline).collect(), options: self.o }
    }
}

pub fn line(a: Point, b: Point, o: &Options) -> Drawing {
    let mut pen = Pen::new(o);
    let outline = pen.double_line(a, b, false);
    pen.finish(Made::Line, None, outline)
}

pub fn rectangle(width: f64, height: f64, o: &Options) -> Drawing {
    let corners = [pt(0.0, 0.0), pt(width, 0.0), pt(width, height), pt(0.0, height)];
    Drawing { made: Made::Rectangle, ..polygon(&corners, o) }
}

pub fn polygon(points: &[Point], o: &Options) -> Drawing {
    let mut pen = Pen::new(o);
    let outline = pen.lines(points, true);
    let fill = o
        .fill
        .is_some()
        .then(|| if pen.is_solid() { pen.solid(&[points.to_vec()]) } else { pen.hatch(vec![points.to_vec()]) });
    pen.finish(Made::Polygon, fill, outline)
}

pub fn lines(points: &[Point], o: &Options) -> Drawing {
    let mut pen = Pen::new(o);
    let outline = pen.lines(points, false);
    pen.finish(Made::Line, None, outline)
}

pub fn ellipse(center: Point, width: f64, height: f64, o: &Options) -> Drawing {
    let mut pen = Pen::new(o);
    let measures = pen.ellipse_measures(width, height);
    let (outline, points) = pen.ellipse(center, &measures);
    let fill = o.fill.is_some().then(|| {
        if pen.is_solid() {
            Part { used: Use::Area, ops: pen.ellipse(center, &measures).0 }
        } else {
            pen.hatch(vec![points])
        }
    });
    pen.finish(Made::Ellipse, fill, outline)
}

pub fn curve(points: &[Point], o: &Options) -> Drawing {
    let mut pen = Pen::new(o);
    let outline = pen.curve(points);
    let fill = (o.fill.is_some() && points.len() >= 3).then(|| {
        if pen.is_solid() {
            pen.plain_area(|pen| pen.curve(points))
        } else {
            let bends = curves::bend(points);
            let flat = curves::flatten(&bends, 10.0);
            pen.hatch(vec![simplify(&flat, (1.0 + o.roughness) / 2.0)])
        }
    });
    pen.finish(Made::Curve, fill, outline)
}

pub fn path(segments: &[Segment], o: &Options) -> Drawing {
    let mut pen = Pen::new(o);
    let sets = curves::points_on(segments, 1.0, (1.0 + o.roughness) / 2.0);
    let outline = pen.path(segments);
    let fill = o.fill.is_some().then(|| match (pen.is_solid(), sets.len()) {
        (true, 1) => pen.plain_area(|pen| pen.path(segments)),
        (true, _) => pen.solid(&sets),
        (false, _) => pen.hatch(sets),
    });
    pen.finish(Made::Path, fill, outline)
}

#[cfg(test)]
mod tests;
