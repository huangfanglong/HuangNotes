//! Curves as points: the packages points-on-curve and points-on-path.

use super::Segment;
use crate::math::{Curve, Line, Point, pt};

/// Curves through all points, each with the end of the one before as its start.
pub(super) fn bend(points: &[Point]) -> Vec<Curve> {
    let (&[first, .., last], count) = (points, points.len()) else { return Vec::new() };
    if count == 3 {
        return vec![Curve(points[0], points[1], points[2], points[2])];
    }
    let all: Vec<Point> = [first].into_iter().chain(points.iter().copied()).chain([last]).collect();
    all.windows(4)
        .map(|four| {
            let [before, a, b, after] = [four[0], four[1], four[2], four[3]];
            Curve(
                a,
                pt(a.x + (b.x - before.x) / 6.0, a.y + (b.y - before.y) / 6.0),
                pt(b.x + (a.x - after.x) / 6.0, b.y + (a.y - after.y) / 6.0),
                b,
            )
        })
        .collect()
}

/// How far a curve is from being straight.
fn flatness(Curve(a, b, c, d): &Curve) -> f64 {
    let ux = (3.0 * b.x - 2.0 * a.x - d.x).powi(2);
    let uy = (3.0 * b.y - 2.0 * a.y - d.y).powi(2);
    let vx = (3.0 * c.x - 2.0 * d.x - a.x).powi(2);
    let vy = (3.0 * c.y - 2.0 * d.y - a.y).powi(2);
    ux.max(vx) + uy.max(vy)
}

fn half(a: Point, b: Point) -> Point {
    pt(a.x + (b.x - a.x) * 0.5, a.y + (b.y - a.y) * 0.5)
}

fn divide(curve: &Curve, tolerance: f64, depth: u8, out: &mut Vec<Point>) {
    let Curve(a, b, c, d) = *curve;
    let bent = flatness(curve);
    if bent < tolerance || depth == 0 || !bent.is_finite() {
        if out.last().is_none_or(|last| (*last - a).length() > 1.0) {
            out.push(a);
        }
        out.push(d);
        return;
    }
    let (q1, q2, q3) = (half(a, b), half(b, c), half(c, d));
    let (r1, r2) = (half(q1, q2), half(q2, q3));
    let middle = half(r1, r2);
    divide(&Curve(a, q1, r1, middle), tolerance, depth - 1, out);
    divide(&Curve(middle, r2, q3, d), tolerance, depth - 1, out);
}

pub(super) fn flatten(curves: &[Curve], tolerance: f64) -> Vec<Point> {
    let mut out = Vec::new();
    curves.iter().for_each(|curve| divide(curve, tolerance, 24, &mut out));
    out
}

/// Leaves out what is close to a straight line: Ramer, Douglas and Peucker's way.
pub fn simplify(points: &[Point], distance: f64) -> Vec<Point> {
    let mut out = Vec::new();
    let Some(first) = points.first() else { return out };
    out.push(*first);
    // The pieces that are still to be looked at, from the last to the first.
    let mut open = vec![(0, points.len())];
    while let Some((start, end)) = open.pop() {
        let base = Line(points[start], points[end - 1]);
        let far = |at: &usize| {
            let length = (base.1 - base.0).dot(base.1 - base.0);
            let p = points[*at];
            if length == 0.0 {
                return (p - base.0).dot(p - base.0);
            }
            let part = ((p - base.0).dot(base.1 - base.0) / length).clamp(0.0, 1.0);
            let near = base.0 + (base.1 - base.0) * part;
            (p - near).dot(p - near)
        };
        let mut most = (0.0, start + 1);
        for at in start + 1..end.max(1) - 1 {
            let distance = far(&at);
            if distance > most.0 {
                most = (distance, at);
            }
        }
        if most.0.sqrt() > distance {
            open.push((most.1, end));
            open.push((start, most.1 + 1));
        } else {
            out.push(points[end - 1]);
        }
    }
    out
}

/// The points of every piece of a path that begins with a move.
pub(super) fn points_on(segments: &[Segment], tolerance: f64, distance: f64) -> Vec<Vec<Point>> {
    let mut sets: Vec<Vec<Point>> = Vec::new();
    let mut now: Vec<Point> = Vec::new();
    let mut start = pt(0.0, 0.0);
    // Curves that follow each other are taken together.
    let mut curves: Vec<Curve> = Vec::new();
    let end_curves =
        |curves: &mut Vec<Curve>, now: &mut Vec<Point>| now.extend(flatten(&std::mem::take(curves), tolerance));
    for segment in segments {
        match *segment {
            Segment::Move(p) => {
                end_curves(&mut curves, &mut now);
                if !now.is_empty() {
                    sets.push(std::mem::take(&mut now));
                }
                start = p;
                now.push(p);
            }
            Segment::Line(p) => {
                end_curves(&mut curves, &mut now);
                now.push(p);
            }
            Segment::Curve(a, b, p) => {
                let from = curves.last().map(|curve| curve.3).or(now.last().copied()).unwrap_or(start);
                curves.push(Curve(from, a, b, p));
            }
            Segment::Close => {
                end_curves(&mut curves, &mut now);
                now.push(start);
            }
        }
    }
    end_curves(&mut curves, &mut now);
    if !now.is_empty() {
        sets.push(now);
    }
    sets.iter().map(|set| simplify(set, distance)).collect()
}
