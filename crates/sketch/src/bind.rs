//! Arrows that hold on to shapes, as `binding.ts` of Excalidraw 0.18 (MIT) keeps them.
//! They point at a place in the shape and end a little before its edge.

use std::collections::HashSet;
use std::rc::Rc;

use crate::edge;
use crate::elbow::ElbowChange;
use crate::element::{Binding, Bound, Element, FillStyle, Kind, Linear, Name};
use crate::math::{Bounds, Line, NEAR, Point, pt, sign};
use crate::scene::Scene;

/// Between an arrow with corners and the shape that it leads to.
pub const GAP: f64 = 5.0;
/// The light around a shape that an arrow would hold on to: how thick it is and how far out.
pub const GLOW: f64 = 10.0;
pub const GLOW_GAP: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// What an end of an arrow is to hold on to from now on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    Keep,
    Nothing,
    To(Name),
}

impl From<Option<Name>> for Hold {
    fn from(id: Option<Name>) -> Self {
        id.map_or(Self::Nothing, Self::To)
    }
}

impl Linear {
    pub fn binding(&self, end: End) -> Option<&Binding> {
        match end {
            End::Start => self.start.as_ref(),
            End::End => self.end.as_ref(),
        }
    }

    pub fn holds(&self, id: &str) -> bool {
        [&self.start, &self.end].into_iter().flatten().any(|binding| &*binding.to == id)
    }
}

/// So close to a shape an arrow holds on to it.
pub fn reach(element: &Element, width: f64, height: f64, zoom: Option<f64>) -> f64 {
    let zoom = zoom.filter(|zoom| *zoom > 0.0 && *zoom < 1.0).unwrap_or(1.0);
    let part = if element.kind == Kind::Diamond { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let smaller = part * width.min(height);
    (0.25 * smaller).clamp(16.0, 32.0).max(GLOW / zoom + GLOW_GAP)
}

/// The box around an element as it is turned.
pub fn turned_box(element: &Element) -> Bounds {
    let around = element.frame_box();
    Bounds::of(around.corners().map(|corner| corner.turned(around.center(), element.angle)))
}

pub fn is_strictly_in(around: &Bounds, p: Point) -> bool {
    p.x > around.x1 && p.x < around.x2 && p.y > around.y1 && p.y < around.y2
}

/// Where an arrow points to in a shape: from -1 to 1 across it. It comes from `a` and ends at `b`.
fn focus(element: &Element, a: Point, b: Point) -> f64 {
    let center = element.middle();
    if a.same(b) {
        return 0.0;
    }
    let (w, h) = (element.width, element.height);
    let (from, to) = (a.turned(center, -element.angle), b.turned(center, -element.angle));
    let side = -sign((to - a).cross(to - center));
    let line = Line(to, to + (to - from).unit() * (w * 2.0).max(h * 2.0));
    let start = element.at();
    let (across, lengths) = if element.kind == Kind::Diamond {
        let down = Line(start + pt(w / 2.0, -h), start + pt(w / 2.0, h * 2.0));
        let level = Line(start + pt(-w, h / 2.0), start + pt(w * 2.0, h / 2.0));
        ([down, level], [h / 2.0, w / 2.0])
    } else {
        let half = w.hypot(h) / 2.0;
        let first = Line(start + pt(-w, -h), start + pt(w * 2.0, h * 2.0));
        let second = Line(start + pt(w * 2.0, -h), start + pt(-w, h * 2.0));
        ([first, second], [half, half])
    };
    let mut met: Vec<Point> = across.iter().filter_map(|diagonal| line.cross(diagonal)).collect();
    met.sort_by(|g, h| g.to(b).total_cmp(&h.to(b)));
    let parts = met.iter().zip(lengths).map(|(p, length)| side * center.to(*p) / length);
    let nearest = parts.min_by(|g, h| g.abs().total_cmp(&h.abs()));
    nearest.filter(|focus| focus.is_finite()).unwrap_or(0.0)
}

/// The place in a shape that an arrow points to, seen from the point before its end.
fn focus_point(element: &Element, focus: f64, from: Point) -> Point {
    let center = element.middle();
    if focus == 0.0 {
        return center;
    }
    let (start, w, h) = (element.at(), element.width, element.height);
    let corners = if element.kind == Kind::Diamond {
        [pt(0.0, h / 2.0), pt(w / 2.0, 0.0), pt(w, h / 2.0), pt(w / 2.0, h)]
    } else {
        [pt(0.0, 0.0), pt(w, 0.0), pt(w, h), pt(0.0, h)]
    };
    let corners =
        corners.map(|corner| (center + (start + corner - center) * focus.abs()).turned(center, element.angle));
    let side = |at: usize| {
        let (a, b) = (corners[at % 4], corners[(at + 1) % 4]);
        (from - a).cross(b - a)
    };
    let next = usize::from(focus > 0.0);
    for at in 0..3 {
        // The side that is seen from there, and the one next to it that isn't.
        let other = if focus > 0.0 { at + 1 } else { at + 3 };
        if side(at) > 0.0 && side(other) < 0.0 {
            return corners[(at + next) % 4];
        }
    }
    corners[(3 + next) % 4]
}

/// A place beside the corner of a box, where an arrow with corners can come from.
fn beside_corner(element: &Element, p: Point) -> Point {
    let center = element.middle();
    let flat = p.turned(center, -element.angle);
    let Bounds { x1, y1, x2, y2 } = element.frame_box();
    let back = |x: f64, y: f64| pt(x, y).turned(center, element.angle);
    if flat.x < x1 && flat.y < y1 {
        if flat.y - y1 > -GAP { back(x1 - GAP, y1) } else { back(x1, y1 - GAP) }
    } else if flat.x < x1 && flat.y > y2 {
        if flat.x - x1 > -GAP { back(x1, y2 + GAP) } else { back(x1 - GAP, y2) }
    } else if flat.x > x2 && flat.y > y2 {
        if flat.x - x1 < element.width + GAP { back(x2, y2 + GAP) } else { back(x2 + GAP, y2) }
    } else if flat.x > x2 && flat.y < y1 {
        if flat.x - x1 < element.width + GAP { back(x2, y1 - GAP) } else { back(x2 + GAP, y1) }
    } else {
        p
    }
}

/// The nearest place at the edge of a shape for the end of an arrow with corners.
pub fn at_outline(holder: &Element, p: Point) -> Point {
    let p = if holder.kind == Kind::Ellipse { p } else { beside_corner(holder, p) };
    let around = turned_box(holder);
    let center = around.center();
    let out = Line(center, center + (p - center).unit() * holder.width.max(holder.height));
    let met = edge::meets(holder, &out, 0.0).first().copied();
    let now = p.to(center);
    let whole = met.unwrap_or(p).to(center).max(NEAR);
    let ratio = (now / whole * 1e6).round() / 1e6;
    if ratio > 0.9 {
        let Some(met) = met else { return p };
        if now - whole > GAP || p.to(met).powi(2) < NEAR {
            return p;
        }
        return met + (p - met).unit() * if ratio > 1.0 { GAP } else { -GAP };
    }
    // From inside it goes to the middle of a side.
    let middle = match crate::elbow::Way::of(p - center) {
        crate::elbow::Way::Up => pt(center.x + 0.1, around.y1),
        crate::elbow::Way::Right => pt(around.x2, center.y + 0.1),
        crate::elbow::Way::Down => pt(center.x - 0.1, around.y2),
        crate::elbow::Way::Left => pt(around.x1, center.y - 0.1),
    };
    middle.turned(center, holder.angle)
}

/// The middle of a side, if a place is close to it.
pub fn to_middle(holder: &Element, p: Point) -> Point {
    let Bounds { x1, y1, x2, y2 } = holder.frame_box();
    let middle = holder.middle();
    let center = middle - pt(0.1, 0.1);
    let flat = p.turned(center, -holder.angle);
    let level = (flat.y - center.y).abs() < (0.05 * holder.height).clamp(5.0, 80.0);
    let upright = (flat.x - center.x).abs() < (0.05 * holder.width).clamp(5.0, 80.0);
    let found = if flat.x <= middle.x && level {
        pt(x1 - GAP, center.y)
    } else if flat.y <= middle.y && upright {
        pt(center.x, y1 - GAP)
    } else if flat.x >= middle.x && level {
        pt(x2 + GAP, center.y)
    } else if flat.y >= middle.y && upright {
        pt(center.x, y2 + GAP)
    } else {
        return p;
    };
    found.turned(center, holder.angle)
}

/// Exactly in the middle an arrow could leave in two directions.
pub fn not_middle(fixed: Point) -> Point {
    let side = |part: f64| if (part - 0.5).abs() < 0.0001 { 0.5001 } else { part };
    pt(side(fixed.x), side(fixed.y))
}

/// The place in the sketch that parts of the sides of a shape stand for.
pub fn fixed_place(holder: &Element, fixed: Point) -> Point {
    let fixed = not_middle(fixed);
    let place = holder.at() + pt(holder.width * fixed.x, holder.height * fixed.y);
    place.turned(holder.middle(), holder.angle)
}

/// The other way around, for a place near the edge that an arrow with corners ends at.
fn fixed_of(holder: &Element, p: Point) -> Point {
    let flat = at_outline(holder, p).turned(holder.middle(), -holder.angle) - holder.at();
    let part = |at: f64, whole: f64| if whole == 0.0 { 0.0 } else { at / whole };
    not_middle(pt(part(flat.x, holder.width), part(flat.y, holder.height)))
}

impl Scene {
    /// Where an end of a line is in the sketch.
    pub fn end_of(&self, line: &Element, end: End) -> Point {
        let points = self.points_of(line);
        let p = if end == End::Start { points.first() } else { points.last() };
        p.copied().unwrap_or_else(|| line.at())
    }

    fn is_near(&self, element: &Rc<Element>, p: Point, zoom: Option<f64>, whole: bool) -> bool {
        let reach = reach(element, element.width, element.height, zoom);
        self.is_on_line(element, p, reach) || (whole && is_strictly_in(&turned_box(element), p))
    }

    /// The shape that an arrow holds on to when it ends at a place. One with corners can
    /// also end inside.
    pub fn holder_at(&self, p: Point, zoom: Option<f64>, with_corners: bool) -> Option<Name> {
        // What is empty lets one reach what is below it.
        let opaque = |one: &Element| one.fill == FillStyle::Solid && one.has_background();
        let near = |one: &&Rc<Element>| {
            let whole = (with_corners || opaque(one)) && !one.is_frame();
            one.can_be_bound() && !one.locked && self.is_near(one, p, zoom, whole)
        };
        if !with_corners {
            return self.live().rev().find(near).map(|one| one.id.clone());
        }
        let mut found: Vec<&Rc<Element>> = Vec::new();
        for one in self.live().rev().filter(near) {
            found.push(one);
            if opaque(one) {
                break;
            }
        }
        let mut at_edge = found.iter().filter(|one| self.is_near(one, p, zoom, false));
        if let (Some(one), None) = (at_edge.next(), at_edge.next()) {
            return Some(one.id.clone());
        }
        // The smaller one of several.
        let size = |one: &Element| one.width.powi(2) + one.height.powi(2);
        found.iter().rev().min_by(|a, b| size(a).total_cmp(&size(b))).map(|one| one.id.clone())
    }

    fn binding_to(&self, line: &Element, holder: &Element, end: End) -> Binding {
        let to = holder.id.clone();
        let points = self.points_of(line);
        let edge_point = self.end_of(line, end);
        if line.is_elbow() {
            // It is never turned. Turning by nothing would already change the last digit, and
            // on which side of a corner it is can depend on that.
            let points = line.points().map(|points| &points[..]).unwrap_or_default();
            let own = if end == End::Start { points.first() } else { points.last() };
            let fixed = Some(fixed_of(holder, line.at() + own.copied().unwrap_or(pt(0.0, 0.0))));
            return Binding { to, focus: 0.0, gap: 0.0, fixed, rest: serde_json::Map::new() };
        }
        let before = match end {
            End::Start => points.get(1),
            End::End => points.len().checked_sub(2).and_then(|at| points.get(at)),
        };
        let before = before.copied().unwrap_or(edge_point);
        let mut gap = edge::distance(holder, edge_point).max(1.0);
        if gap > reach(holder, holder.width, holder.height, None) {
            gap = GLOW + GLOW_GAP;
        }
        Binding { to, focus: focus(holder, before, edge_point), gap, fixed: None, rest: serde_json::Map::new() }
    }

    fn set_binding(&mut self, line: &str, end: End, binding: Option<Binding>) {
        let Some(element) = self.get(line) else { return };
        if element.is_elbow() {
            let mut change = ElbowChange::default();
            match end {
                End::Start => change.start = Some(binding),
                End::End => change.end = Some(binding),
            }
            self.change_elbow(line, change, false);
            return;
        }
        self.change(line, |line| {
            if let Some(linear) = line.linear_mut() {
                match end {
                    End::Start => linear.start = binding,
                    End::End => linear.end = binding,
                }
            }
        });
    }

    /// An end of an arrow holds on to a shape from now on.
    pub fn bind_end(&mut self, line: &str, holder: &str, end: End) {
        let (Some(arrow), Some(shape)) = (self.get(line).cloned(), self.get(holder).cloned()) else { return };
        if !arrow.is_arrow() {
            return;
        }
        let binding = self.binding_to(&arrow, &shape, end);
        self.set_binding(line, end, Some(binding));
        if !shape.bound.iter().any(|bound| bound.id == arrow.id) {
            self.change(holder, |shape| shape.bound.push(Bound { id: arrow.id.clone(), text: false }));
        }
    }

    /// Lets the ends of an arrow hold on to something or lets them go.
    pub fn hold(&mut self, line: &str, start: &Hold, end: &Hold) {
        let mut free = Vec::new();
        for (side, hold, other) in [(End::Start, start, end), (End::End, end, start)] {
            let Some(linear) = self.get(line).and_then(|line| line.linear()) else { return };
            let before = linear.binding(side).map(|binding| binding.to.clone());
            match hold {
                Hold::Keep => {}
                Hold::Nothing => {
                    if before.is_some() {
                        self.set_binding(line, side, None);
                    }
                    free.extend(before);
                }
                Hold::To(holder) => {
                    // A straight line can't lead from a shape to itself.
                    let twice = linear.points.len() < 3
                        && match other {
                            Hold::Nothing => false,
                            Hold::Keep => {
                                let opposite = if side == End::Start { End::End } else { End::Start };
                                linear.binding(opposite).is_some_and(|binding| binding.to == *holder)
                            }
                            Hold::To(other) => side == End::End && other == holder,
                        };
                    if !twice {
                        self.bind_end(line, holder, side);
                        free.extend(before);
                    }
                }
            }
        }
        let Some(linear) = self.get(line).and_then(|line| line.linear()).cloned() else { return };
        for holder in free.iter().filter(|holder| !linear.holds(holder)) {
            self.change(holder, |shape| shape.bound.retain(|one| one.text || &*one.id != line));
        }
    }

    /// The shape that an end holds on to, if it is still close to it.
    fn still_held(&self, line: &Element, end: End, zoom: Option<f64>) -> Option<Name> {
        let holder = self.get(&line.linear()?.binding(end)?.to)?;
        let near = holder.can_be_bound() && self.is_near(holder, self.end_of(line, end), zoom, false);
        near.then(|| holder.id.clone())
    }

    /// After lines were moved: their ends hold on to what is there now. `dragged` are the
    /// points that were moved, if it wasn't the whole line.
    pub fn hold_again(&mut self, lines: &[Name], enabled: bool, dragged: Option<&[usize]>, zoom: Option<f64>) {
        for id in lines {
            let Some(line) = self.get(id).cloned() else { continue };
            let last = line.points().map_or(0, |points| points.len().saturating_sub(1));
            let near = |end: End| Hold::from(self.holder_at(self.end_of(&line, end), zoom, line.is_elbow()));
            let choose = |end: End| match dragged.filter(|dragged| !dragged.is_empty()) {
                Some(dragged) => {
                    let moved = dragged.contains(&if end == End::Start { 0 } else { last });
                    match (moved, line.is_elbow()) {
                        (true, _) if !enabled => Hold::Nothing,
                        (false, true) => Hold::Keep,
                        _ => near(end),
                    }
                }
                None if line.is_elbow() => Hold::Keep,
                None if enabled && self.still_held(&line, end, zoom).is_some() => near(end),
                None => Hold::Nothing,
            };
            let (start, end) = (choose(End::Start), choose(End::End));
            self.hold(id, &start, &end);
        }
    }

    /// The shapes that these lines still hold on to while they are dragged.
    pub fn held_by(&self, lines: &[Rc<Element>], zoom: f64) -> Vec<Name> {
        if lines.len() > 50 {
            return Vec::new();
        }
        let ends = lines.iter().filter(|line| line.is_linear()).flat_map(|line| {
            [End::Start, End::End].into_iter().filter_map(|end| self.still_held(line, end, Some(zoom)))
        });
        ends.filter(|holder| !lines.iter().any(|line| line.id == *holder)).collect()
    }

    /// At the end of a new arrow: it holds on to where it began and to what is at its end.
    pub fn bind_new(&mut self, line: &str, from: Option<&Name>, p: Point, zoom: f64) {
        if let Some(from) = from {
            self.bind_end(line, from, End::Start);
        }
        let Some(arrow) = self.get(line) else { return };
        let Some(holder) = self.holder_at(p, Some(zoom), arrow.is_elbow()) else { return };
        let linear = arrow.linear();
        let same = linear.is_some_and(|linear| {
            linear.points.len() < 3 && linear.start.as_ref().is_some_and(|start| start.to == holder)
        });
        if !same {
            self.bind_end(line, &holder, End::End);
        }
    }

    /// Where an end has to be so that its arrow points where it did, counted as its points are.
    fn held_point(&self, line: &Element, end: End, binding: &Binding, holder: &Element) -> Option<Point> {
        let points = line.points()?;
        if binding.to != holder.id && points.len() > 2 {
            return None;
        }
        if line.is_elbow()
            && let Some(fixed) = binding.fixed
        {
            return Some(self.local(line, fixed_place(holder, fixed)));
        }
        let all = self.points_of(line);
        let (edge_point, before) = match end {
            End::Start => (*all.first()?, *all.get(1)?),
            End::End => (*all.last()?, *all.get(all.len().checked_sub(2)?)?),
        };
        let aim = focus_point(holder, binding.focus, before);
        let place = if binding.gap == 0.0 {
            aim
        } else {
            let length = before.to(edge_point) + before.to(holder.middle()) + holder.width.max(holder.height) * 2.0;
            let line = Line(before, before + (aim - before).unit() * length);
            let mut met = edge::meets(holder, &line, binding.gap);
            met.sort_by(|a, b| a.to(before).total_cmp(&b.to(before)));
            match met[..] {
                [] => edge_point,
                [_] => aim,
                [first, ..] => first,
            }
        };
        place.is_finite().then(|| self.local(line, place))
    }

    /// The arrows of a shape follow after that was moved, turned or given another size.
    /// If it is about to get that size, `size` is it. `along` are moved already.
    pub fn follow(&mut self, id: &str, along: &HashSet<Name>, size: Option<(f64, f64)>) {
        let Some(changed) = self.get(id).cloned() else { return };
        if !changed.can_be_bound() {
            return;
        }
        let scaled = |binding: Option<&Binding>| {
            let mut binding = binding.cloned();
            if let (Some(binding), Some((w, h))) = (&mut binding, size) {
                let by = if w < h { w / changed.width } else { h / changed.height };
                binding.gap = (binding.gap * by).min(reach(&changed, w, h, None)).max(1.0);
            }
            binding
        };
        for bound in &changed.bound {
            let Some(line) = self.get(&bound.id).cloned() else { continue };
            let Some(linear) = line.linear().filter(|linear| linear.holds(id)) else { continue };
            let (start, end) = (scaled(linear.start.as_ref()), scaled(linear.end.as_ref()));
            if along.contains(&line.id) {
                self.set_bindings(&line.id, Some(start), Some(end));
                continue;
            }
            let shape = |binding: &Option<Binding>| binding.as_ref().and_then(|binding| self.get(&binding.to)).cloned();
            let holders = (shape(&linear.start), shape(&linear.end));
            // Two shapes that lie on each other don't push the arrow around.
            let apart = match &holders {
                (Some(a), Some(b)) => !self.bounds(a).meets(&self.bounds(b)),
                _ => true,
            };
            let mut moved = Vec::new();
            let last = linear.points.len().saturating_sub(1);
            for (side, at, binding, holder, other) in
                [(End::Start, 0, &start, &holders.0, &linear.end), (End::End, last, &end, &holders.1, &linear.start)]
            {
                let (Some(binding), Some(holder)) = (binding, holder) else { continue };
                let of_other = other.as_ref().is_some_and(|other| &*other.to == id);
                if holder.can_be_bound()
                    && (&*binding.to == id || (of_other && apart))
                    && let Some(p) = self.held_point(&line, side, binding, holder)
                {
                    moved.push((at, p));
                }
            }
            let mine = |binding: &Option<Binding>| binding.as_ref().is_some_and(|binding| &*binding.to == id);
            let (start, end) = (mine(&linear.start).then_some(start), mine(&linear.end).then_some(end));
            self.move_points_bound(&line.id, &moved, start, end, false);
            self.follow_container(&line.id, true, false);
        }
    }

    fn set_bindings(&mut self, line: &str, start: Option<Option<Binding>>, end: Option<Option<Binding>>) {
        if self.get(line).is_some_and(|line| line.is_elbow()) {
            self.change_elbow(line, ElbowChange { start, end, ..ElbowChange::default() }, false);
            return;
        }
        self.change(line, |line| {
            if let Some(linear) = line.linear_mut() {
                linear.start = start.unwrap_or_else(|| linear.start.take());
                linear.end = end.unwrap_or_else(|| linear.end.take());
            }
        });
    }

    /// After elements were deleted: nothing holds on to them any more.
    pub fn let_go(&mut self, gone: &[Name]) {
        for id in gone {
            let Some(element) = self.find(id).cloned() else { continue };
            // What it held on to or was written in.
            let ends = element.linear().into_iter().flat_map(|linear| [&linear.start, &linear.end]).flatten();
            let holders: Vec<Name> =
                ends.map(|binding| binding.to.clone()).chain(element.container().cloned()).collect();
            for holder in &holders {
                if self.get(holder).is_some() {
                    self.change(holder, |holder| holder.bound.retain(|bound| bound.id != *id));
                }
            }
            // What held on to it.
            for bound in &element.bound {
                let Some(other) = self.get(&bound.id).cloned() else { continue };
                if other.container() == Some(id) {
                    self.change(&other.id, |other| {
                        if let Some(text) = other.text_mut() {
                            text.container = None;
                        }
                    });
                }
                for end in [End::Start, End::End] {
                    let held = other.linear().and_then(|linear| linear.binding(end));
                    if held.is_some_and(|binding| binding.to == *id) {
                        self.set_binding(&other.id, end, None);
                    }
                }
            }
        }
    }
}
