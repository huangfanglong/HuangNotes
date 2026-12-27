//! Arrows that go around corners, as `elbowArrow.ts` of Excalidraw 0.18 (MIT) leads them.
//! Their pieces are level or upright. They find their way around the two shapes that they
//! hold on to, and pieces that were moved by hand stay where they are.

use std::rc::Rc;

use crate::bind::{self, End, GAP, turned_box};
use crate::edge;
use crate::element::{Binding, Element, FixedSegment, Kind};
use crate::math::{Bounds, Point, pt};
use crate::route::{self, Offsets};
use crate::scene::Scene;

/// Between a shape and the first corner.
pub const ROOM: f64 = 40.0;
/// Pieces shorter than this are left out.
const SHORT: f64 = 1.0;
const FAR: f64 = 1e6;

/// The four directions that such an arrow can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Right,
    Down,
    Left,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    pub fn of(by: Point) -> Self {
        if by.x > by.y.abs() {
            Self::Right
        } else if by.x <= -by.y.abs() {
            Self::Left
        } else if by.y > by.x.abs() {
            Self::Down
        } else {
            Self::Up
        }
    }

    fn between(from: Point, to: Point) -> Self {
        Self::of(to - from)
    }

    pub fn is_level(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub fn back(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }

    /// Whether it goes to where the numbers are larger.
    fn is_forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

/// What is to be different in such an arrow. The rest of it follows.
#[derive(Clone, Debug, Default)]
pub struct ElbowChange {
    pub at: Option<Point>,
    /// All points, or only the first and the last.
    pub points: Option<Vec<Point>>,
    pub fixed: Option<Vec<FixedSegment>>,
    pub start: Option<Option<Binding>>,
    pub end: Option<Option<Binding>>,
}

/// An arrow with its new points, which are in the sketch.
#[derive(Default)]
struct Shaped {
    points: Vec<Point>,
    fixed: Vec<FixedSegment>,
    start_is_special: Option<bool>,
    end_is_special: Option<bool>,
}

/// The arrow as it is worked on.
struct Arrow<'a> {
    at: Point,
    points: &'a [Point],
    fixed: Vec<FixedSegment>,
    start: Option<Binding>,
    end: Option<Binding>,
    /// Whether it held on to something at its start until now.
    was_bound: bool,
    heads: (bool, bool),
    special: (Option<bool>, Option<bool>),
}

/// Where an arrow leaves and where it arrives.
struct Ends {
    start: Point,
    end: Point,
    start_way: Way,
    end_way: Way,
    start_shape: Option<Rc<Element>>,
    end_shape: Option<Rc<Element>>,
    ask: route::Ask,
}

fn is_in_triangle([a, b, c]: [Point; 3], p: Point) -> bool {
    let side = |a: Point, b: Point| (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
    let sides = [side(a, b), side(b, c), side(c, a)];
    !(sides.iter().any(|side| *side < 0.0) && sides.iter().any(|side| *side > 0.0))
}

/// On which side of a shape a place is.
fn side_of(shape: &Element, around: &Bounds, p: Point) -> Way {
    let middle = around.center();
    let out = |corner: Point| middle + (corner - middle) * 2.0;
    if shape.kind == Kind::Diamond {
        let own = shape.frame_box();
        if p.x < own.x1 {
            return Way::Left;
        } else if p.y < own.y1 {
            return Way::Up;
        } else if p.x > own.x2 {
            return Way::Right;
        } else if p.y > own.y2 {
            return Way::Down;
        }
        let center = own.center();
        let corner = |x: f64, y: f64| out(pt(x, y)).turned(middle, shape.angle);
        let (top, right) = (corner(center.x, own.y1), corner(own.x2, center.y));
        let (bottom, left) = (corner(center.x, own.y2), corner(own.x1, center.y));
        let along = |a: Point, b: Point| match (b.y - a.y).atan2(b.x - a.x).to_degrees() {
            degrees if degrees < 45.0 => Way::Up,
            degrees if degrees < 135.0 => Way::Right,
            _ => Way::Down,
        };
        return if is_in_triangle([top, right, middle], p) {
            along(top, right)
        } else if is_in_triangle([right, bottom, middle], p) {
            along(right, bottom)
        } else if is_in_triangle([bottom, left, middle], p) {
            along(bottom, left)
        } else {
            along(left, top)
        };
    }
    let [a, b, c, d] = around.corners().map(out);
    if is_in_triangle([a, b, middle], p) {
        Way::Up
    } else if is_in_triangle([b, c, middle], p) {
        Way::Right
    } else if is_in_triangle([c, d, middle], p) {
        Way::Down
    } else {
        Way::Left
    }
}

impl Arrow<'_> {
    /// The points in the sketch.
    fn places(&self) -> Vec<Point> {
        self.points.iter().map(|p| *p + self.at).collect()
    }
}

/// Only the points where the arrow turns.
fn corners(points: Vec<Point>) -> Vec<Point> {
    if points.len() < 2 {
        return points;
    }
    let is_level = |a: Point, b: Point| (a.y - b.y).abs() < (a.x - b.x).abs();
    let mut before = is_level(points[0], points[1]);
    let mut out = Vec::with_capacity(points.len());
    for (at, p) in points.iter().enumerate() {
        if at == 0 || at + 1 == points.len() {
            out.push(*p);
            continue;
        }
        let next = is_level(*p, points[at + 1]);
        if before != next {
            out.push(*p);
        }
        before = next;
    }
    out
}

fn without_short(points: Vec<Point>) -> Vec<Point> {
    if points.len() < 4 {
        return points;
    }
    let last = points.len() - 1;
    let keep = |at: usize| at == 0 || at == last || points[at - 1].to(points[at]) > SHORT;
    (0..points.len()).filter(|at| keep(*at)).map(|at| points[at]).collect()
}

impl Scene {
    fn shape_for(&self, binding: Option<&Binding>) -> Option<Rc<Element>> {
        self.get(&binding?.to).filter(|shape| shape.can_be_bound()).cloned()
    }

    /// Where such an arrow leaves and arrives, and what it has to go around.
    fn elbow_ends(&self, arrow: &Arrow, first: Point, last: Point, dragging: bool) -> Ends {
        let (own_start, own_end) = (self.shape_for(arrow.start.as_ref()), self.shape_for(arrow.end.as_ref()));
        let hovered = |p: Point, own: &Option<Rc<Element>>| {
            let found = dragging.then(|| self.holder_at(p, None, true)).flatten();
            found.and_then(|id| self.get(&id)).cloned().or_else(|| own.clone())
        };
        let (start_shape, end_shape) = (hovered(first, &own_start), hovered(last, &own_end));
        let place = |p: Point, own: &Option<Rc<Element>>, shape: &Option<Rc<Element>>, binding: Option<&Binding>| {
            if dragging {
                return shape.as_ref().map_or(p, |shape| bind::to_middle(shape, bind::at_outline(shape, p)));
            }
            let Some(own) = own else { return p };
            let fixed = bind::fixed_place(own, binding.and_then(|binding| binding.fixed).unwrap_or(pt(0.0, 0.0)));
            // After the shape was made larger or smaller it isn't as far from it as it should be.
            if (edge::distance(own, fixed) - GAP).abs() > 0.01 { bind::at_outline(own, p) } else { fixed }
        };
        let start = place(first, &own_start, &start_shape, arrow.start.as_ref());
        let end = place(last, &own_end, &end_shape, arrow.end.as_ref());
        let way = |p: Point, other: Point, shape: &Option<Rc<Element>>, asked: Point| {
            let Some(shape) = shape else { return Way::of(other - p) };
            let distance = edge::distance(shape, asked);
            if distance > bind::reach(shape, shape.width, shape.height, None) || distance == 0.0 {
                return Way::of(p - shape.middle());
            }
            side_of(shape, &turned_box(shape).grown(edge::distance(shape, p)), p)
        };
        let start_way = way(start, end, &start_shape, first);
        let end_way = way(end, start, &end_shape, last);
        let head = |has: bool| if has { GAP * 6.0 } else { GAP * 2.0 };
        let mut ask = route::Ask::new(
            (start, start_way, start_shape.as_ref().map(|shape| turned_box(shape)), head(arrow.heads.0)),
            (end, end_way, end_shape.as_ref().map(|shape| turned_box(shape)), head(arrow.heads.1)),
        );
        ask.start_closed = arrow.was_bound;
        Ends { start, end, start_way, end_way, start_shape, end_shape, ask }
    }

    /// Changes an arrow with corners and leads it to where it has to go then.
    pub fn change_elbow(&mut self, id: &str, change: ElbowChange, dragging: bool) -> bool {
        let Some(element) = self.get(id).cloned() else { return false };
        let Some(linear) = element.linear() else { return false };
        let Some(elbow) = &linear.elbow else { return false };
        let ElbowChange { at, points, fixed, start, end } = change;
        let clamp = |p: Point| pt(p.x.clamp(-FAR, FAR), p.y.clamp(-FAR, FAR));
        let points: Option<Vec<Point>> = points.map(|points| points.into_iter().map(clamp).collect());
        let arrow = Arrow {
            at: clamp(at.unwrap_or(element.at())),
            points: &linear.points,
            fixed: elbow.fixed.clone().unwrap_or_default(),
            start: start.clone().unwrap_or_else(|| linear.start.clone()),
            end: end.clone().unwrap_or_else(|| linear.end.clone()),
            was_bound: linear.start.is_some(),
            heads: (linear.start_head.is_some(), linear.end_head.is_some()),
            special: (elbow.start_is_special, elbow.end_is_special),
        };
        let same_ends = start.as_ref() == Some(&linear.start) && end.as_ref() == Some(&linear.end);
        let bound = [&start, &end].into_iter().flatten().any(Option::is_some);
        let shaped = if linear.points.len() < 2 {
            None
        } else {
            self.shape_elbow(&arrow, points.as_deref(), fixed.as_deref(), bound, same_ends, dragging)
        };
        let Arrow { start, end, .. } = arrow;
        self.change(id, |element| {
            element.angle = 0.0;
            if let Some(shaped) = &shaped
                && let Some(first) = shaped.points.first().copied()
            {
                let points: Vec<Point> = shaped.points.iter().map(|p| clamp(*p - first)).collect();
                let at = clamp(first);
                (element.x, element.y) = (at.x, at.y);
                element.set_points(points.into());
            }
            let Some(linear) = element.linear_mut() else { return };
            (linear.start, linear.end) = (start, end);
            let Some(elbow) = &mut linear.elbow else { return };
            if let Some(shaped) = shaped {
                elbow.fixed = Some(shaped.fixed).filter(|fixed| !fixed.is_empty());
                (elbow.start_is_special, elbow.end_is_special) = (shaped.start_is_special, shaped.end_is_special);
            } else if fixed.is_some() {
                elbow.fixed = fixed.filter(|fixed| !fixed.is_empty());
            }
        })
    }

    /// Leads the arrow anew without anything else being different.
    pub fn renew_elbow(&mut self, id: &str) {
        self.change_elbow(id, ElbowChange::default(), false);
    }

    fn shape_elbow(
        &self,
        arrow: &Arrow,
        points: Option<&[Point]>,
        fixed: Option<&[FixedSegment]>,
        bound: bool,
        same_ends: bool,
        dragging: bool,
    ) -> Option<Shaped> {
        let last = arrow.points.len() - 1;
        let next: Vec<Point> = match points {
            Some([start, end]) => (0..=last)
                .map(|at| {
                    if at == 0 {
                        *start
                    } else if at == last {
                        *end
                    } else {
                        arrow.points[at]
                    }
                })
                .collect(),
            Some(points) => points.to_vec(),
            None => arrow.points.to_vec(),
        };
        let (Some(first_point), Some(last_point)) = (next.first().copied(), next.last().copied()) else { return None };
        let lost = |binding: &Option<Binding>| binding.is_some() && self.shape_for(binding.as_ref()).is_none();
        if lost(&arrow.start) || lost(&arrow.end) {
            return Some(Shaped {
                points: next.iter().map(|p| *p + arrow.at).collect(),
                fixed: arrow.fixed.clone(),
                start_is_special: arrow.special.0,
                end_is_special: arrow.special.1,
            });
        }
        if points.is_none() && fixed.is_none() && !bound {
            return self.renormalize(arrow);
        }
        let all_same = |points: &[Point]| {
            points.iter().enumerate().all(|(at, p)| arrow.points.get(at).is_some_and(|before| p.same(*before)))
        };
        if same_ends && points.is_none_or(all_same) {
            return None;
        }
        let ends = self.elbow_ends(arrow, first_point + arrow.at, last_point + arrow.at, dragging);
        let segments: Vec<FixedSegment> = fixed.map_or_else(|| arrow.fixed.clone(), <[FixedSegment]>::to_vec);
        if segments.is_empty() {
            let points = corners(without_short(ends.ask.find()?));
            return Some(Shaped { points, ..Shaped::default() });
        }
        if arrow.fixed.len() > segments.len() {
            return self.release(arrow, &segments);
        }
        let Some(_) = points else { return move_segment(arrow, segments, &ends) };
        if fixed.is_some() {
            // It is made larger or smaller as a whole.
            return Some(Shaped {
                points: next.iter().map(|p| *p + arrow.at).collect(),
                fixed: segments,
                start_is_special: arrow.special.0,
                end_is_special: arrow.special.1,
            });
        }
        drag_end(arrow, &next, &segments, &ends)
    }

    /// Joins pieces that go the same way, and leaves out those that are too short.
    fn renormalize(&self, arrow: &Arrow) -> Option<Shaped> {
        if arrow.fixed.is_empty() {
            return None;
        }
        let mut fixed = arrow.fixed.clone();
        let find = |fixed: &[FixedSegment], index: usize| fixed.iter().position(|segment| segment.index == index);
        let points = arrow.places();
        let mut joined: Vec<Point> = Vec::new();
        for (at, p) in points.iter().enumerate() {
            if at >= 2 && Way::between(points[at - 1], *p) == Way::between(points[at - 2], points[at - 1]) {
                if let Some(this) = find(&fixed, at) {
                    fixed[this].start = points[at - 2] - arrow.at;
                }
                if let Some(before) = find(&fixed, at - 1) {
                    fixed.remove(before);
                }
                joined.pop();
                fixed.iter_mut().filter(|segment| segment.index > at - 1).for_each(|segment| segment.index -= 1);
            }
            joined.push(*p);
        }
        let mut next: Vec<Point> = Vec::new();
        for (at, p) in joined.iter().enumerate() {
            if at >= 3 && joined[at - 2].to(joined[at - 1]) < SHORT {
                for index in [at - 1, at - 2] {
                    if let Some(gone) = find(&fixed, index) {
                        fixed.remove(gone);
                    }
                }
                next.truncate(next.len().saturating_sub(2));
                fixed.iter_mut().filter(|segment| segment.index > at - 2).for_each(|segment| segment.index -= 2);
                let level = Way::between(joined[at - 1], *p).is_level();
                next.push(if level { pt(p.x, joined[at - 2].y) } else { pt(joined[at - 2].x, p.y) });
            } else {
                next.push(*p);
            }
        }
        fixed.retain(|segment| segment.index != 1 && segment.index + 1 != next.len());
        if fixed.is_empty() {
            let ends = self.elbow_ends(arrow, *next.first()?, *next.last()?, false);
            let points = corners(without_short(ends.ask.find()?));
            return Some(Shaped { points, ..Shaped::default() });
        }
        Some(Shaped { points: next, fixed, start_is_special: arrow.special.0, end_is_special: arrow.special.1 })
    }

    /// A piece that was fixed finds its own way again.
    fn release(&self, arrow: &Arrow, segments: &[FixedSegment]) -> Option<Shaped> {
        let kept = |segment: &FixedSegment| segments.iter().any(|other| other.index == segment.index);
        let gone = arrow.fixed.iter().position(|segment| !kept(segment))?;
        let index = arrow.fixed[gone].index;
        let before = gone.checked_sub(1).map(|at| arrow.fixed[at]);
        let after = arrow.fixed.get(gone + 1).copied();
        let from = arrow.at + before.map_or(pt(0.0, 0.0), |segment| segment.end);
        let to = arrow.at + after.map_or(*arrow.points.last()?, |segment| segment.start);
        let part = Arrow {
            at: from,
            points: arrow.points,
            fixed: Vec::new(),
            start: arrow.start.clone().filter(|_| before.is_none()),
            end: arrow.end.clone().filter(|_| after.is_none()),
            was_bound: arrow.was_bound,
            heads: (false, false),
            special: (None, None),
        };
        let ends = self.elbow_ends(&part, from, to, false);
        let found = corners(without_short(ends.ask.find()?));
        let start = *found.first()?;
        let places = arrow.places();
        let mut next: Vec<Point> = places[..before.map_or(0, |segment| segment.index.min(places.len()))].to_vec();
        next.extend(found.iter().map(|p| *p - start + from));
        if let Some(after) = after {
            next.extend(places.iter().skip(after.index));
        }
        let lost = after.map_or(arrow.points.len(), |segment| segment.index) as isize
            - before.map_or(0, |segment| segment.index) as isize
            - 1;
        let mut fixed = segments.to_vec();
        for segment in fixed.iter_mut().filter(|segment| segment.index > index) {
            segment.index = (segment.index as isize - lost + found.len() as isize - 1).max(1) as usize;
        }
        let mut points = Vec::new();
        for (at, p) in next.iter().enumerate() {
            if let (Some(before), Some(after)) = (at.checked_sub(1).map(|at| next[at]), next.get(at + 1)) {
                let (one, two) = (Way::between(before, *p), Way::between(*p, *after));
                if one == two {
                    fixed.iter_mut().filter(|segment| segment.index > at).for_each(|segment| segment.index -= 1);
                    continue;
                }
                if one == two.back() {
                    fixed.iter_mut().filter(|segment| segment.index > at).for_each(|segment| segment.index += 1);
                    points.push(*p);
                }
            }
            points.push(*p);
        }
        Some(Shaped { points, fixed, start_is_special: Some(false), end_is_special: Some(false) })
    }
}

/// Moves a coordinate of a point: the height of level pieces, the side of upright ones.
fn align(p: &mut Point, level: bool, to: Point) {
    if level {
        p.y = to.y;
    } else {
        p.x = to.x;
    }
}

/// A piece is moved by hand.
fn move_segment(arrow: &Arrow, mut segments: Vec<FixedSegment>, ends: &Ends) -> Option<Shaped> {
    let last = arrow.points.len() - 1;
    let active = segments.iter().enumerate().position(|(at, segment)| match arrow.fixed.get(at) {
        Some(before) if before.index == segment.index => {
            let level = segment.start.x != before.start.x && segment.end.x != before.end.x;
            let upright = segment.start.y != before.start.y && segment.end.y != before.end.y;
            level != upright
        }
        _ => true,
    })?;
    let had = |index: usize| arrow.fixed.iter().any(|segment| segment.index == index);
    let (had_first, had_last) = (had(1), had(last));
    let length = segments[active].start.to(segments[active].end);
    let room = if length < ROOM + 5.0 { length / 2.0 } else { ROOM };
    let aside = |way: Way| {
        let by = if way.is_forward() { room } else { -room };
        if way.is_level() { pt(by, 0.0) } else { pt(0.0, by) }
    };
    if !had_first && segments[active].index == 1 && ends.start_shape.is_some() {
        segments[active].start += aside(ends.start_way);
    }
    if !had_last && segments[active].index == last && ends.end_shape.is_some() {
        segments[active].end += aside(ends.end_way);
    }
    for segment in &mut segments {
        segment.start += arrow.at;
        segment.end += arrow.at;
    }
    let mut points = arrow.places();
    let FixedSegment { index: to, start, end } = segments[active];
    if to == 0 || to >= points.len() {
        return None;
    }
    let from = to - 1;
    let level = |a: Point, b: Point| (!a.same(b)).then(|| Way::between(b, a).is_level());
    let before = from.checked_sub(1).and_then(|at| level(points[at], points[from]));
    let after = points.get(to + 1).and_then(|next| level(*next, points[to]));
    if let Some(level) = before {
        align(&mut points[from - 1], level, start);
    }
    (points[from], points[to]) = (start, end);
    if let Some(level) = after {
        align(&mut points[to + 1], level, end);
    }
    if let Some(previous) = segments.iter_mut().find(|segment| segment.index == from) {
        let level = Way::between(previous.start, previous.end).is_level();
        align(&mut previous.start, level, start);
        previous.end = start;
    }
    if let Some(next) = segments.iter_mut().find(|segment| segment.index == to + 1) {
        let level = Way::between(next.start, next.end).is_level();
        align(&mut next.end, level, end);
        next.start = end;
    }
    let (first_place, last_place) = (arrow.places()[0], arrow.places()[last]);
    if !had_first && from == 0 {
        let level = match ends.start_shape {
            Some(_) => ends.start_way.is_level(),
            None => Way::between(points[0], points[1]).is_level(),
        };
        let corner = if level { pt(start.x, first_place.y) } else { pt(first_place.x, start.y) };
        points.insert(0, corner);
        if ends.start_shape.is_some() {
            points.insert(0, first_place);
        }
        let more = if ends.start_shape.is_some() { 2 } else { 1 };
        segments.iter_mut().for_each(|segment| segment.index += more);
    }
    if !had_last && to == last {
        points.push(if ends.end_way.is_level() { pt(end.x, last_place.y) } else { pt(last_place.x, end.y) });
        if ends.end_shape.is_some() {
            points.push(last_place);
        }
    }
    for segment in &mut segments {
        segment.start = segment.start - arrow.at;
        segment.end = segment.end - arrow.at;
    }
    Some(Shaped { points, fixed: segments, start_is_special: Some(false), end_is_special: Some(false) })
}

/// The two points that lead from the end of an arrow to its first piece that stays.
/// Returns whether there is one more than usual, because it couldn't leave the shape that way.
fn join(end: Point, way: Way, second: Point, third: Point, holds: bool) -> (Vec<Point>, bool) {
    let level = Way::of(second - third).is_level();
    if holds && way.is_level() == level {
        let out = if way.is_forward() { ROOM } else { -ROOM };
        let far = if level { pt(end.x + out, third.y) } else { pt(third.x, end.y + out) };
        let near = if way.is_level() { pt(end.x + out, end.y) } else { pt(end.x, end.y + out) };
        return (vec![near, far], true);
    }
    (vec![if level { pt(end.x, second.y) } else { pt(second.x, end.y) }], false)
}

/// An end is moved while other pieces are fixed: the arrow keeps all of its pieces.
fn drag_end(arrow: &Arrow, next: &[Point], segments: &[FixedSegment], ends: &Ends) -> Option<Shaped> {
    let last = next.len() - 1;
    let places: Vec<Point> = (0..=last)
        .map(|at| {
            arrow.at + if at == 0 || at == last { next[at] } else { arrow.points.get(at).copied().unwrap_or(next[at]) }
        })
        .collect();
    let mut fixed = segments.to_vec();
    let (had_start, had_end) = (arrow.special.0 == Some(true), arrow.special.1 == Some(true));
    let skip = |special: bool| if special { 3 } else { 2 };
    let from = skip(had_start);
    let to = places.len().checked_sub(skip(had_end))?;
    let inner = if from < to { places[from..to].to_vec() } else { Vec::new() };

    let (second, third) = (*places.get(from - 1)?, *places.get(from)?);
    let (lead, start_is_special) = join(ends.start, ends.start_way, second, third, ends.start_shape.is_some());
    match (had_start, start_is_special) {
        (false, true) => fixed.iter_mut().filter(|segment| segment.index > 1).for_each(|segment| segment.index += 1),
        (true, false) => fixed.iter_mut().filter(|segment| segment.index > 1).for_each(|segment| segment.index -= 1),
        _ => {}
    }
    let (second, third) = (*places.get(to)?, *places.get(to.checked_sub(1)?)?);
    let (mut tail, end_is_special) = join(ends.end, ends.end_way, second, third, ends.end_shape.is_some());
    tail.reverse();

    let points: Vec<Point> = [ends.start].into_iter().chain(lead).chain(inner).chain(tail).chain([ends.end]).collect();
    let place = |index: usize| points.get(index).map(|p| *p - ends.start);
    let fixed = fixed.iter().filter_map(|segment| {
        let index = segment.index;
        Some(FixedSegment { index, start: place(index.checked_sub(1)?)?, end: place(index)? })
    });
    let fixed = fixed.collect();
    Some(Shaped { points, fixed, start_is_special: Some(start_is_special), end_is_special: Some(end_is_special) })
}

impl Scene {
    /// Moves a piece of the arrow to a place and fixes it there. Returns its index after that
    /// and where its middle is.
    pub fn move_piece(&mut self, id: &str, index: usize, p: Point) -> Option<(usize, Point)> {
        let arrow = self.get(id)?.clone();
        let linear = arrow.linear()?;
        let points = &linear.points;
        let (a, b) = (*points.get(index.checked_sub(1)?)?, *points.get(index)?);
        let level = Way::between(a, b).is_level();
        let to = p - arrow.at();
        let place = |at: Point| if level { pt(at.x, to.y) } else { pt(to.x, at.y) };
        let mut fixed = linear.elbow.as_ref()?.fixed.clone().unwrap_or_default();
        fixed.retain(|segment| segment.index != index);
        fixed.push(FixedSegment { index, start: place(a), end: place(b) });
        fixed.sort_by_key(|segment| segment.index);
        let at = fixed.iter().filter(|segment| segment.index < index).count();
        self.change_elbow(id, ElbowChange { fixed: Some(fixed), ..ElbowChange::default() }, false);
        let arrow = self.get(id)?;
        let segment = arrow.linear()?.elbow.as_ref()?.fixed.as_ref()?.get(at)?;
        Some((segment.index, arrow.at() + segment.start.middle(segment.end)))
    }

    /// Lets a piece go that was fixed.
    pub fn free_piece(&mut self, id: &str, index: usize) {
        let Some(elbow) = self.get(id).and_then(|arrow| arrow.linear()?.elbow.as_ref()) else { return };
        let mut fixed = elbow.fixed.clone().unwrap_or_default();
        fixed.retain(|segment| segment.index != index);
        self.change_elbow(id, ElbowChange { fixed: Some(fixed), ..ElbowChange::default() }, false);
        self.renew_elbow(id);
    }

    /// Whether an end of the arrow is bound, by which it can't be moved as a whole.
    pub fn is_held(&self, line: &Element) -> bool {
        line.linear().is_some_and(|linear| linear.binding(End::Start).is_some() || linear.binding(End::End).is_some())
    }
}

/// For the search: how far around a box one has to go, by the way that is taken.
pub fn offsets(way: Way, head: f64, side: f64) -> Offsets {
    let on = |one: Way| if one == way { head } else { side };
    Offsets { up: on(Way::Up), right: on(Way::Right), down: on(Way::Down), left: on(Way::Left) }
}
