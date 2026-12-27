//! Charts by the keyboard: Ctrl and an arrow key put another shape beside the selected one
//! and lead an arrow there, Alt and an arrow key go along the arrows. From `flowchart.ts`
//! of Excalidraw 0.18 (MIT).

use std::rc::Rc;

use crate::bind::End;
use crate::elbow::Way;
use crate::element::{Elbow, Element, Kind, Linear, Name};
use crate::math::{Bounds, Point, pt};
use crate::state::Sketch;

/// Between a shape and the ones that grow out of it, and between those.
const AWAY: f64 = 100.0;
const APART: f64 = 100.0;

/// The shapes that were made since Ctrl was pressed.
#[derive(Clone, Debug)]
pub struct Growing {
    from: Name,
    way: Way,
    /// Shapes and the arrows that lead to them.
    made: Vec<Name>,
    count: usize,
}

/// The way through a chart since Alt was pressed.
#[derive(Clone, Debug, Default)]
pub struct Walk {
    seen: Vec<Name>,
    /// Several shapes in the same direction, one after another.
    row: Vec<Name>,
    way: Option<Way>,
}

fn can_grow(one: &Element) -> bool {
    matches!(one.kind, Kind::Rectangle | Kind::Diamond | Kind::Ellipse)
}

impl Sketch {
    /// The shapes that arrows lead to from another one, or come from, on one side of it.
    fn beside(&self, from: &Element, way: Way) -> Vec<Rc<Element>> {
        let mut out: Vec<Rc<Element>> = Vec::new();
        for bound in from.bound.iter().filter(|bound| !bound.text) {
            let Some(linear) = self.scene.get(&bound.id).and_then(|arrow| arrow.linear()) else { continue };
            let ends = [&linear.start, &linear.end];
            let other = ends.into_iter().flatten().find(|binding| binding.to != from.id);
            let Some(other) = other.and_then(|binding| self.scene.get(&binding.to)) else { continue };
            let by = other.middle() - from.middle();
            // Compared with the size of the shape, so that a wide one has sides as well.
            let side = Way::of(pt(by.x / from.width.max(1.0), by.y / from.height.max(1.0)));
            if side == way && !out.iter().any(|one| one.id == other.id) {
                out.push(other.clone());
            }
        }
        out.sort_by(|a, b| if way.is_level() { a.y.total_cmp(&b.y) } else { a.x.total_cmp(&b.x) });
        out
    }

    pub(crate) fn grow_chart(&mut self, by: Point) -> bool {
        let way = Way::of(by);
        let from = match &self.growing {
            Some(growing) => self.scene.get(&growing.from).cloned(),
            None => self.single().filter(|one| can_grow(one)).cloned(),
        };
        let Some(from) = from else { return false };
        let again = self.growing.take().filter(|growing| growing.way == way);
        let count = again.as_ref().map_or(1, |growing| growing.count + 1);
        // Made anew every time, so that they stay in the middle.
        for id in again.into_iter().flat_map(|growing| growing.made) {
            self.scene.change(&id, |one| one.deleted = true);
            self.scene.let_go(&[id]);
        }
        let taken = self.beside(&from, way).iter().map(|one| self.scene.bounds(one)).fold(Bounds::NONE, Bounds::join);
        let (w, h) = (from.width, from.height);
        let step = if way.is_level() { h + APART } else { w + APART };
        let mut made = Vec::new();
        for at in 0..count {
            let along = (at as f64 - (count - 1) as f64 / 2.0) * step;
            let mut place = from.at()
                + match way {
                    Way::Right => pt(w + AWAY, along),
                    Way::Left => pt(-w - AWAY, along),
                    Way::Down => pt(along, h + AWAY),
                    Way::Up => pt(along, -h - AWAY),
                };
            if !taken.is_empty() {
                // Next to those that are there already.
                if way.is_level() {
                    place.y = taken.y2 + APART + at as f64 * step;
                } else {
                    place.x = taken.x2 + APART + at as f64 * step;
                }
            }
            let mut one = (*from).clone();
            (one.id, one.seed) = (crate::chance::id(), crate::chance::integer());
            (one.x, one.y, one.index, one.link) = (place.x, place.y, None, None);
            one.bound.clear();
            let to = self.scene.add(one);
            made.push(self.connect(&from, &to, way));
            made.push(to);
        }
        self.growing = Some(Growing { from: from.id.clone(), way, made, count });
        true
    }

    fn connect(&mut self, from: &Element, to: &Name, way: Way) -> Name {
        let Some(end) = self.scene.get(to).cloned() else { return to.clone() };
        const GAP: f64 = 6.0;
        let side = |one: &Element, way: Way| {
            let Bounds { x1, y1, x2, y2 } = one.frame_box();
            let middle = one.middle();
            match way {
                Way::Right => pt(x2 + GAP, middle.y),
                Way::Left => pt(x1 - GAP, middle.y),
                Way::Down => pt(middle.x, y2 + GAP),
                Way::Up => pt(middle.x, y1 - GAP),
            }
        };
        let (a, b) = (side(from, way), side(&end, way.back()));
        let linear = Linear {
            points: vec![pt(0.0, 0.0), b - a].into(),
            end_head: Some(self.style.end_head.clone().unwrap_or(crate::element::Arrowhead::Arrow)),
            start_head: self.style.start_head.clone(),
            elbow: Some(Elbow::default()),
            ..Linear::default()
        };
        let mut arrow = Element::new(Kind::Arrow(linear), a);
        (arrow.stroke, arrow.stroke_width, arrow.stroke_style) =
            (from.stroke.clone(), from.stroke_width, from.stroke_style.clone());
        (arrow.opacity, arrow.roughness, arrow.frame) = (from.opacity, from.roughness, from.frame.clone());
        let id = self.scene.add(arrow);
        self.scene.bind_end(&id, &from.id, End::Start);
        self.scene.bind_end(&id, to, End::End);
        self.scene.move_points(&id, &[(0, pt(0.0, 0.0))], false);
        id
    }

    /// Nothing of what has grown stays.
    pub(crate) fn stop_growing(&mut self) {
        for id in self.growing.take().into_iter().flat_map(|growing| growing.made) {
            self.scene.change(&id, |one| one.deleted = true);
            self.scene.let_go(&[id]);
        }
    }

    /// Ctrl was let go: what has grown stays.
    pub(crate) fn finish_growing(&mut self) {
        let Some(growing) = self.growing.take() else { return };
        let shapes = growing.made.iter().filter(|id| self.scene.get(id).is_some_and(|one| can_grow(one)));
        // Go on with the one in the middle.
        let shapes: Vec<Name> = shapes.cloned().collect();
        if let Some(next) = shapes.get(shapes.len() / 2) {
            self.pick([next.clone()]);
        }
        self.settle();
    }

    pub(crate) fn walk_chart(&mut self, by: Point) -> bool {
        let way = Way::of(by);
        let Some(from) = self.single().cloned() else { return false };
        if self.walk.way == Some(way) && self.walk.row.len() > 1 && self.walk.row.contains(&from.id) {
            // The next one of several.
            let at = self.walk.row.iter().position(|id| *id == from.id).unwrap_or(0);
            let next = self.walk.row[(at + 1) % self.walk.row.len()].clone();
            self.pick([next]);
            self.show_picked();
            return true;
        }
        let row: Vec<Name> = self.beside(&from, way).iter().map(|one| one.id.clone()).collect();
        let next = row.iter().find(|id| !self.walk.seen.contains(id)).or(row.first()).cloned();
        let Some(next) = next else { return true };
        self.walk.seen.push(from.id.clone());
        (self.walk.row, self.walk.way) = (row, Some(way));
        self.pick([next]);
        self.show_picked();
        true
    }

    /// Brings what is selected into view, if it isn't.
    pub(crate) fn show_picked(&mut self) {
        let Some((width, height)) = self.room else { return };
        let Some(around) = self.scene.common_bounds(&self.chosen()) else { return };
        if !self.eye.sight(width, height).holds(&around) {
            let center = around.center();
            self.eye.scroll = pt(width / self.eye.zoom / 2.0 - center.x, height / self.eye.zoom / 2.0 - center.y);
        }
    }
}
