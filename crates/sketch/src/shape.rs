//! The lines and areas that an element is drawn with, as `scene/Shape.ts` and
//! `element/bounds.ts` of Excalidraw 0.18 (MIT) make them.

use crate::element::{Arrowhead, BLACK, Colour, Element, FillStyle, Kind, Linear, Points, StrokeStyle, is_transparent};
use crate::freehand;
use crate::math::{Curve, Point, pt};
use crate::rough::{self, Drawing, Op, Options, Segment};

/// Everything in it counts from the place of the element, which isn't turned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// Of a line the line itself comes first, then its heads.
    pub drawings: Vec<Drawing>,
    /// The outline of a freehand stroke.
    pub ink: Vec<Point>,
}

/// Ends that are this close belong together.
pub const CLOSE: f64 = 8.0;

/// Whether the ends of a line meet, so that it goes around something.
pub fn is_loop(points: &[Point], zoom: f64) -> bool {
    matches!(points, [first, _, .., last] if first.to(*last) <= CLOSE / zoom)
}

fn roughness_of(element: &Element) -> f64 {
    let (most, least) = (element.width.max(element.height), element.width.min(element.height));
    let round =
        element.roundness.is_some() && !matches!(element.kind, Kind::Ellipse | Kind::Arrow(_) | Kind::Freedraw(_));
    if (least >= 20.0 && most >= 50.0) || (least >= 15.0 && round) || (element.is_linear() && most >= 50.0) {
        return element.roughness;
    }
    // Small things would fall apart.
    (element.roughness / if most < 10.0 { 3.0 } else { 2.0 }).min(2.5)
}

fn dotted(width: f64) -> [f64; 2] {
    [1.5, 6.0 + width]
}

/// `whole` for a shape that is one path and can't have gaps in its corners.
pub fn options(element: &Element, whole: bool) -> Options {
    let solid = element.stroke_style == StrokeStyle::Solid;
    let width = element.stroke_width;
    let mut o = Options {
        seed: element.seed,
        roughness: roughness_of(element),
        stroke: Some(element.stroke.clone()),
        // Lines with gaps are drawn once, and look thinner for that.
        stroke_width: if solid { width } else { width + 0.5 },
        dash: match element.stroke_style {
            StrokeStyle::Dashed => Some([8.0, 8.0 + width]),
            StrokeStyle::Dotted => Some(dotted(width)),
            _ => None,
        },
        single: !solid,
        fill_weight: width / 2.0,
        hachure_gap: width * 4.0,
        keep_corners: whole || element.roughness < 2.0,
        ..Options::default()
    };
    let filled = match &element.kind {
        Kind::Rectangle | Kind::Diamond | Kind::Embeddable | Kind::Iframe => element.has_background(),
        Kind::Ellipse => {
            o.curve_fitting = 1.0;
            element.has_background()
        }
        Kind::Line(Linear { points, .. }) => is_loop(points, 1.0) && &*element.background != "transparent",
        Kind::Freedraw(stroke) => is_loop(&stroke.points, 1.0) && &*element.background != "transparent",
        _ => false,
    };
    if filled {
        o.fill = Some(element.background.clone());
        o.fill_style = element.fill.clone();
    }
    o
}

/// The corners of a diamond from the top, with the clock. None of them is at zero twice,
/// which Rough.js couldn't draw.
pub fn diamond(width: f64, height: f64) -> [Point; 4] {
    let (x, y) = ((width / 2.0).floor() + 1.0, (height / 2.0).floor() + 1.0);
    [pt(x, 0.0), pt(width, y), pt(x, height), pt(0.0, y)]
}

fn box_shape(element: &Element) -> Drawing {
    let (w, h) = (element.width, element.height);
    // A page of another site, which isn't shown here.
    let mut seen = element.clone();
    if element.is_embed() && is_transparent(&element.background) {
        if is_transparent(&element.stroke) {
            (seen.background, seen.fill, seen.roughness) = ("#d3d3d3".into(), FillStyle::Solid, 0.0);
        } else if element.kind == Kind::Iframe {
            seen.background = "#f4f4f6".into();
        }
    }
    if element.roundness.is_none() {
        return rough::rectangle(w, h, &options(&seen, false));
    }
    let r = element.corner_radius(w.min(h));
    let mut path = vec![Segment::Move(pt(r, 0.0))];
    let corners = [
        (pt(w - r, 0.0), pt(w, 0.0), pt(w, r)),
        (pt(w, h - r), pt(w, h), pt(w - r, h)),
        (pt(r, h), pt(0.0, h), pt(0.0, h - r)),
        (pt(0.0, r), pt(0.0, 0.0), pt(r, 0.0)),
    ];
    for (before, corner, after) in corners {
        path.extend([Segment::Line(before), Segment::quadratic(before, corner, after)]);
    }
    rough::path(&path, &options(&seen, true))
}

fn diamond_shape(element: &Element) -> Drawing {
    let corners = diamond(element.width, element.height);
    if element.roundness.is_none() {
        return rough::polygon(&corners, &options(element, false));
    }
    let [top, right, bottom, left] = corners;
    let v = element.corner_radius((top.x - left.x).abs());
    let h = element.corner_radius((right.y - top.y).abs());
    let path = [
        Segment::Move(pt(top.x + v, top.y + h)),
        Segment::Line(pt(right.x - v, right.y - h)),
        Segment::Curve(right, right, pt(right.x - v, right.y + h)),
        Segment::Line(pt(bottom.x + v, bottom.y - h)),
        Segment::Curve(bottom, bottom, pt(bottom.x - v, bottom.y - h)),
        Segment::Line(pt(left.x + v, left.y + h)),
        Segment::Curve(left, left, pt(left.x + v, left.y - h)),
        Segment::Line(pt(top.x - v, top.y + h)),
        Segment::Curve(top, top, pt(top.x + v, top.y + h)),
    ];
    rough::path(&path, &options(element, true))
}

/// Whether the way from one point to the other goes more to the side than up or down.
pub fn goes_sideways(from: Point, to: Point) -> bool {
    let d = to - from;
    d.x > d.y.abs() || d.x <= -d.y.abs()
}

/// An arrow with corners that are a little round.
fn around_corners(points: &[Point]) -> Vec<Segment> {
    const RADIUS: f64 = 16.0;
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return Vec::new() };
    let mut path = vec![Segment::Move(*first)];
    for three in points.windows(3) {
        let [before, corner, after] = [three[0], three[1], three[2]];
        let r = RADIUS.min(corner.to(after) / 2.0).min(corner.to(before) / 2.0);
        let beside = |other: Point, sideways: bool| {
            let to = |a: f64, b: f64| if a < b { -r } else { r };
            if sideways {
                pt(corner.x + to(other.x, corner.x), corner.y)
            } else {
                pt(corner.x, corner.y + to(other.y, corner.y))
            }
        };
        let start = beside(before, goes_sideways(before, corner));
        let end = beside(after, goes_sideways(corner, after));
        path.extend([Segment::Line(start), Segment::quadratic(start, corner, end)]);
    }
    path.push(Segment::Line(*last));
    path
}

/// The last curve of a line before an end, and the end.
fn end_of(outline: &[Op], start: bool) -> Option<(Curve, Point)> {
    let at = if start { 1 } else { outline.len().checked_sub(1)? };
    let (before, Op::Curve(a, b, end)) = (outline.get(at.checked_sub(1)?)?, *outline.get(at)?) else { return None };
    let from = before.end();
    Some((Curve(from, a, b, end), if start { from } else { end }))
}

pub fn head_size(head: &Arrowhead) -> f64 {
    match head {
        Arrowhead::Arrow => 25.0,
        Arrowhead::Diamond | Arrowhead::DiamondOutline => 12.0,
        Arrowhead::CrowfootMany | Arrowhead::CrowfootOne | Arrowhead::CrowfootOneOrMany => 20.0,
        _ => 15.0,
    }
}

struct Head {
    tip: Point,
    /// Behind the tip, at both sides of the line.
    sides: [Point; 2],
    /// Opposite of the tip.
    far: Point,
    /// How long it is.
    size: f64,
}

fn head_of(outline: &[Op], points: &[Point], start: bool, head: &Arrowhead) -> Option<Head> {
    let (curve, tip) = end_of(outline, start)?;
    // A little before the end, to see where the line comes from.
    let from = curve.at(0.7);
    let length = (tip.x - from.x).hypot(tip.y - from.y);
    let along = pt((tip.x - from.x) / length, (tip.y - from.y) / length);
    let (end, before) = if start {
        (*points.first()?, points.get(1).copied().unwrap_or_default())
    } else {
        (*points.last()?, points.len().checked_sub(2).map(|at| points[at]).unwrap_or_default())
    };
    // At a short end the head is smaller.
    let is_diamond = matches!(head, Arrowhead::Diamond | Arrowhead::DiamondOutline);
    let part = if is_diamond { 0.25 } else { 0.5 };
    let size = head_size(head).min((end.x - before.x).hypot(end.y - before.y) * part);
    let back = pt(tip.x - along.x * size, tip.y - along.y * size);
    let angle: f64 = match head {
        Arrowhead::Bar => 90.0,
        Arrowhead::Arrow => 20.0,
        _ => 25.0,
    };
    let angle = angle.to_radians();
    if matches!(head, Arrowhead::CrowfootMany | Arrowhead::CrowfootOneOrMany) {
        return Some(Head { tip: back, sides: [tip.turned(back, -angle), tip.turned(back, angle)], far: tip, size });
    }
    let far = if start {
        pt(tip.x + size * 2.0, tip.y).turned(tip, (before.y - tip.y).atan2(before.x - tip.x))
    } else {
        pt(tip.x - size * 2.0, tip.y).turned(tip, (tip.y - before.y).atan2(tip.x - before.x))
    };
    Some(Head { tip, sides: [back.turned(tip, -angle), back.turned(tip, angle)], far, size })
}

/// `paper` is the colour behind it all, which fills heads that are only an outline.
fn head_shape(
    element: &Element,
    linear: &Linear,
    outline: &[Op],
    start: bool,
    head: &Arrowhead,
    paper: &Colour,
) -> Vec<Drawing> {
    let Some(at) = head_of(outline, &linear.points, start, head) else { return Vec::new() };
    if !at.tip.is_finite() || !at.sides.iter().all(|side| side.is_finite()) {
        return Vec::new();
    }
    let mut o = options(element, false);
    let ink = element.stroke.clone();
    let filled = |hollow: bool| Some(if hollow { paper.clone() } else { ink.clone() });
    let [left, right] = at.sides;
    match head {
        Arrowhead::Dot | Arrowhead::Circle | Arrowhead::CircleOutline => {
            o.dash = None;
            o.fill = filled(*head == Arrowhead::CircleOutline);
            o.fill_style = FillStyle::Solid;
            o.roughness = o.roughness.min(0.5);
            let diameter = at.size + element.stroke_width - 2.0;
            vec![rough::ellipse(at.tip, diameter, diameter, &o)]
        }
        Arrowhead::Triangle | Arrowhead::TriangleOutline => {
            o.dash = None;
            o.fill = filled(*head == Arrowhead::TriangleOutline);
            o.fill_style = FillStyle::Solid;
            o.roughness = o.roughness.min(1.0);
            vec![rough::polygon(&[at.tip, left, right, at.tip], &o)]
        }
        Arrowhead::Diamond | Arrowhead::DiamondOutline => {
            o.dash = None;
            o.fill = filled(*head == Arrowhead::DiamondOutline);
            o.fill_style = FillStyle::Solid;
            o.roughness = o.roughness.min(1.0);
            vec![rough::polygon(&[at.tip, left, at.far, right, at.tip], &o)]
        }
        Arrowhead::CrowfootOne => vec![rough::line(left, right, &o)],
        _ => {
            // The gaps of a dotted line are too wide for something this small.
            o.dash = (element.stroke_style == StrokeStyle::Dotted).then(|| {
                let [dot, gap] = dotted(element.stroke_width - 1.0);
                [dot, gap - 1.0]
            });
            o.roughness = o.roughness.min(1.0);
            let mut all = vec![rough::line(left, at.tip, &o), rough::line(right, at.tip, &o)];
            if *head == Arrowhead::CrowfootOneOrMany
                && let Some(one) = head_of(outline, &linear.points, start, &Arrowhead::CrowfootOne)
            {
                all.push(rough::line(one.sides[0], one.sides[1], &o));
            }
            all
        }
    }
}

/// Only the line, without its heads.
pub fn line_drawing(element: &Element, points: &[Point]) -> Drawing {
    let o = options(element, false);
    if element.is_elbow() {
        let sane = points.iter().all(|p| p.x.abs() <= 1e6 && p.y.abs() <= 1e6);
        return rough::path(&around_corners(if sane { points } else { &[] }), &options(element, true));
    }
    if element.roundness.is_some() {
        rough::curve(points, &o)
    } else if o.fill.is_some() {
        rough::polygon(points, &o)
    } else {
        rough::lines(points, &o)
    }
}

fn linear_shape(element: &Element, linear: &Linear, paper: &Colour) -> Vec<Drawing> {
    let line = line_drawing(element, &linear.points);
    let outline = line.outline().to_vec();
    let mut all = vec![line];
    if element.is_arrow() {
        for (start, head) in [(true, &linear.start_head), (false, &linear.end_head)] {
            if let Some(head) = head {
                all.extend(head_shape(element, linear, &outline, start, head, paper));
            }
        }
    }
    all
}

/// What fills a freehand stroke that goes around something.
fn freehand_fill(element: &Element, points: &Points) -> Option<Drawing> {
    let o = Options { stroke: None, ..options(element, false) };
    is_loop(points, 1.0).then(|| rough::curve(&rough::simplify(points, 0.75), &o))
}

pub fn of(element: &Element, paper: &Colour) -> Shape {
    let drawings = |drawings| Shape { drawings, ink: Vec::new() };
    match &element.kind {
        Kind::Rectangle | Kind::Embeddable | Kind::Iframe => drawings(vec![box_shape(element)]),
        Kind::Diamond => drawings(vec![diamond_shape(element)]),
        Kind::Ellipse => {
            let (w, h) = (element.width, element.height);
            drawings(vec![rough::ellipse(pt(w / 2.0, h / 2.0), w, h, &options(element, false))])
        }
        Kind::Line(linear) | Kind::Arrow(linear) => drawings(linear_shape(element, linear, paper)),
        Kind::Freedraw(stroke) => Shape {
            drawings: freehand_fill(element, &stroke.points).into_iter().collect(),
            ink: freehand::stroke(stroke, element.stroke_width),
        },
        Kind::Text(_) | Kind::Image(_) | Kind::Frame(_) | Kind::MagicFrame(_) | Kind::Unknown => Shape::default(),
    }
}

/// Whether two elements look the same, apart from where they are.
pub fn is_same(a: &Element, b: &Element) -> bool {
    a.kind == b.kind
        && a.width == b.width
        && a.height == b.height
        && a.seed == b.seed
        && a.stroke == b.stroke
        && a.background == b.background
        && a.fill == b.fill
        && a.stroke_width == b.stroke_width
        && a.stroke_style == b.stroke_style
        && a.roughness == b.roughness
        && a.roundness == b.roundness
}

/// The colour of a new line.
pub fn black() -> Colour {
    BLACK.into()
}
