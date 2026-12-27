//! All elements of a sketch in their order, and where they are.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::element::{Binding, Bound, Colour, Element, Kind, Name, TRANSPARENT};
use crate::format;
use crate::math::{Bounds, Curve, Point, pt};
use crate::order;
use crate::rough::{Drawing, Op};
use crate::shape::{self, Shape};

/// What an element is drawn with, as long as it looks the same.
struct Drawn {
    element: Rc<Element>,
    paper: Colour,
    shape: Rc<Shape>,
}

pub struct Scene {
    /// The lowest first. Those that were deleted keep their place, because they can come back.
    all: Vec<Rc<Element>>,
    places: HashMap<Name, usize>,
    drawn: RefCell<HashMap<Name, Drawn>>,
    /// The colour behind it all.
    pub paper: Colour,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Scene {
    pub fn new(all: Vec<Rc<Element>>) -> Self {
        let mut scene = Self { all, places: HashMap::new(), drawn: RefCell::default(), paper: TRANSPARENT.into() };
        scene.find_places();
        scene.repair_order(None);
        scene
    }

    /// The sketch as it is now, to come back to while something is dragged.
    pub fn copy(&self) -> Self {
        Self {
            all: self.all.clone(),
            places: self.places.clone(),
            drawn: RefCell::default(),
            paper: self.paper.clone(),
        }
    }

    fn find_places(&mut self) {
        self.places = self.all.iter().enumerate().map(|(at, one)| (one.id.clone(), at)).collect();
    }

    /// Gives an index to those that have none that fits.
    fn repair_order(&mut self, moved: Option<&HashSet<Name>>) {
        let now: Vec<Option<Name>> = self.all.iter().map(|one| one.index.clone()).collect();
        let moved: Option<Vec<bool>> = moved.map(|moved| self.all.iter().map(|one| moved.contains(&one.id)).collect());
        for (at, index) in order::repair(&now, moved.as_deref()) {
            let element = Rc::make_mut(&mut self.all[at]);
            element.index = Some(index);
            format::touch(element);
        }
    }

    pub fn all(&self) -> &[Rc<Element>] {
        &self.all
    }

    /// Those that are to be seen.
    pub fn live(&self) -> impl DoubleEndedIterator<Item = &Rc<Element>> {
        self.all.iter().filter(|one| !one.deleted)
    }

    pub fn get(&self, id: &str) -> Option<&Rc<Element>> {
        self.find(id).filter(|one| !one.deleted)
    }

    /// Also one that was deleted.
    pub fn find(&self, id: &str) -> Option<&Rc<Element>> {
        self.places.get(id).map(|at| &self.all[*at])
    }

    pub fn place(&self, id: &str) -> Option<usize> {
        self.places.get(id).copied()
    }

    /// Changes one element. Returns whether anything is different now.
    pub fn change(&mut self, id: &str, change: impl FnOnce(&mut Element)) -> bool {
        let Some(at) = self.place(id) else { return false };
        let mut element = Element::clone(&self.all[at]);
        change(&mut element);
        if element == *self.all[at] {
            return false;
        }
        format::touch(&mut element);
        self.all[at] = Rc::new(element);
        true
    }

    /// Puts an element where another one with its name is, as it is.
    pub fn put(&mut self, element: Rc<Element>) {
        match self.place(&element.id) {
            Some(at) => self.all[at] = element,
            None => self.insert(None, vec![element]),
        }
    }

    pub fn add(&mut self, element: Element) -> Name {
        let id = element.id.clone();
        self.insert(None, vec![Rc::new(element)]);
        id
    }

    /// Adds elements below the one at a place, or above all others.
    pub fn insert(&mut self, at: Option<usize>, elements: Vec<Rc<Element>>) {
        let new: HashSet<Name> = elements.iter().map(|one| one.id.clone()).collect();
        let at = at.unwrap_or(self.all.len()).min(self.all.len());
        self.all.splice(at..at, elements);
        self.find_places();
        self.repair_order(Some(&new));
    }

    /// The same elements, or some of them, in another order.
    pub fn arrange(&mut self, all: Vec<Rc<Element>>, moved: Option<&HashSet<Name>>) {
        self.all = all;
        self.find_places();
        self.repair_order(moved);
    }

    /// Sorts them by their index, after some came back from elsewhere.
    pub fn sort_by_index(&mut self) {
        self.all.sort_by(|a, b| match (&a.index, &b.index) {
            (Some(x), Some(y)) => x.cmp(y).then_with(|| a.id.cmp(&b.id)),
            _ => std::cmp::Ordering::Equal,
        });
        self.find_places();
    }

    /// After elements came back in another way than they went: those that name each other
    /// do so on both sides, and nothing names what isn't there.
    pub fn repair(&mut self) {
        let live: Vec<Rc<Element>> = self.live().cloned().collect();
        for one in &live {
            let there = |id: &Name| self.get(id).is_some();
            let bound: Vec<Bound> = one
                .bound
                .iter()
                .filter(|bound| match self.get(&bound.id) {
                    Some(other) if bound.text => other.container() == Some(&one.id),
                    Some(other) => other.linear().is_some_and(|linear| linear.holds(&one.id)),
                    None => false,
                })
                .cloned()
                .collect();
            let holder = one.container().filter(|holder| there(holder)).cloned();
            let frame = one.frame.clone().filter(there);
            let free = |binding: &Option<Binding>| binding.clone().filter(|binding| there(&binding.to));
            let ends = one.linear().map(|linear| (free(&linear.start), free(&linear.end)));
            self.change(&one.id, |one| {
                (one.bound, one.frame) = (bound, frame);
                if let Some(text) = one.text_mut() {
                    text.container = holder.clone();
                }
                if let (Some(linear), Some((start, end))) = (one.linear_mut(), ends.clone()) {
                    (linear.start, linear.end) = (start, end);
                }
            });
            if let Some(holder) = holder {
                self.bind(&holder, Bound { id: one.id.clone(), text: true });
            }
            for binding in ends.into_iter().flat_map(|(start, end)| [start, end]).flatten() {
                self.bind(&binding.to, Bound { id: one.id.clone(), text: false });
            }
        }
    }

    /// Forgets what elements looked like that are gone.
    pub fn tidy(&mut self) {
        let places = &self.places;
        self.drawn.borrow_mut().retain(|id, _| places.contains_key(id));
    }

    pub fn shape(&self, element: &Rc<Element>) -> Rc<Shape> {
        if let Some(drawn) = self.drawn.borrow_mut().get_mut(&element.id) {
            let same = Rc::ptr_eq(&drawn.element, element) || shape::is_same(&drawn.element, element);
            if same && drawn.paper == self.paper {
                drawn.element = element.clone();
                return drawn.shape.clone();
            }
        }
        let shape = Rc::new(shape::of(element, &self.paper));
        let drawn = Drawn { element: element.clone(), paper: self.paper.clone(), shape: shape.clone() };
        self.drawn.borrow_mut().insert(element.id.clone(), drawn);
        shape
    }

    /// The curves of a line, counted from its place.
    fn outline(&self, element: &Element) -> Vec<Op> {
        match self.places.get(&element.id).map(|at| &self.all[*at]) {
            // The usual case, where it is known already.
            Some(known) if shape::is_same(known, element) => {
                self.shape(known).drawings.first().map(|line| line.outline().to_vec()).unwrap_or_default()
            }
            _ => element
                .linear()
                .map(|linear| shape::line_drawing(element, &linear.points))
                .as_ref()
                .map(Drawing::outline)
                .unwrap_or_default()
                .to_vec(),
        }
    }

    /// The text in a shape or at an arrow.
    pub fn label_of(&self, container: &Element) -> Option<&Rc<Element>> {
        self.get(container.label()?).filter(|label| label.is_text())
    }

    /// The shape or the arrow that a text belongs to.
    pub fn container_of(&self, text: &Element) -> Option<&Rc<Element>> {
        self.get(text.container()?)
    }

    /// The box around an element before it is turned. That of a line goes around its
    /// curves, not only its points.
    pub fn coords(&self, element: &Element) -> Bounds {
        match &element.kind {
            Kind::Line(linear) | Kind::Arrow(linear) => {
                let curves = (linear.points.len() > 1).then(|| curve_bounds(&self.outline(element), |p| p));
                let all = curves.filter(|all| !all.is_empty());
                all.unwrap_or_else(|| Bounds::of(linear.points.iter().copied())).moved(element.at())
            }
            Kind::Freedraw(stroke) => Bounds::of(stroke.points.iter().copied()).moved(element.at()),
            Kind::Text(_) => match self.container_of(element) {
                Some(arrow) if arrow.is_arrow() => {
                    let middle = self.label_middle(arrow);
                    let half = pt(element.width / 2.0, element.height / 2.0);
                    let (start, end) = (middle - half, middle + half);
                    Bounds::new(start.x, start.y, end.x, end.y)
                }
                _ => element.frame_box(),
            },
            _ => element.frame_box(),
        }
    }

    /// Around which it is turned.
    pub fn center(&self, element: &Element) -> Point {
        self.coords(element).center()
    }

    /// The same box with the text of an arrow, which can reach beyond it.
    pub fn coords_with_label(&self, element: &Element) -> Bounds {
        let coords = self.coords(element);
        match self.label_of(element) {
            Some(label) if element.is_arrow() => self.with_label(element, coords, label),
            _ => coords,
        }
    }

    fn with_label(&self, arrow: &Element, around: Bounds, label: &Element) -> Bounds {
        let center = around.center();
        // The text isn't turned with its arrow.
        let corners = self.coords(label).corners().map(|corner| corner.turned(center, -arrow.angle));
        around.join(Bounds::of(corners))
    }

    /// What it takes up as it is seen.
    pub fn bounds(&self, element: &Element) -> Bounds {
        let coords = self.coords(element);
        let center = coords.center();
        let angle = element.angle;
        let turned = |points: &[Point]| Bounds::of(points.iter().map(|p| p.turned(center, angle)));
        match &element.kind {
            Kind::Freedraw(stroke) => {
                Bounds::of(stroke.points.iter().map(|p| (*p + element.at()).turned(center, angle)))
            }
            Kind::Line(linear) | Kind::Arrow(linear) => {
                let place = |p: Point| (p + element.at()).turned(center, angle);
                let around = if linear.points.len() < 2 {
                    Bounds::of(linear.points.iter().copied().map(place))
                } else {
                    curve_bounds(&self.outline(element), place)
                };
                match self.label_of(element) {
                    // Excalidraw turns the text back here, too, although the arrow is turned already.
                    // The frames of both versions have to come out the same.
                    Some(label) if element.is_arrow() => self.with_label(element, around, label),
                    _ => around,
                }
            }
            Kind::Diamond => {
                let Bounds { x1, y1, x2, y2 } = coords;
                turned(&[pt(center.x, y1), pt(center.x, y2), pt(x1, center.y), pt(x2, center.y)])
            }
            Kind::Ellipse => {
                let (w, h) = (coords.width() / 2.0, coords.height() / 2.0);
                let (sin, cos) = angle.sin_cos();
                let (w, h) = ((w * cos).hypot(h * sin), (h * cos).hypot(w * sin));
                Bounds::new(center.x - w, center.y - h, center.x + w, center.y + h)
            }
            _ => turned(&coords.corners()),
        }
    }

    pub fn common_bounds<'a>(&self, elements: impl IntoIterator<Item = &'a Rc<Element>>) -> Option<Bounds> {
        let all = elements.into_iter().fold(Bounds::NONE, |all, one| all.join(self.bounds(one)));
        (!all.is_empty()).then_some(all)
    }

    /// Points of a line where they are in the sketch.
    pub fn points_of(&self, element: &Element) -> Vec<Point> {
        let center = self.center(element);
        let points = element.points().map(|points| &points[..]).unwrap_or_default();
        points.iter().map(|p| (*p + element.at()).turned(center, element.angle)).collect()
    }

    /// A place in the sketch, counted as the points of a line are.
    pub fn local(&self, element: &Element, p: Point) -> Point {
        if element.is_elbow() {
            return p - element.at();
        }
        p.turned(self.center(element), -element.angle) - element.at()
    }

    /// The curve of a line that ends at a point, if it has curves.
    fn curve_to(&self, element: &Element, end: Point) -> Option<Curve> {
        let mut nearest: Option<(f64, Curve)> = None;
        let mut now = pt(0.0, 0.0);
        for op in self.outline(element) {
            if let Op::Curve(a, b, p) = op {
                let distance = p.to(end);
                if nearest.is_none_or(|(least, _)| distance < least) {
                    nearest = Some((distance, Curve(now, a, b, p)));
                }
            }
            now = op.end();
        }
        nearest.map(|(_, curve)| curve)
    }

    /// Points on that curve from its end to its start, with the length up to each of them.
    fn lengths(curve: &Curve) -> Vec<f64> {
        let mut points = Vec::with_capacity(21);
        let mut t = 1.0;
        while t > 0.0 {
            points.push(curve.at(1.0 - t));
            t -= 0.05;
        }
        let mut length = 0.0;
        let mut lengths = vec![0.0];
        for pair in points.windows(2) {
            length += pair[0].to(pair[1]);
            lengths.push(length);
        }
        lengths
    }

    /// How long a piece of a line is, along its curve.
    pub fn piece_length(&self, element: &Element, at: usize) -> f64 {
        let Some(points) = element.points() else { return 0.0 };
        let (Some(a), Some(b)) = (points.get(at), points.get(at + 1)) else { return 0.0 };
        if points.len() > 2 && element.roundness.is_some() && !element.is_elbow() {
            return self.curve_to(element, *b).and_then(|curve| Self::lengths(&curve).last().copied()).unwrap_or(0.0);
        }
        a.to(*b)
    }

    /// The middle of a piece of a line, in the sketch.
    pub fn piece_middle(&self, element: &Element, at: usize) -> Option<Point> {
        let points = element.points()?;
        let (a, b) = (*points.get(at)?, *points.get(at + 1)?);
        let mut middle = a.middle(b);
        if points.len() > 2
            && element.roundness.is_some()
            && let Some(curve) = self.curve_to(element, b)
        {
            middle = curve.at(1.0 - half_way(&Self::lengths(&curve)));
        }
        Some((middle + element.at()).turned(self.center(element), element.angle))
    }

    /// Where the middle of the text at an arrow is: at its middle point, or halfway
    /// between the two in the middle.
    pub fn label_middle(&self, arrow: &Element) -> Point {
        let count = arrow.points().map_or(0, |points| points.len());
        match count {
            0 => arrow.at(),
            1 => self.points_of(arrow)[0],
            _ if count % 2 == 1 => self.points_of(arrow)[count / 2],
            _ => self.piece_middle(arrow, count / 2 - 1).unwrap_or_else(|| arrow.at()),
        }
    }

    /// Lets two elements know of each other.
    pub fn bind(&mut self, holder: &str, bound: Bound) {
        self.change(holder, |holder| {
            if !holder.bound.contains(&bound) {
                holder.bound.push(bound);
            }
        });
    }
}

/// The place on a curve that has as much of it on either side, as Excalidraw finds it.
fn half_way(lengths: &[f64]) -> f64 {
    let count = lengths.len() - 1;
    let target = lengths[count] * 0.5;
    let (mut low, mut high, mut at) = (0, count, 0);
    while low < high {
        at = low + (high - low) / 2;
        if lengths[at] < target {
            low = at + 1;
        } else {
            high = at;
        }
    }
    if lengths[at] > target && at > 0 {
        at -= 1;
    }
    if lengths[at] == target || at + 1 >= lengths.len() {
        return at as f64 / count.max(1) as f64;
    }
    1.0 - (at as f64 + (target - lengths[at]) / (lengths[at + 1] - lengths[at])) / count as f64
}

/// Around all curves of a line. Its straight pieces are curves as well.
pub fn curve_bounds(ops: &[Op], place: impl Fn(Point) -> Point) -> Bounds {
    let mut all = Bounds::NONE;
    let mut now = pt(0.0, 0.0);
    for op in ops {
        if let Op::Curve(a, b, p) = op {
            all = all.join(Curve(now, *a, *b, *p).map(&place).bounds());
        }
        now = op.end();
    }
    all
}
