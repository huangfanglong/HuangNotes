//! The ways lines take between notes, so that several between the same two stay apart.

use std::collections::HashMap;

use rune::{Color, Path, Shape};

use super::space::{Point, Rect};

/// A curve from one point to another that is pulled towards `via`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    pub from: Point,
    pub via: Point,
    pub to: Point,
}

/// How far each line keeps from the straight way, in steps. The first, third and fifth
/// of the lines between two notes get -1, 0 and 1. A line that runs the other way sees
/// left and right swapped, which the sign makes up for.
pub fn fan(lines: &[(&str, &str)]) -> Vec<f64> {
    let mut groups: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (at, &(from, to)) in lines.iter().enumerate() {
        groups.entry((from.min(to), from.max(to))).or_default().push(at);
    }
    let mut out = vec![0.0; lines.len()];
    for group in groups.values() {
        for (at, &line) in group.iter().enumerate() {
            let step = at as f64 - (group.len() - 1) as f64 / 2.0;
            let (from, to) = lines[line];
            out[line] = if from < to || step == 0.0 { step } else { -step };
        }
    }
    out
}

impl Route {
    /// A curve whose middle is `aside` away from the straight line, to its left.
    pub fn curve(from: Point, to: Point, aside: f64) -> Self {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = if dx == 0.0 && dy == 0.0 { 1.0 } else { dx.hypot(dy) };
        // The middle of a curve is half as far out as the point that pulls it.
        let pull = 2.0 * aside / length;
        let via = Point::new((from.x + to.x) / 2.0 + dy * pull, (from.y + to.y) / 2.0 - dx * pull);
        Self { from, via, to }
    }

    pub fn at(self, t: f64) -> Point {
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        Point::new(a * self.from.x + b * self.via.x + c * self.to.x, a * self.from.y + b * self.via.y + c * self.to.y)
    }

    /// The direction of the curve at `t`, as an angle.
    pub fn angle(self, t: f64) -> f64 {
        let x = (1.0 - t) * (self.via.x - self.from.x) + t * (self.to.x - self.via.x);
        let y = (1.0 - t) * (self.via.y - self.from.y) + t * (self.to.y - self.via.y);
        y.atan2(x)
    }

    /// From end to end, as the crow flies.
    pub fn length(self) -> f64 {
        self.from.far(self.to)
    }

    fn turned(self) -> Self {
        Self { from: self.to, via: self.via, to: self.from }
    }

    /// The part between two places, which is a curve of the same kind.
    fn part(self, start: f64, end: f64) -> Self {
        let blend = |from: f64, via: f64, to: f64| {
            (1.0 - start) * (1.0 - end) * from + (start * (1.0 - end) + end * (1.0 - start)) * via + start * end * to
        };
        let via = Point::new(blend(self.from.x, self.via.x, self.to.x), blend(self.from.y, self.via.y, self.to.y));
        Self { from: self.at(start), via, to: self.at(end) }
    }

    /// Where along the curve it leaves a shape that it starts in.
    fn exit(self, inside: impl Fn(Point) -> bool) -> f64 {
        // Coarse steps first: a curve can touch the shape again further on.
        let step = (1..=20).find(|i| !inside(self.at(f64::from(*i) / 20.0)));
        let (mut low, mut high) = step.map_or((1.0, 1.0), |i| (f64::from(i - 1) / 20.0, f64::from(i) / 20.0));
        for _ in 0..12 {
            let half = (low + high) / 2.0;
            if inside(self.at(half)) { low = half } else { high = half }
        }
        high
    }

    /// Cuts off what lies inside the shapes at both ends. Nothing may be left.
    pub fn trimmed(self, at_start: impl Fn(Point) -> bool, at_end: impl Fn(Point) -> bool) -> Option<Self> {
        let start = self.exit(at_start);
        let end = 1.0 - self.turned().exit(at_end);
        (end - start > 0.02).then(|| self.part(start, end))
    }

    /// How far a point is from the curve.
    pub fn far(self, p: Point) -> f64 {
        const PIECES: i32 = 24;
        let place = |i: i32| self.at(f64::from(i) / f64::from(PIECES));
        let pieces = (0..PIECES).map(|i| {
            let (a, b) = (place(i), place(i + 1));
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let long = dx * dx + dy * dy;
            let along = if long == 0.0 { 0.0 } else { ((p.x - a.x) * dx + (p.y - a.y) * dy) / long };
            p.far(a.towards(b, along.clamp(0.0, 1.0)))
        });
        pieces.fold(f64::INFINITY, f64::min)
    }

    /// The box around the curve and the point that pulls it.
    pub fn bounds(self) -> Rect {
        let (start, end) = (Rect::spanning(self.from, self.via), Rect::spanning(self.via, self.to));
        Rect::around([start, end]).unwrap_or(start)
    }

    /// The curve for a drawing, moved by `by`.
    pub fn path(self, by: Point) -> Path {
        let [from, via, to] = [self.from, self.via, self.to].map(|p| p.plus(by).f32());
        Path::new().move_to(from).quad_to(via, to)
    }

    /// Adds an arrow at its end.
    pub fn tip(self, shape: Shape, by: Point, length: f64, color: Color) -> Shape {
        shape.fill(self.arrow(length).map(|p| p.plus(by).f32()).to_vec(), color)
    }

    /// The three corners of an arrow whose tip is where the curve ends.
    pub fn arrow(self, length: f64) -> [Point; 3] {
        let angle = self.angle(1.0);
        let corner = |turn: f64| {
            Point::new(self.to.x - length * (angle + turn).cos(), self.to.y - length * (angle + turn).sin())
        };
        [self.to, corner(0.42), corner(-0.42)]
    }

    /// Where along the curve a level label goes. Side by side, the labels of lines that
    /// run across are above each other anyway. On upright lines they would be next to each
    /// other and overlap, so there they also move up and down.
    pub fn label_at(self, step: f64, spacing: f64, height: f64) -> f64 {
        let (dx, dy, length) = (self.to.x - self.from.x, self.to.y - self.from.y, self.length());
        if step == 0.0 || length == 0.0 {
            return 0.5;
        }
        let missing = height - spacing * dx.abs() / length;
        if missing <= 0.0 || dy.abs() < 0.2 * length {
            return 0.5;
        }
        // The way the curve itself moves its middle, so that both add up.
        let down = if dx == 0.0 { (step * dy).signum() } else { -(step * dx).signum() };
        (0.5 + down * step.abs() * missing / dy).clamp(0.12, 0.88)
    }
}

pub fn in_circle(centre: Point, radius: f64) -> impl Fn(Point) -> bool {
    move |p| p.far(centre) < radius
}

pub fn in_box(one: Rect, gap: f64) -> impl Fn(Point) -> bool {
    let around = one.grown(gap);
    move |p| p.x > around.x && p.x < around.right() && p.y > around.y && p.y < around.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACING: f64 = 24.0;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn close(a: f64, b: f64, slack: f64) {
        assert!((a - b).abs() < slack, "{a} isn't {b}");
    }

    #[test]
    fn a_single_line_stays_straight() {
        assert_eq!(fan(&[("a", "b"), ("b", "c")]), [0.0, 0.0]);
    }

    #[test]
    fn lines_between_the_same_two_notes_spread_whichever_way_they_run() {
        let lines = [("a", "b"), ("b", "a"), ("a", "b")];
        let end = |name: &str| if name == "a" { p(0.0, 0.0) } else { p(300.0, 0.0) };
        let middle =
            |(&(from, to), step): (&(&str, &str), f64)| Route::curve(end(from), end(to), step * SPACING).at(0.5).y;
        let mut middles: Vec<f64> = lines.iter().zip(fan(&lines)).map(middle).collect();
        middles.sort_by(f64::total_cmp);
        for (found, wanted) in middles.into_iter().zip([-SPACING, 0.0, SPACING]) {
            close(found, wanted, 0.005);
        }
    }

    #[test]
    fn two_lines_keep_clear_of_each_other() {
        assert_eq!(fan(&[("a", "b"), ("a", "b")]), [-0.5, 0.5]);
        assert_eq!(fan(&[("a", "b"), ("b", "a")]), [-0.5, -0.5]);
    }

    #[test]
    fn a_curve_is_as_far_aside_in_the_middle_as_asked() {
        let route = Route::curve(p(0.0, 0.0), p(100.0, 0.0), 20.0);
        assert_eq!(route.at(0.5), p(50.0, -20.0));
        close(route.angle(0.5), 0.0, 0.005);
        assert_eq!(route.via, p(50.0, -40.0));
    }

    #[test]
    fn a_curve_is_cut_at_the_edges_of_circles_and_boxes() {
        let (a, b) = (p(0.0, 0.0), p(200.0, 0.0));
        let round = Route::curve(a, b, 0.0).trimmed(in_circle(a, 10.0), in_circle(b, 25.0)).unwrap();
        close(round.from.x, 10.0, 0.5);
        close(round.to.x, 175.0, 0.5);

        let bent = Route::curve(a, p(300.0, 160.0), 30.0);
        let (from, to) = (Rect::new(-40.0, -20.0, 80.0, 40.0), Rect::new(260.0, 140.0, 80.0, 40.0));
        let square = bent.trimmed(in_box(from, 4.0), in_box(to, 6.0)).unwrap();
        assert!(!in_box(from, 3.5)(square.from) && in_box(from, 5.0)(square.from));
        assert!(!in_box(to, 5.5)(square.to) && in_box(to, 7.0)(square.to));
        // What is left is still the same curve.
        let there = square.at(0.3);
        let away = (0..=1000).map(|i| bent.at(f64::from(i) / 1000.0).far(there)).fold(f64::MAX, f64::min);
        assert!(away < 0.3);
    }

    #[test]
    fn a_curve_is_gone_when_the_shapes_overlap() {
        let (a, b) = (p(0.0, 0.0), p(20.0, 0.0));
        assert_eq!(Route::curve(a, b, 0.0).trimmed(in_circle(a, 15.0), in_circle(b, 15.0)), None);
        assert_eq!(Route::curve(a, a, 0.0).trimmed(in_circle(a, 15.0), in_circle(a, 15.0)), None);
    }

    #[test]
    fn a_point_near_a_curve_is_told_from_one_that_is_not() {
        let route = Route::curve(p(0.0, 0.0), p(100.0, 0.0), 20.0);
        close(route.far(p(50.0, -25.0)), 5.0, 0.1);
        close(route.far(p(50.0, 0.0)), 20.0, 0.1);
        close(route.far(p(-3.0, 4.0)), 5.0, 0.1);
        assert_eq!(route.bounds(), Rect::new(0.0, -40.0, 100.0, 40.0));
    }

    #[test]
    fn a_curve_ends_in_an_arrow_that_points_along_it() {
        let [tip, left, right] = Route::curve(p(0.0, 0.0), p(0.0, 50.0), 0.0).arrow(10.0);
        assert_eq!(tip, p(0.0, 50.0));
        close(left.y, right.y, 0.005);
        assert!(left.y < 45.0);
        close(left.x + right.x, 0.0, 0.005);
    }

    #[test]
    fn labels_stay_above_each_other_whichever_way_the_lines_run() {
        let lines = [("a", "b"), ("b", "a"), ("a", "b")];
        for (dx, dy) in [(300.0, 0.0), (0.0, 300.0), (0.0, -300.0), (160.0, 260.0), (-160.0, 260.0), (260.0, -90.0)] {
            let end = |name: &str| if name == "a" { p(0.0, 0.0) } else { p(dx, dy) };
            let height = |(&(from, to), step): (&(&str, &str), f64)| {
                let route = Route::curve(end(from), end(to), step * SPACING);
                route.at(route.label_at(step, SPACING, 22.0)).y
            };
            let mut heights: Vec<f64> = lines.iter().zip(fan(&lines)).map(height).collect();
            heights.sort_by(f64::total_cmp);
            assert!(heights[1] - heights[0] > 17.0 && heights[2] - heights[1] > 17.0, "{dx} {dy}: {heights:?}");
        }
    }

    #[test]
    fn a_single_label_goes_to_the_middle() {
        assert_eq!(Route::curve(p(0.0, 0.0), p(0.0, 90.0), 0.0).label_at(0.0, SPACING, 22.0), 0.5);
    }
}
