//! The edges of shapes that arrows can hold on to: how far something is from them and
//! where a line meets them. As `element/utils.ts`, `distance.ts` and `collision.ts` of
//! Excalidraw 0.18 (MIT) do it, so that arrows end at the same places there and here.

use crate::element::{Element, Kind};
use crate::math::{Bounds, Curve, Line, Point, pt};

/// The straight sides of a shape that isn't turned, and its round corners.
struct Sides {
    lines: [Line; 4],
    corners: Vec<Curve>,
}

fn rectangle(element: &Element, gap: f64) -> Sides {
    let around = element.frame_box();
    let radius = element.corner_radius(element.width.min(element.height));
    if radius <= 0.0 {
        let [a, b, c, d] = around.grown(gap).corners();
        return Sides { lines: [Line(a, b), Line(b, c), Line(d, c), Line(d, a)], corners: Vec::new() };
    }
    let center = around.center();
    let Bounds { x1, y1, x2, y2 } = around;
    // Each corner is moved away from the middle as a whole.
    let corner = |at: Point, out: Point, from: Point, to: Point| {
        let by = (at + out * gap - center).unit() * gap;
        let toward = |p: Point| p + (at - p) * (2.0 / 3.0);
        Curve(from + by, toward(from) + by, toward(to) + by, to + by)
    };
    let corners = vec![
        corner(pt(x1, y1), pt(-1.0, -1.0), pt(x1, y1 + radius), pt(x1 + radius, y1)),
        corner(pt(x2, y1), pt(1.0, -1.0), pt(x2 - radius, y1), pt(x2, y1 + radius)),
        corner(pt(x2, y2), pt(1.0, 1.0), pt(x2, y2 - radius), pt(x2 - radius, y2)),
        corner(pt(x1, y2), pt(-1.0, 1.0), pt(x1 + radius, y2), pt(x1, y2 - radius)),
    ];
    Sides { lines: between(&corners), corners }
}

/// The lines from the end of each corner to the start of the next.
fn between(corners: &[Curve]) -> [Line; 4] {
    std::array::from_fn(|at| Line(corners[at].3, corners[(at + 1) % 4].0))
}

fn diamond(element: &Element, gap: f64) -> Sides {
    let [top, right, bottom, left] = crate::shape::diamond(element.width, element.height).map(|p| p + element.at());
    if element.roundness.is_none() {
        let (top, right) = (top - pt(0.0, gap), right + pt(gap, 0.0));
        let (bottom, left) = (bottom + pt(0.0, gap), left - pt(gap, 0.0));
        let lines = [Line(top, right), Line(right, bottom), Line(bottom, left), Line(left, top)];
        return Sides { lines, corners: Vec::new() };
    }
    let across = element.corner_radius((top.x - left.x).abs());
    let down = element.corner_radius((right.y - top.y).abs());
    let center = element.frame_box().center();
    let corner = |at: Point, from: Point, to: Point| {
        let by = (at - center).unit() * gap;
        Curve(at + from + by, at + by, at + by, at + to + by)
    };
    let corners = vec![
        corner(right, pt(-across, -down), pt(-across, down)),
        corner(bottom, pt(across, -down), pt(-across, -down)),
        corner(left, pt(across, down), pt(across, -down)),
        corner(top, pt(-across, down), pt(across, down)),
    ];
    Sides { lines: between(&corners), corners }
}

/// How far a point is from the edge of an ellipse around zero.
pub fn from_ellipse(p: Point, a: f64, b: f64) -> f64 {
    let (px, py) = (p.x.abs(), p.y.abs());
    let (mut tx, mut ty) = (0.707, 0.707);
    for _ in 0..3 {
        let (x, y) = (a * tx, b * ty);
        let ex = (a * a - b * b) * f64::powi(tx, 3) / a;
        let ey = (b * b - a * a) * f64::powi(ty, 3) / b;
        let (qx, qy) = (px - ex, py - ey);
        let r = (y - ey).hypot(x - ex);
        let q = qy.hypot(qx);
        tx = ((qx * r / q + ex) / a).clamp(0.0, 1.0);
        ty = ((qy * r / q + ey) / b).clamp(0.0, 1.0);
        let t = ty.hypot(tx);
        tx /= t;
        ty /= t;
    }
    let distance = pt(px, py).to(pt(a * tx, b * ty));
    match distance {
        // From the very middle, or to an ellipse that is only a line.
        d if d.is_nan() && a > 0.0 && b > 0.0 => a.min(b),
        d if d.is_nan() => p.length(),
        d => d,
    }
}

/// Where an endless line meets an ellipse around zero.
fn line_and_ellipse(line: &Line, a: f64, b: f64) -> Vec<Point> {
    let (start, along) = (line.0, line.1 - line.0);
    let (aa, bb) = (a * a, b * b);
    let k = along.x * along.x / aa + along.y * along.y / bb;
    let l = 2.0 * (start.x * along.x / aa + start.y * along.y / bb);
    let m = start.x * start.x / aa + start.y * start.y / bb - 1.0;
    let root = (l * l - 4.0 * k * m).sqrt();
    let at = |sign: f64| start + along * ((-l + sign * root) / (2.0 * k));
    let mut out: Vec<Point> = [at(1.0), at(-1.0)].into_iter().filter(|p| p.is_finite()).collect();
    if out.len() == 2 && out[0].same(out[1]) {
        out.pop();
    }
    out
}

/// Where a curve meets a line, found by coming closer step by step.
fn curve_and_line(curve: &Curve, line: &Line) -> Option<Point> {
    let hull = Bounds::of([curve.0, curve.1, curve.2, curve.3]);
    let [a, b, c, d] = hull.corners();
    if ![Line(a, b), Line(b, c), Line(c, d), Line(d, a)].iter().any(|side| line.crosses(side)) {
        return None;
    }
    let along = line.1 - line.0;
    let miss = |t: f64, s: f64| curve.at(t) - (line.0 + along * s);
    let solve = |start: f64| {
        const STEP: f64 = 1e-6;
        let (mut t, mut s) = (start, 0.0);
        for _ in 0..10 {
            let now = miss(t, s);
            let by_t = (miss(t + STEP, s) - miss(t - STEP, s)) * (0.5 / STEP);
            let by_s = (miss(t, s + STEP) - miss(t, s - STEP)) * (0.5 / STEP);
            let d = by_t.cross(by_s);
            if d == 0.0 {
                return None;
            }
            t += (by_s.x * now.y - by_s.y * now.x) / d;
            s += (by_t.y * now.x - by_t.x * now.y) / d;
            let left = miss(t, s);
            if left.x.abs().max(left.y.abs()) < 1e-3 {
                return Some((t, s));
            }
        }
        None
    };
    [0.5, 0.2, 0.8].into_iter().find_map(|start| {
        let (t, s) = solve(start)?;
        ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s)).then(|| curve.at(t))
    })
}

/// How far a point is from a curve.
fn from_curve(curve: &Curve, p: Point) -> f64 {
    const STEPS: i32 = 30;
    let distance = |t: f64| p.to(curve.at(t));
    let place = |step: i32| f64::from(step) / f64::from(STEPS);
    let nearest = (0..STEPS).min_by(|a, b| distance(place(*a)).total_cmp(&distance(place(*b)))).unwrap_or(0);
    let (mut low, mut high) = (place(nearest - 1).max(0.0), place(nearest + 1).min(1.0));
    let mut middle = low;
    while high - low > 1e-3 {
        middle = f64::midpoint(low, high);
        if distance(middle - 1e-3) < distance(middle + 1e-3) {
            high = middle;
        } else {
            low = middle;
        }
    }
    distance(middle)
}

/// How far a point is from the edge of a shape, from outside or from inside.
pub fn distance(element: &Element, p: Point) -> f64 {
    let p = p.turned(element.middle(), -element.angle);
    let sides = match element.kind {
        Kind::Ellipse => return from_ellipse(p - element.middle(), element.width / 2.0, element.height / 2.0),
        Kind::Diamond => diamond(element, 0.0),
        _ => rectangle(element, 0.0),
    };
    let lines = sides.lines.iter().map(|side| side.distance(p));
    lines.chain(sides.corners.iter().map(|corner| from_curve(corner, p))).fold(f64::INFINITY, f64::min)
}

/// Where a line meets the edge of a shape, or a line around it with a gap between them.
/// An ellipse is met by the whole endless line.
pub fn meets(element: &Element, line: &Line, gap: f64) -> Vec<Point> {
    let middle = element.middle();
    let line = line.turned(middle, -element.angle);
    let back = |p: Point| p.turned(middle, element.angle);
    let sides = match element.kind {
        Kind::Ellipse => {
            let moved = Line(line.0 - middle, line.1 - middle);
            let found = line_and_ellipse(&moved, element.width / 2.0 + gap, element.height / 2.0 + gap);
            return found.into_iter().map(|p| back(p + middle)).collect();
        }
        Kind::Diamond => diamond(element, gap),
        _ => rectangle(element, gap),
    };
    let mut out: Vec<Point> = Vec::new();
    let straight = sides.lines.iter().filter_map(|side| line.cross(side));
    for p in straight.chain(sides.corners.iter().filter_map(|corner| curve_and_line(corner, &line))) {
        let p = back(p);
        if !out.iter().any(|other| other.same(p)) {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::Roundness;

    fn made(kind: Kind, round: bool) -> Element {
        let mut one = Element::new(kind, pt(0.0, 0.0));
        (one.width, one.height) = (200.0, 100.0);
        one.roundness = round.then_some(Roundness { kind: 3, value: None });
        one
    }

    #[test]
    fn lines_end_at_the_edge_of_a_shape() {
        let line = Line(pt(100.0, 50.0), pt(400.0, 50.0));
        for round in [false, true] {
            assert_eq!(meets(&made(Kind::Rectangle, round), &line, 0.0), [pt(200.0, 50.0)]);
        }
        assert_eq!(meets(&made(Kind::Rectangle, false), &line, 5.0), [pt(205.0, 50.0)]);
        // Excalidraw's diamonds have their corners a little beside the middle.
        let level = Line(pt(100.0, 51.0), pt(400.0, 51.0));
        assert_eq!(meets(&made(Kind::Diamond, false), &level, 0.0), [pt(200.0, 51.0)]);
        // The line through an ellipse goes on to its other side.
        assert_eq!(meets(&made(Kind::Ellipse, false), &line, 0.0), [pt(200.0, 50.0), pt(0.0, 50.0)]);
        // Into the round corner, not to where the corner would be.
        let corner = meets(&made(Kind::Rectangle, true), &Line(pt(100.0, 50.0), pt(300.0, -50.0)), 0.0);
        assert!(corner.len() == 1 && corner[0].x < 199.0 && corner[0].y > 1.0, "{corner:?}");
        let mut turned = made(Kind::Rectangle, false);
        turned.angle = std::f64::consts::FRAC_PI_2;
        let found = meets(&turned, &line, 0.0);
        assert!(found.len() == 1 && found[0].same(pt(150.0, 50.0)), "{found:?}");
    }

    #[test]
    fn distances_are_measured_from_the_edge() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(near(distance(&made(Kind::Rectangle, false), pt(210.0, 50.0)), 10.0));
        assert!(near(distance(&made(Kind::Rectangle, false), pt(100.0, 30.0)), 30.0));
        assert!(near(distance(&made(Kind::Ellipse, false), pt(210.0, 50.0)), 10.0));
        assert!(near(distance(&made(Kind::Ellipse, false), pt(100.0, -7.0)), 7.0));
        assert!(distance(&made(Kind::Rectangle, true), pt(0.0, 0.0)) > 3.0);
        assert!(near(distance(&made(Kind::Diamond, false), pt(0.0, 51.0)), 0.0));
    }
}
