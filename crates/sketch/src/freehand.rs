//! The outline of a stroke of a pen, thicker where it was slow or pressed hard. Ported
//! from perfect-freehand 1.2.0, MIT, Copyright (c) Stephen Ruiz Ltd, with the settings
//! that Excalidraw uses.

use std::f64::consts::PI;

use crate::element::Freedraw;
use crate::math::{Point, pt};

const THINNING: f64 = 0.6;
const SMOOTHING: f64 = 0.5;
const STREAMLINE: f64 = 0.5;
const PRESSURE_CHANGE: f64 = 0.275;
/// A trace more than a half turn, so that the pieces of a cap overlap.
const HALF_TURN: f64 = PI + 0.0001;

struct Step {
    point: Point,
    pressure: f64,
    /// Where it came from.
    vector: Point,
    distance: f64,
    length: f64,
}

fn radius(size: f64, pressure: f64) -> f64 {
    size * ((0.5 - THINNING * (0.5 - pressure)) * PI / 2.0).sin()
}

fn between(a: Point, b: Point, t: f64) -> Point {
    a + (b - a) * t
}

fn across(v: Point) -> Point {
    pt(v.y, -v.x)
}

fn turned(p: Point, around: Point, angle: f64) -> Point {
    let (sin, cos) = angle.sin_cos();
    let d = p - around;
    pt(d.x * cos - d.y * sin + around.x, d.x * sin + d.y * cos + around.y)
}

/// Unlike `Point::unit`, nothing has no direction here and gives nothing usable.
fn unit(v: Point) -> Point {
    let length = v.x.hypot(v.y);
    pt(v.x / length, v.y / length)
}

/// The points of a stroke, moved closer to where the hand meant them to be.
fn steps(points: &[(Point, Option<f64>)], size: f64) -> Vec<Step> {
    let pull = 0.15 + (1.0 - STREAMLINE) * 0.85;
    let mut all = points.to_vec();
    if let [first, last] = all[..] {
        all = vec![first];
        all.extend((1..5).map(|i| (between(first.0, last.0, f64::from(i) / 4.0), None)));
    }
    if let [only] = all[..] {
        all.push((only.0 + pt(1.0, 1.0), only.1));
    }
    let Some(first) = all.first() else { return Vec::new() };
    let pressure = |given: Option<f64>, usual: f64| given.filter(|p| *p >= 0.0).unwrap_or(usual);
    let mut out = vec![Step {
        point: first.0,
        pressure: pressure(first.1, 0.25),
        vector: pt(1.0, 1.0),
        distance: 0.0,
        length: 0.0,
    }];
    let (mut length, mut begun) = (0.0, false);
    let mut before = first.0;
    for (at, (p, pressed)) in all.iter().enumerate().skip(1) {
        let point = between(before, *p, pull);
        if point == before {
            continue;
        }
        let distance = (point.y - before.y).hypot(point.x - before.x);
        length += distance;
        // The beginning is too short to tell where it goes.
        if at + 1 < all.len() && !begun {
            if length < size {
                continue;
            }
            begun = true;
        }
        out.push(Step { point, pressure: pressure(*pressed, 0.5), vector: unit(before - point), distance, length });
        before = point;
    }
    out[0].vector = out.get(1).map_or(pt(0.0, 0.0), |step| step.vector);
    out
}

fn simulated(before: f64, distance: f64, size: f64) -> f64 {
    let speed = (distance / size).min(1.0);
    let slow = (1.0 - speed).min(1.0);
    (before + (slow - before) * (speed * PRESSURE_CHANGE)).min(1.0)
}

fn outline(steps: &[Step], size: f64, simulate: bool) -> Vec<Point> {
    let (Some(first), Some(last)) = (steps.first(), steps.last()) else { return Vec::new() };
    if size <= 0.0 {
        return Vec::new();
    }
    let total = last.length;
    let least = (size * SMOOTHING).powi(2);
    let mut pressure_before = steps.iter().take(10).fold(first.pressure, |all, step| {
        let pressure = if simulate { simulated(all, step.distance, size) } else { step.pressure };
        (all + pressure) / 2.0
    });
    let mut width = radius(size, last.pressure);
    let mut first_width = None;
    let mut vector_before = first.vector;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut last_left, mut last_right) = (first.point, first.point);
    let mut was_corner = false;
    for (at, step) in steps.iter().enumerate() {
        let next = steps.get(at + 1);
        // The end of a stroke trembles.
        if next.is_some() && total - step.length < 3.0 {
            continue;
        }
        let pressure = if simulate { simulated(pressure_before, step.distance, size) } else { step.pressure };
        width = radius(size, pressure);
        first_width.get_or_insert(width);
        width = width.max(0.01);
        let next_vector = next.unwrap_or(step).vector;
        let forward = if next.is_some() { step.vector.dot(next_vector) } else { 1.0 };
        let turns = step.vector.dot(vector_before) < 0.0 && !was_corner;
        let will_turn = forward < 0.0;
        if turns || will_turn {
            let offset = across(vector_before) * width;
            let mut t = 0.0;
            while t <= 1.0 {
                last_left = turned(step.point - offset, step.point, HALF_TURN * t);
                left.push(last_left);
                last_right = turned(step.point + offset, step.point, HALF_TURN * -t);
                right.push(last_right);
                t += 1.0 / 13.0;
            }
            was_corner |= will_turn;
            continue;
        }
        was_corner = false;
        if next.is_none() {
            let offset = across(step.vector) * width;
            left.push(step.point - offset);
            right.push(step.point + offset);
            continue;
        }
        let offset = across(between(next_vector, step.vector, forward)) * width;
        let square = |a: Point, b: Point| (a - b).dot(a - b);
        let (l, r) = (step.point - offset, step.point + offset);
        if at <= 1 || square(last_left, l) > least {
            left.push(l);
            last_left = l;
        }
        if at <= 1 || square(last_right, r) > least {
            right.push(r);
            last_right = r;
        }
        pressure_before = pressure;
        vector_before = step.vector;
    }
    if steps.len() == 1 {
        // Only a dot.
        let beside = first.point + pt(1.0, 1.0);
        let start = first.point + unit(across(first.point - beside)) * -first_width.unwrap_or(width);
        return (1..=13).map(|i| turned(start, first.point, HALF_TURN * 2.0 * (f64::from(i) / 13.0))).collect();
    }
    let mut start_cap = Vec::new();
    if let Some(from) = right.first() {
        let mut t = 1.0 / 13.0;
        while t <= 1.0 {
            start_cap.push(turned(*from, first.point, HALF_TURN * t));
            t += 1.0 / 13.0;
        }
    }
    let end = last.point + across(-last.vector) * width;
    let mut end_cap = Vec::new();
    let mut t = 1.0 / 29.0;
    while t < 1.0 {
        end_cap.push(turned(end, last.point, HALF_TURN * 3.0 * t));
        t += 1.0 / 29.0;
    }
    right.reverse();
    [left, end_cap, right, start_cap].concat()
}

/// The corners of the outline of a stroke. It is smooth where it goes from the middle of
/// one side to the middle of the next.
pub fn stroke(stroke: &Freedraw, width: f64) -> Vec<Point> {
    let points: Vec<(Point, Option<f64>)> = if stroke.simulate {
        stroke.points.iter().map(|p| (*p, None)).collect()
    } else if stroke.points.is_empty() {
        vec![(pt(0.0, 0.0), Some(0.5))]
    } else {
        stroke.points.iter().enumerate().map(|(at, p)| (*p, stroke.pressures.get(at).copied())).collect()
    };
    let size = width * 4.25;
    outline(&steps(&points, size), size, stroke.simulate)
}
