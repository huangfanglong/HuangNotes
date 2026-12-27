//! The window onto a board: what it shows, and how wheel, fingers and keys move it.

use std::cell::Cell;

use rune::KeyEvent;

use super::motion::Tween;
use super::space::{Point, Rect, Size, View, wheel_scale};
use super::way::{is, main_key};

/// Something dragged this near to the edge moves the view along, by so much each time.
const EDGE: f64 = 40.0;
const FASTEST: f64 = 14.0;
const TIMES_A_SECOND: f64 = 60.0;
/// What is brought into view also clears the bars at the edge.
const MARGIN: f64 = 56.0;
/// What is shown whole keeps this far from the edge.
const AROUND: f64 = 48.0;

pub struct Viewport {
    view: View,
    size: Size,
    /// Its corner in the app's window.
    corner: Point,
    /// If everything would be smaller than this, the board opens with its middle instead.
    least: f64,
    /// The writer moved the view, so new content no longer may.
    theirs: bool,
    glide: Option<(Tween, View, View)>,
    /// How fast the view goes along with what is dragged, and since when.
    drift: Option<(Point, f64)>,
    /// Nothing glides for who doesn't want that. Only a view gets to know it.
    pub motionless: Cell<bool>,
}

impl Viewport {
    pub fn new(least: f64) -> Self {
        Self {
            view: View::new(0.0, 0.0, 1.0),
            size: Size::default(),
            corner: Point::default(),
            least,
            theirs: false,
            glide: None,
            drift: None,
            motionless: Cell::new(false),
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Where the view will be when it is at rest.
    fn goal(&self) -> View {
        self.glide.map_or(self.view, |(_, _, to)| to)
    }

    /// The place on the surface under a point of the board.
    pub fn under(&self, at: Point) -> Point {
        self.view.to_surface(at)
    }

    /// Where a place on the surface is in the app's window, for menus.
    pub fn outside(&self, p: Point) -> Point {
        self.view.to_window(p).plus(self.corner)
    }

    /// Where on the board a point of the app's window is.
    pub fn inside(&self, window: Point) -> Point {
        window.minus(self.corner)
    }

    /// The place on the surface in the middle of the board.
    pub fn centre(&self) -> Point {
        self.under(Point::new(self.size.width / 2.0, self.size.height / 2.0))
    }

    /// The part of the surface that can be seen.
    pub fn seen(&self) -> Rect {
        let Size { width, height } = self.size;
        Rect::at(self.under(Point::default()), Size::new(width / self.view.k, height / self.view.k))
    }

    /// Shows the content as it should look at first, until the writer moves it.
    pub fn open(&mut self, content: Option<Rect>, middle: Point) {
        let Some(all) = content.filter(|_| !self.theirs && self.size.width > 0.0) else { return };
        let whole = View::fitting(all, self.size, AROUND);
        self.view =
            if whole.k < self.least { View::centred_on(middle, self.size, (self.least * 1.4).min(1.0)) } else { whole };
    }

    /// The board has another place or size in the app's window.
    pub fn place(&mut self, [x, y, width, height]: [f32; 4], content: Option<Rect>, middle: Point) {
        self.corner = Point::new(x.into(), y.into());
        let (before, size) = (self.size, Size::new(width.into(), height.into()));
        // A hidden pane has no size. It comes back as it was.
        if size.width <= 0.0 || size.height <= 0.0 || size == before {
            return;
        }
        self.size = size;
        if before.width > 0.0 {
            let by = Point::new((size.width - before.width) / 2.0, (size.height - before.height) / 2.0);
            self.view = self.view.moved(by);
        }
        self.open(content, middle);
    }

    /// The writer moves the view from here on.
    fn take(&mut self) {
        self.theirs = true;
        self.glide = None;
    }

    fn glide_to(&mut self, to: View, now: f64, still: bool) {
        // Before the window has a size there is no middle to go by.
        if self.size.width <= 0.0 {
            return;
        }
        self.take();
        if still || self.motionless.get() {
            self.view = to;
        } else if to != self.view {
            self.glide = Some((Tween::new(now), self.view, to));
        }
    }

    pub fn fit(&mut self, content: Option<Rect>, now: f64) {
        if let Some(all) = content {
            self.glide_to(View::fitting(all, self.size, AROUND), now, false);
        }
    }

    pub fn zoom(&mut self, by: f64, now: f64) {
        self.zoom_to(self.goal().k * by, now);
    }

    /// Zooms around the middle of the window.
    pub fn zoom_to(&mut self, k: f64, now: f64) {
        let middle = Point::new(self.size.width / 2.0, self.size.height / 2.0);
        self.glide_to(self.goal().zoomed(middle, k), now, false);
    }

    /// Brings something into view. `still` goes there at once.
    pub fn show(&mut self, one: Rect, now: f64, still: bool) {
        let from = self.goal();
        let to = from.revealing(one, self.size, MARGIN);
        if to != from {
            self.glide_to(to, now, still);
        }
    }

    pub fn centre_on(&mut self, p: Point, now: f64) {
        self.glide_to(View::centred_on(p, self.size, self.view.k), now, false);
    }

    /// Keeps what is on screen in place when the surface itself is shifted.
    pub fn shift(&mut self, by: Point) {
        self.glide = None;
        self.view = self.view.moved(Point::new(by.x * self.view.k, by.y * self.view.k));
    }

    pub fn pan(&mut self, by: Point) {
        self.take();
        self.view = self.view.moved(by);
    }

    /// Scales around a point of the board.
    pub fn pinch(&mut self, at: Point, by: f64) {
        self.take();
        self.view = self.view.zoomed(at, self.view.k * by);
    }

    /// The same by a wheel, which sends about 100 for a notch.
    pub fn wheel_zoom(&mut self, at: Point, delta: f64) {
        self.pinch(at, wheel_scale(delta));
    }

    /// Something is dragged there. Near the edge the view moves along, as `step` tells.
    pub fn drift(&mut self, at: Point, now: f64) {
        let near = |p: f64, length: f64| (EDGE - p).max(0.0) - (p - length + EDGE).max(0.0);
        let speed = |p: f64, length: f64| (near(p, length) * 0.3).clamp(-FASTEST, FASTEST);
        let speed = Point::new(speed(at.x, self.size.width), speed(at.y, self.size.height));
        self.drift = (speed != Point::default()).then_some((speed, now));
    }

    pub fn rest(&mut self) {
        self.drift = None;
    }

    pub fn drifting(&self) -> bool {
        self.drift.is_some()
    }

    /// Whether the view is on its way.
    pub fn moves(&self) -> bool {
        self.glide.is_some() || self.drift.is_some()
    }

    /// Goes on to this moment.
    pub fn step(&mut self, now: f64) {
        if let Some((speed, since)) = self.drift {
            let times = (now - since).clamp(0.0, 0.1) * TIMES_A_SECOND;
            self.pan(Point::new(speed.x * times, speed.y * times));
            self.drift = Some((speed, now));
        }
        if let Some((tween, from, to)) = self.glide {
            let t = tween.at(now);
            self.view = if t < 1.0 { from.towards(to, t) } else { to };
            if t >= 1.0 {
                self.glide = None;
            }
        }
    }

    /// Takes the zoom shortcuts. True if the key was one.
    pub fn key(&mut self, event: &KeyEvent, content: Option<Rect>, now: f64) -> bool {
        if !main_key(event.mods) || event.mods.alt {
            return false;
        }
        if is(event, "+") || is(event, "=") {
            self.zoom(1.25, now);
        } else if is(event, "-") {
            self.zoom(0.8, now);
        } else if is(event, "0") {
            self.fit(content, now);
        } else {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Option<Rect> = Some(Rect::new(-100.0, -50.0, 200.0, 100.0));
    const LARGE: Option<Rect> = Some(Rect::new(-5000.0, -500.0, 10_000.0, 1000.0));

    fn open(content: Option<Rect>) -> Viewport {
        let mut port = Viewport::new(0.6);
        port.place([10.0, 20.0, 800.0, 600.0], content, Point::default());
        port
    }

    fn close(a: Point, b: Point) {
        assert!(a.far(b) < 0.01, "{a:?} isn't {b:?}");
    }

    #[test]
    fn it_opens_with_everything_or_with_the_middle_of_what_is_too_large() {
        let port = open(ALL);
        assert_eq!(port.view(), View::new(400.0, 300.0, 1.0));
        close(port.outside(Point::default()), Point::new(410.0, 320.0));
        let k = open(LARGE).view().k;
        assert!((k - 0.84).abs() < 1e-9, "{k}");
    }

    #[test]
    fn another_size_keeps_the_middle_once_the_writer_moved_the_view() {
        let mut port = open(ALL);
        port.pan(Point::new(30.0, 0.0));
        let middle = port.centre();
        port.place([0.0, 0.0, 500.0, 700.0], ALL, Point::default());
        close(port.centre(), middle);
        // A pane without a size is hidden, and comes back as it was.
        port.place([0.0; 4], ALL, Point::default());
        close(port.centre(), middle);
    }

    #[test]
    fn zooming_glides_and_two_steps_add_up() {
        let mut port = open(ALL);
        port.zoom(1.25, 0.0);
        port.zoom(1.25, 0.0);
        port.step(0.05);
        assert!(port.moves() && port.view().k > 1.0 && port.view().k < 1.5625);
        port.step(1.0);
        assert!(!port.moves());
        assert_eq!(port.view().k, 1.5625);
        close(port.centre(), Point::default());
        port.motionless.set(true);
        port.zoom_to(1.0, 2.0);
        assert_eq!(port.view().k, 1.0);
    }

    #[test]
    fn a_wheel_stops_the_view_where_it_is() {
        let mut port = open(ALL);
        port.fit(LARGE, 0.0);
        port.step(0.05);
        let now = port.view();
        port.pan(Point::new(5.0, 0.0));
        port.step(1.0);
        assert_eq!((port.view(), port.moves()), (now.moved(Point::new(5.0, 0.0)), false));
    }

    #[test]
    fn dragging_to_the_edge_moves_the_view_along() {
        let mut port = open(ALL);
        port.drift(Point::new(400.0, 300.0), 0.0);
        assert!(!port.drifting());
        port.drift(Point::new(790.0, 300.0), 0.0);
        port.step(0.1);
        assert!(port.moves() && port.view().x < 400.0 && port.view().y == 300.0);
        port.rest();
        assert!(!port.moves());
    }
}
