//! Points, lines and curves, counted as Excalidraw (MIT) counts them, so that both
//! versions of the app come to the same places.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// Closer than this is the same place.
pub const NEAR: f64 = 10e-5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub const fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

impl Add for Point {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        pt(self.x + other.x, self.y + other.y)
    }
}
impl AddAssign for Point {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        pt(self.x - other.x, self.y - other.y)
    }
}
impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, by: f64) -> Self {
        pt(self.x * by, self.y * by)
    }
}
impl Neg for Point {
    type Output = Self;
    fn neg(self) -> Self {
        pt(-self.x, -self.y)
    }
}

impl Point {
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn to(self, other: Self) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub fn cross(self, other: Self) -> f64 {
        self.x * other.y - other.x * self.y
    }

    pub fn middle(self, other: Self) -> Self {
        pt((self.x + other.x) / 2.0, (self.y + other.y) / 2.0)
    }

    pub fn turned(self, around: Self, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        let Self { x, y } = self - around;
        pt(x * cos - y * sin + around.x, x * sin + y * cos + around.y)
    }

    /// As long as one, unless it has no length at all.
    pub fn unit(self) -> Self {
        let length = self.length();
        if length == 0.0 { pt(0.0, 0.0) } else { pt(self.x / length, self.y / length) }
    }

    pub fn same(self, other: Self) -> bool {
        (self.x - other.x).abs() < NEAR && (self.y - other.y).abs() < NEAR
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// An angle within one turn, if it was at most one turn off.
pub fn within_turn(angle: f64) -> f64 {
    let turn = 2.0 * std::f64::consts::PI;
    if angle < 0.0 {
        angle + turn
    } else if angle >= turn {
        angle - turn
    } else {
        angle
    }
}

/// Rounds like `Math.round` in a browser: halves go up.
pub fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The sign as `Math.sign` in a browser has it, which knows zero.
pub fn sign(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Left, top, right and bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

impl Bounds {
    /// Around nothing yet.
    pub const NONE: Self = Self { x1: f64::INFINITY, y1: f64::INFINITY, x2: f64::NEG_INFINITY, y2: f64::NEG_INFINITY };

    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self { x1, y1, x2, y2 }
    }

    pub fn of(points: impl IntoIterator<Item = Point>) -> Self {
        points.into_iter().fold(Self::NONE, Self::with)
    }

    pub fn with(self, p: Point) -> Self {
        Self { x1: self.x1.min(p.x), y1: self.y1.min(p.y), x2: self.x2.max(p.x), y2: self.y2.max(p.y) }
    }

    pub fn join(self, other: Self) -> Self {
        Self {
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
            x2: self.x2.max(other.x2),
            y2: self.y2.max(other.y2),
        }
    }

    pub fn grown(self, by: f64) -> Self {
        Self { x1: self.x1 - by, y1: self.y1 - by, x2: self.x2 + by, y2: self.y2 + by }
    }

    pub fn moved(self, by: Point) -> Self {
        Self { x1: self.x1 + by.x, y1: self.y1 + by.y, x2: self.x2 + by.x, y2: self.y2 + by.y }
    }

    pub fn width(&self) -> f64 {
        self.x2 - self.x1
    }

    pub fn height(&self) -> f64 {
        self.y2 - self.y1
    }

    pub fn is_empty(&self) -> bool {
        self.x1 > self.x2 || self.y1 > self.y2
    }

    pub fn center(&self) -> Point {
        pt((self.x1 + self.x2) / 2.0, (self.y1 + self.y2) / 2.0)
    }

    pub fn start(&self) -> Point {
        pt(self.x1, self.y1)
    }

    pub fn end(&self) -> Point {
        pt(self.x2, self.y2)
    }

    /// From the left at the top, with the clock.
    pub fn corners(&self) -> [Point; 4] {
        [pt(self.x1, self.y1), pt(self.x2, self.y1), pt(self.x2, self.y2), pt(self.x1, self.y2)]
    }

    pub fn holds(&self, other: &Self) -> bool {
        self.x1 <= other.x1 && self.y1 <= other.y1 && self.x2 >= other.x2 && self.y2 >= other.y2
    }

    pub fn has(&self, p: Point) -> bool {
        p.x >= self.x1 && p.x <= self.x2 && p.y >= self.y1 && p.y <= self.y2
    }

    pub fn meets(&self, other: &Self) -> bool {
        self.x1 < other.x2 && self.y1 < other.y2 && self.x2 > other.x1 && self.y2 > other.y1
    }
}

/// A straight piece between two points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line(pub Point, pub Point);

impl Line {
    pub fn length(&self) -> f64 {
        self.0.to(self.1)
    }

    pub fn turned(self, around: Point, angle: f64) -> Self {
        Self(self.0.turned(around, angle), self.1.turned(around, angle))
    }

    pub fn distance(&self, p: Point) -> f64 {
        let (from, along) = (p - self.0, self.1 - self.0);
        let length = along.dot(along);
        let part = if length == 0.0 { -1.0 } else { from.dot(along) / length };
        let nearest = if part < 0.0 {
            self.0
        } else if part > 1.0 {
            self.1
        } else {
            self.0 + along * part
        };
        (p - nearest).length()
    }

    pub fn has(&self, p: Point) -> bool {
        self.distance(p) < NEAR
    }

    /// Where the lines meet that go on beyond both ends.
    pub fn cross_endless(&self, other: &Self) -> Option<Point> {
        let (a1, b1) = (self.1.y - self.0.y, self.0.x - self.1.x);
        let (a2, b2) = (other.1.y - other.0.y, other.0.x - other.1.x);
        let d = a1 * b2 - a2 * b1;
        if d == 0.0 {
            return None;
        }
        let c1 = a1 * self.0.x + b1 * self.0.y;
        let c2 = a2 * other.0.x + b2 * other.0.y;
        Some(pt((c1 * b2 - c2 * b1) / d, (a1 * c2 - a2 * c1) / d))
    }

    /// Where the two pieces meet, their ends included.
    pub fn cross(&self, other: &Self) -> Option<Point> {
        self.cross_endless(other).filter(|p| other.has(*p) && self.has(*p))
    }

    /// Whether two pieces meet anywhere, also when one only ends at the other.
    pub fn touches(&self, other: &Self) -> bool {
        let boxes = |line: &Self| Bounds::of([line.0, line.1]);
        let (a, b) = (boxes(self), boxes(other));
        let close = a.x1 <= b.x2 && a.x2 >= b.x1 && a.y1 <= b.y2 && a.y2 >= b.y1;
        let divides = |line: &Self, ends: &Self| {
            let side = |p: Point| (line.1 - line.0).cross(p - line.0);
            let (one, two) = (side(ends.0), side(ends.1));
            one.abs() < 1e-6 || two.abs() < 1e-6 || (one < 0.0) != (two < 0.0)
        };
        close && divides(self, other) && divides(other, self)
    }

    /// Whether two pieces meet anywhere but at the start of the other.
    pub fn crosses(&self, other: &Self) -> bool {
        let (r, s) = (self.1 - self.0, other.1 - other.0);
        let d = r.cross(s);
        if d == 0.0 {
            return false;
        }
        let i = other.0 - self.0;
        let (u, t) = (i.cross(r) / d, i.cross(s) / d);
        u != 0.0 && (0.0..1.0).contains(&t) && (0.0..1.0).contains(&u)
    }
}

/// A cubic curve: start, two handles and end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve(pub Point, pub Point, pub Point, pub Point);

impl Curve {
    pub fn at(&self, t: f64) -> Point {
        let u = 1.0 - t;
        self.0 * u.powi(3) + self.1 * (3.0 * u.powi(2) * t) + self.2 * (3.0 * u * t.powi(2)) + self.3 * t.powi(3)
    }

    /// Where it goes at a place, not as long as one.
    pub fn along(&self, t: f64) -> Point {
        let u = 1.0 - t;
        (self.1 - self.0) * (3.0 * u * u) + (self.2 - self.1) * (6.0 * u * t) + (self.3 - self.2) * (3.0 * t * t)
    }

    pub fn map(self, f: impl Fn(Point) -> Point) -> Self {
        Self(f(self.0), f(self.1), f(self.2), f(self.3))
    }

    /// What it doesn't reach beyond.
    pub fn bounds(&self) -> Bounds {
        let side = |p: [f64; 4]| {
            // The places where it turns back, from its derivative.
            let a = 3.0 * (-p[0] + 3.0 * p[1] - 3.0 * p[2] + p[3]);
            let b = 6.0 * (p[0] - 2.0 * p[1] + p[2]);
            let c = 3.0 * (p[1] - p[0]);
            let d = b * b - 4.0 * a * c;
            if d < 0.0 {
                return [None, None];
            }
            let root = |sign: f64| if a == 0.0 { -c / b } else { (-b + sign * d.sqrt()) / (2.0 * a) };
            [Some(root(1.0)), Some(root(-1.0))]
        };
        let turns = side([self.0.x, self.1.x, self.2.x, self.3.x])
            .into_iter()
            .chain(side([self.0.y, self.1.y, self.2.y, self.3.y]));
        let ends = Bounds::of([self.0, self.3]);
        turns.flatten().filter(|t| *t > 0.0 && *t < 1.0).fold(ends, |all, t| all.with(self.at(t)))
    }
}

/// Whether a point lies in a closed shape with straight sides.
pub fn inside(shape: &[Point], p: Point) -> bool {
    let mut inside = false;
    let Some(mut before) = shape.last().copied() else { return false };
    for &now in shape {
        if (now.y > p.y) != (before.y > p.y) && p.x < (before.x - now.x) * (p.y - now.y) / (before.y - now.y) + now.x {
            inside = !inside;
        }
        before = now;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_meet_where_they_should() {
        let (a, b) = (Line(pt(0.0, 0.0), pt(10.0, 10.0)), Line(pt(0.0, 10.0), pt(10.0, 0.0)));
        assert_eq!(a.cross(&b), Some(pt(5.0, 5.0)));
        assert!(a.crosses(&b));
        assert_eq!(a.cross(&Line(pt(20.0, 0.0), pt(20.0, 30.0))), None);
        assert_eq!(a.cross_endless(&Line(pt(20.0, 0.0), pt(20.0, 30.0))), Some(pt(20.0, 20.0)));
        assert!((a.distance(pt(0.0, 10.0)) - 50f64.sqrt()).abs() < 1e-9);
        assert_eq!(a.distance(pt(13.0, 14.0)), 5.0);
    }

    #[test]
    fn a_curve_reaches_beyond_its_ends() {
        let arch = Curve(pt(0.0, 0.0), pt(0.0, 40.0), pt(100.0, 40.0), pt(100.0, 0.0));
        assert_eq!(arch.bounds(), Bounds::new(0.0, 0.0, 100.0, 30.0));
        assert_eq!(arch.at(0.5), pt(50.0, 30.0));
        let straight = Curve(pt(0.0, 0.0), pt(1.0, 1.0), pt(2.0, 2.0), pt(3.0, 3.0));
        assert_eq!(straight.bounds(), Bounds::new(0.0, 0.0, 3.0, 3.0));
    }

    #[test]
    fn a_point_is_in_a_shape_or_not() {
        let square = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)];
        assert!(inside(&square, pt(5.0, 5.0)) && !inside(&square, pt(15.0, 5.0)) && !inside(&[], pt(0.0, 0.0)));
    }
}
