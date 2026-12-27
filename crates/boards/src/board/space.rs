//! Geometry of a surface that is moved and scaled behind a window.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The point `p` of the surface appears in the window at `p * k + (x, y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub k: f64,
}

pub const SMALLEST: f64 = 0.1;
pub const LARGEST: f64 = 4.0;

/// Halves go up, also below zero, so that places come out as they always have.
pub fn round(n: f64) -> f64 {
    (n + 0.5).floor()
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn plus(self, by: Self) -> Self {
        Self::new(self.x + by.x, self.y + by.y)
    }

    pub fn minus(self, by: Self) -> Self {
        Self::new(self.x - by.x, self.y - by.y)
    }

    pub fn far(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// Part of the way to another point.
    pub fn towards(self, to: Self, t: f64) -> Self {
        Self::new(self.x + (to.x - self.x) * t, self.y + (to.y - self.y) * t)
    }

    /// As Rune takes it.
    pub fn f32(self) -> [f32; 2] {
        [self.x as f32, self.y as f32]
    }
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn at(at: Point, size: Size) -> Self {
        Self::new(at.x, at.y, size.width, size.height)
    }

    pub fn around_middle(middle: Point, size: Size) -> Self {
        Self::new(middle.x - size.width / 2.0, middle.y - size.height / 2.0, size.width, size.height)
    }

    /// The box between two corners, in whichever order they come.
    pub fn spanning(a: Point, b: Point) -> Self {
        Self::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
    }

    /// The smallest box around all of them.
    pub fn around(all: impl IntoIterator<Item = Self>) -> Option<Self> {
        let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for one in all {
            left = left.min(one.x);
            top = top.min(one.y);
            right = right.max(one.right());
            bottom = bottom.max(one.bottom());
        }
        (left <= right).then(|| Self::new(left, top, right - left, bottom - top))
    }

    pub fn corner(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    pub fn middle(self) -> Point {
        Point::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn shifted(self, by: Point) -> Self {
        Self::new(self.x + by.x, self.y + by.y, self.width, self.height)
    }

    /// Larger by this much at every side.
    pub fn grown(self, by: f64) -> Self {
        Self::new(self.x - by, self.y - by, self.width + 2.0 * by, self.height + 2.0 * by)
    }

    /// As Rune takes it.
    pub fn f32(self) -> [f32; 4] {
        [self.x as f32, self.y as f32, self.width as f32, self.height as f32]
    }

    pub fn holds(self, p: Point, slack: f64) -> bool {
        let around = self.grown(slack);
        p.x >= around.x && p.x <= around.right() && p.y >= around.y && p.y <= around.bottom()
    }

    /// Whether they are nearer to each other than the gap.
    pub fn touches(self, other: Self, gap: f64) -> bool {
        self.x < other.right() + gap
            && other.x < self.right() + gap
            && self.y < other.bottom() + gap
            && other.y < self.bottom() + gap
    }
}

impl View {
    pub const fn new(x: f64, y: f64, k: f64) -> Self {
        Self { x, y, k }
    }

    pub fn to_window(self, p: Point) -> Point {
        Point::new(p.x * self.k + self.x, p.y * self.k + self.y)
    }

    pub fn to_surface(self, p: Point) -> Point {
        Point::new((p.x - self.x) / self.k, (p.y - self.y) / self.k)
    }

    pub fn moved(self, by: Point) -> Self {
        Self::new(self.x + by.x, self.y + by.y, self.k)
    }

    /// Scales to `k` while the surface under `at` stays where it is.
    pub fn zoomed(self, at: Point, k: f64) -> Self {
        let next = k.clamp(SMALLEST, LARGEST);
        let by = next / self.k;
        Self::new(at.x - (at.x - self.x) * by, at.y - (at.y - self.y) * by, next)
    }

    /// The view that puts `p` in the middle of the window.
    pub fn centred_on(p: Point, window: Size, k: f64) -> Self {
        Self::new(window.width / 2.0 - p.x * k, window.height / 2.0 - p.y * k, k)
    }

    /// Shows all of the box, no larger than it is.
    pub fn fitting(all: Rect, window: Size, margin: f64) -> Self {
        let room = |length: f64| (length - 2.0 * margin).max(1.0);
        let k = (room(window.width) / all.width.max(1.0)).min(room(window.height) / all.height.max(1.0));
        Self::centred_on(all.middle(), window, k.clamp(SMALLEST, 1.0))
    }

    /// Moves as little as it takes to bring the box into the window.
    pub fn revealing(self, one: Rect, window: Size, margin: f64) -> Self {
        let shift = |start: f64, length: f64, room: f64| {
            let end = start + length;
            // Something larger than the window shows its beginning.
            if start < margin || length > room - 2.0 * margin {
                margin - start
            } else if end > room - margin {
                room - margin - end
            } else {
                0.0
            }
        };
        let at = self.to_window(one.corner());
        let x = shift(at.x, one.width * self.k, window.width);
        self.moved(Point::new(x, shift(at.y, one.height * self.k, window.height)))
    }

    /// Part of the way to another view. Every point moves in a straight line.
    pub fn towards(self, to: Self, t: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        Self::new(mix(self.x, to.x), mix(self.y, to.y), mix(self.k, to.k))
    }
}

/// How much one event of a wheel scales. A mouse sends about 100 for a notch and a
/// pinch on a trackpad a stream of small numbers; both should feel the same.
pub fn wheel_scale(delta: f64) -> f64 {
    (-delta.clamp(-24.0, 24.0) * 0.0095).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Size = Size::new(800.0, 600.0);
    const PLAIN: View = View::new(0.0, 0.0, 1.0);

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.005, "{a} isn't {b}");
    }

    #[test]
    fn zooming_keeps_the_surface_under_the_pointer_in_place() {
        let (view, at) = (View::new(37.0, -12.0, 0.8), Point::new(210.0, 340.0));
        let (before, after) = (view.to_surface(at), view.zoomed(at, 1.9).to_surface(at));
        close(after.x, before.x);
        close(after.y, before.y);
    }

    #[test]
    fn zooming_stops_at_the_limits_without_drifting() {
        let view = View::new(10.0, 20.0, LARGEST);
        assert_eq!(view.zoomed(Point::new(300.0, 200.0), 99.0), view);
        assert_eq!(view.zoomed(Point::default(), 0.0001).k, SMALLEST);
    }

    #[test]
    fn a_mouse_wheel_takes_even_steps_and_a_pinch_fine_ones() {
        assert_eq!(wheel_scale(100.0), wheel_scale(120.0));
        close(wheel_scale(100.0) * wheel_scale(-100.0), 1.0);
        assert!(wheel_scale(-2.0) > 1.0 && wheel_scale(-2.0) < 1.03);
    }

    #[test]
    fn a_large_box_is_shown_whole_and_centred() {
        let all = Rect::new(-2000.0, 100.0, 3000.0, 500.0);
        let view = View::fitting(all, WINDOW, 50.0);
        let (a, b) = (view.to_window(all.corner()), view.to_window(Point::new(1000.0, 600.0)));
        close(a.x, 50.0);
        close(b.x, 750.0);
        close(a.y + b.y, 600.0);
    }

    #[test]
    fn a_small_box_is_not_blown_up() {
        assert_eq!(View::fitting(Rect::new(0.0, 0.0, 10.0, 10.0), WINDOW, 48.0), View::new(395.0, 295.0, 1.0));
    }

    #[test]
    fn a_box_comes_into_view_by_the_shortest_way() {
        let seen = Rect::new(100.0, 100.0, 50.0, 20.0);
        assert_eq!(PLAIN.revealing(seen, WINDOW, 32.0), PLAIN);
        let right = Rect::new(790.0, 100.0, 50.0, 20.0);
        assert_eq!(PLAIN.revealing(right, WINDOW, 10.0), View::new(-50.0, 0.0, 1.0));
        let above = Rect::new(100.0, -30.0, 50.0, 20.0);
        assert_eq!(PLAIN.revealing(above, WINDOW, 10.0), View::new(0.0, 40.0, 1.0));
    }

    #[test]
    fn what_does_not_fit_shows_its_beginning() {
        assert_eq!(PLAIN.revealing(Rect::new(300.0, 100.0, 2000.0, 20.0), WINDOW, 10.0).x, -290.0);
    }

    #[test]
    fn a_box_goes_around_several() {
        let all = [Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(-5.0, 20.0, 5.0, 5.0)];
        assert_eq!(Rect::around(all), Some(Rect::new(-5.0, 0.0, 15.0, 25.0)));
        assert_eq!(Rect::around([]), None);
    }

    #[test]
    fn a_box_spans_two_corners_in_any_order() {
        assert_eq!(Rect::spanning(Point::new(5.0, 9.0), Point::new(1.0, 2.0)), Rect::new(1.0, 2.0, 4.0, 7.0));
    }

    #[test]
    fn boxes_touch_when_nearer_than_the_gap() {
        let (a, b) = (Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(14.0, 0.0, 10.0, 10.0));
        assert!(!a.touches(b, 0.0));
        assert!(a.touches(b, 5.0));
    }

    #[test]
    fn views_glide_in_a_straight_line() {
        let (from, to, p) = (PLAIN, View::new(100.0, 50.0, 2.0), Point::new(30.0, 40.0));
        let (a, half, b) = (from.to_window(p), from.towards(to, 0.5).to_window(p), to.to_window(p));
        close(half.x, (a.x + b.x) / 2.0);
        close(half.y, (a.y + b.y) / 2.0);
    }
}
