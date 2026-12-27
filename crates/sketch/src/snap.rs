//! Putting things in line with others while they are dragged, and lines that show it:
//! `snapping.ts` of Excalidraw 0.18 (MIT).

use std::collections::HashSet;
use std::rc::Rc;

use crate::element::{Element, Kind, Name};
use crate::gesture::Keys;
use crate::handle::Handle;
use crate::math::{Bounds, Point, pt};
use crate::scene::Scene;
use crate::state::Sketch;

/// So close on screen something is put in line.
const NEAR: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// Corners and middles that are in line.
    Points,
    /// The same room between several things.
    Gap,
}

/// A line that shows with what something is in line.
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub shows: Shows,
    pub points: Vec<Point>,
}

fn rounded(p: Point) -> Point {
    let round = |n: f64| (n * 1e6).round() / 1e6;
    pt(round(p.x), round(p.y))
}

/// Up and down become left and right, so that everything is only worked out once.
fn turned(p: Point) -> Point {
    pt(p.y, p.x)
}

fn turned_box(b: &Bounds) -> Bounds {
    Bounds::new(b.y1, b.x1, b.y2, b.x2)
}

/// The room between two things that are beside each other.
#[derive(Clone, Copy, Debug)]
struct Gap {
    start: Bounds,
    end: Bounds,
    /// How far down they are beside each other.
    from: f64,
    to: f64,
}

impl Gap {
    fn width(&self) -> f64 {
        self.end.x1 - self.start.x2
    }
}

#[derive(Clone, Copy, Debug)]
enum Snap {
    Point { own: Point, other: Point },
    Middle(Gap),
    Right(Gap),
    Left(Gap),
}

/// The nearest places to snap to in one direction.
#[derive(Default)]
struct Nearest {
    all: Vec<Snap>,
    by: f64,
    least: f64,
}

impl Nearest {
    fn new(least: f64) -> Self {
        Self { all: Vec::new(), by: 0.0, least }
    }

    fn offer(&mut self, snap: Snap, by: f64) -> bool {
        if by.is_nan() || by.abs() > self.least {
            return false;
        }
        if by.abs() < self.least || self.all.is_empty() {
            if by.abs() < self.least {
                self.all.clear();
            }
            self.by = by;
        }
        self.least = by.abs();
        self.all.push(snap);
        true
    }
}

/// What others are to be in line with.
#[derive(Default)]
struct Others {
    points: Vec<Point>,
    boxes: Vec<Bounds>,
}

impl Others {
    fn gaps(&self, across: bool) -> Vec<Gap> {
        let mut boxes: Vec<Bounds> = self.boxes.iter().map(|b| if across { *b } else { turned_box(b) }).collect();
        boxes.sort_by(|a, b| a.x1.total_cmp(&b.x1));
        let mut out = Vec::new();
        for (at, start) in boxes.iter().enumerate() {
            for end in &boxes[at + 1..] {
                let (from, to) = (start.y1.max(end.y1), start.y2.min(end.y2));
                if start.x2 < end.x1 && from <= to {
                    out.push(Gap { start: *start, end: *end, from, to });
                }
            }
        }
        out
    }

    fn near(&self, own: &[Point], around: Option<&Bounds>, across: bool, least: f64) -> Nearest {
        let mut nearest = Nearest::new(least);
        let turn = |p: Point| if across { p } else { turned(p) };
        for own in own.iter().map(|p| turn(*p)) {
            for other in self.points.iter().map(|p| turn(*p)) {
                nearest.offer(Snap::Point { own, other }, other.x - own.x);
            }
        }
        let Some(around) = around.map(|b| if across { *b } else { turned_box(b) }) else { return nearest };
        for gap in self.gaps(across).into_iter().filter(|gap| around.y1 <= gap.to && around.y2 >= gap.from) {
            let width = gap.width();
            let middle = gap.start.x2 + width / 2.0 - around.center().x;
            let found = width > around.width() && nearest.offer(Snap::Middle(gap), middle);
            if !found && !nearest.offer(Snap::Right(gap), width - (around.x1 - gap.end.x2)) {
                nearest.offer(Snap::Left(gap), (gap.start.x1 - around.x2) - width);
            }
        }
        nearest
    }
}

/// The corners and the middle of what is moved, or of something else.
fn corners(scene: &Scene, elements: &[Rc<Element>], as_box: bool) -> Vec<Point> {
    let (around, angle, round) = match elements {
        [] => return Vec::new(),
        [one] => {
            let round = matches!(one.kind, Kind::Diamond | Kind::Ellipse) && !as_box;
            (scene.coords(one), one.angle, round)
        }
        _ => (scene.common_bounds(elements).unwrap_or(Bounds::NONE), 0.0, false),
    };
    let center = around.center();
    let mut out: Vec<Point> = if round {
        vec![pt(around.x1, center.y), pt(center.x, around.y1), pt(around.x2, center.y), pt(center.x, around.y2)]
    } else {
        around.corners().to_vec()
    };
    out.iter_mut().for_each(|p| *p = p.turned(center, angle));
    if !as_box {
        out.push(center);
    }
    out.into_iter().map(rounded).collect()
}

/// The lines for everything that is in line now.
fn guides(nearest: &Nearest, around: &Bounds, across: bool) -> Vec<Guide> {
    let back = |p: Point| rounded(if across { p } else { turned(p) });
    let around = if across { *around } else { turned_box(around) };
    let mut out: Vec<Guide> = Vec::new();
    let mut lines: Vec<(f64, Vec<Point>)> = Vec::new();
    for snap in &nearest.all {
        let (gap, pairs) = match snap {
            Snap::Point { own, other } => {
                let same = |line: &&mut (f64, Vec<Point>)| (line.0 - own.x).abs() < 1e-6;
                match lines.iter_mut().find(same) {
                    Some((_, points)) => points.extend([*own, *other]),
                    None => lines.push((own.x, vec![*own, *other])),
                }
                continue;
            }
            Snap::Middle(gap) => (gap, [(gap.start.x2, around.x1), (around.x2, gap.end.x1)]),
            Snap::Right(gap) => (gap, [(gap.start.x2, gap.end.x1), (gap.end.x2, around.x1)]),
            Snap::Left(gap) => (gap, [(around.x2, gap.start.x1), (gap.start.x2, gap.end.x1)]),
        };
        let y = f64::midpoint(gap.from.max(around.y1), gap.to.min(around.y2));
        for (from, to) in pairs {
            let guide = Guide { shows: Shows::Gap, points: vec![back(pt(from, y)), back(pt(to, y))] };
            if !out.contains(&guide) {
                out.push(guide);
            }
        }
    }
    for (x, mut points) in lines {
        points.iter_mut().for_each(|p| p.x = x);
        points.sort_by(|a, b| a.y.total_cmp(&b.y));
        points.dedup_by(|a, b| a.same(*b));
        out.push(Guide { shows: Shows::Points, points: points.into_iter().map(back).collect() });
    }
    out
}

impl Sketch {
    /// Ctrl turns it around, unless there is a grid.
    fn snaps(&self, keys: Keys) -> bool {
        if self.snap { !keys.command } else { keys.command && !self.grid }
    }

    /// Everything that can be seen besides these elements.
    fn others(&self, scene: &Scene, without: &[Name]) -> Others {
        let without: HashSet<&Name> = without.iter().collect();
        let sight = self.sight();
        let mut parts: Vec<(Name, Vec<Rc<Element>>)> = Vec::new();
        for one in scene.live() {
            let along = one.frame.as_ref().is_some_and(|frame| without.contains(frame));
            if without.contains(&one.id) || along || one.container().is_some() || !scene.bounds(one).meets(&sight) {
                continue;
            }
            let key = one.groups.last().unwrap_or(&one.id);
            match parts.iter_mut().find(|(name, _)| name == key) {
                Some((_, part)) => part.push(one.clone()),
                None => parts.push((key.clone(), vec![one.clone()])),
            }
        }
        let boxes = parts.iter().filter_map(|(_, part)| scene.common_bounds(part)).collect();
        Others { points: parts.iter().flat_map(|(_, part)| corners(scene, part, false)).collect(), boxes }
    }

    fn least(&self) -> f64 {
        NEAR / self.eye.zoom
    }

    /// How much further elements are moved to be in line with others.
    pub(crate) fn snap_dragged(&mut self, origin: &Scene, ids: &[Name], by: Point, keys: Keys) -> Point {
        self.guides.clear();
        let moved: Vec<Rc<Element>> = ids.iter().filter_map(|id| origin.get(id)).cloned().collect();
        let arrow = moved.len() == 1 && moved[0].is_arrow();
        if !self.snaps(keys) || moved.is_empty() || arrow {
            return pt(0.0, 0.0);
        }
        let others = self.others(origin, ids);
        let Some(around) = origin.common_bounds(&moved) else { return pt(0.0, 0.0) };
        let own = corners(origin, &moved, false);
        let at = |by: Point| (own.iter().map(|p| rounded(*p + by)).collect::<Vec<_>>(), around.moved(by));
        let (points, now) = at(by);
        let least = self.least();
        let snap =
            pt(others.near(&points, Some(&now), true, least).by, others.near(&points, Some(&now), false, least).by);
        let (points, now) = at(by + snap);
        for across in [true, false] {
            self.guides.extend(guides(&others.near(&points, Some(&now), across, 1e-5), &now, across));
        }
        snap
    }

    /// Where a handle is dragged to, so that the side is in line with others.
    pub(crate) fn snap_size(
        &mut self,
        origin: &Scene,
        chosen: &[Rc<Element>],
        handle: Handle,
        p: Point,
        keys: Keys,
    ) -> Point {
        self.guides.clear();
        let turned = matches!(chosen, [one] if one.angle.abs() > 0.01);
        if !self.snaps(keys) || turned || chosen.is_empty() {
            return p;
        }
        let ids: Vec<Name> = chosen.iter().map(|one| one.id.clone()).collect();
        let others = self.others(origin, &ids);
        let least = self.least();
        let mut snap = pt(0.0, 0.0);
        if handle.is_left() || handle.is_right() {
            snap.x = others.near(&[p], None, true, least).by;
        }
        if handle.is_up() || handle.is_down() {
            snap.y = others.near(&[p], None, false, least).by;
        }
        self.show_corners(&others, &[p + snap]);
        p + snap
    }

    /// The same for the corner of an element that is being drawn.
    pub(crate) fn snap_new(&mut self, element: &Rc<Element>, _from: Point, p: Point, keys: Keys) -> Point {
        self.guides.clear();
        if !self.snaps(keys) {
            return p;
        }
        let others = self.others(&self.scene, std::slice::from_ref(&element.id));
        let least = self.least();
        let snap = pt(others.near(&[p], None, true, least).by, others.near(&[p], None, false, least).by);
        self.show_corners(&others, &[p + snap]);
        p + snap
    }

    /// Before something is drawn: with what the pointer is in line.
    pub(crate) fn snap_pointer(&mut self, p: Point, keys: Keys) {
        if self.snaps(keys) {
            let others = self.others(&self.scene, &[]);
            let least = self.least();
            let snap = pt(others.near(&[p], None, true, least).by, others.near(&[p], None, false, least).by);
            self.show_corners(&others, &[p + snap]);
        }
    }

    fn show_corners(&mut self, others: &Others, points: &[Point]) {
        let points: Vec<Point> = points.iter().map(|p| rounded(*p)).collect();
        for across in [true, false] {
            let nearest = others.near(&points, None, across, 1e-5);
            self.guides.extend(guides(&nearest, &Bounds::NONE, across));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sketch() -> Sketch {
        let shape = |id: &str, x: i32, y: i32| json!({ "id": id, "type": "rectangle", "x": x, "y": y, "width": 50, "height": 50 });
        let elements = [shape("a", 0, 0), shape("b", 100, 10), shape("c", 400, 300)];
        let mut sketch = Sketch::new(&json!({ "elements": elements }), false);
        sketch.set_room(1000.0, 800.0);
        sketch.snap = true;
        sketch
    }

    #[test]
    fn what_is_dragged_stops_in_line_with_others() {
        let mut sketch = sketch();
        let origin = sketch.scene.copy();
        let ids = ["c".into()];
        // Its left side comes to that of the first one.
        let snap = sketch.snap_dragged(&origin, &ids, pt(-397.0, 40.0), Keys::default());
        assert_eq!(snap, pt(-3.0, 0.0));
        assert!(sketch.guides.iter().any(|guide| guide.shows == Shows::Points), "{:?}", sketch.guides);
        // There is as much room behind the second one as between the two.
        let snap = sketch.snap_dragged(&origin, &ids, pt(-197.0, -285.0), Keys::default());
        assert_eq!(snap.x, -3.0);
        assert!(sketch.guides.iter().any(|guide| guide.shows == Shows::Gap), "{:?}", sketch.guides);
        let command = Keys { command: true, ..Keys::default() };
        assert_eq!(sketch.snap_dragged(&origin, &ids, pt(-397.0, 40.0), command), pt(0.0, 0.0));
    }

    #[test]
    fn sides_stop_in_line_as_well() {
        let mut sketch = sketch();
        let origin = sketch.scene.copy();
        let chosen = [origin.get("a").unwrap().clone()];
        let p = sketch.snap_size(&origin, &chosen, Handle::Se, pt(96.0, 64.0), Keys::default());
        assert_eq!(p, pt(100.0, 60.0));
    }
}
