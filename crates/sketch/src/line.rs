//! The points of the line that is selected: which of them are chosen, and how they are
//! dragged. From `linearElementEditor.ts` of Excalidraw 0.18 (MIT).

use std::rc::Rc;

use crate::drag::{in_steps, on_grid};
use crate::element::{Element, Name};
use crate::gesture::Keys;
use crate::hit::REACH;
use crate::math::{Point, pt};
use crate::shape;
use crate::state::Sketch;

/// How large points are on screen. They can be taken a little beside them, too.
pub const POINT: f64 = 10.0;

/// The line that is selected alone.
#[derive(Clone, Debug, PartialEq)]
pub struct LineEdit {
    pub id: Name,
    /// Its points are changed one by one, and nothing else.
    pub open: bool,
    pub chosen: Vec<usize>,
    /// The point under the pointer.
    pub over: Option<usize>,
    /// The middle of a piece under the pointer, where a new point can be made.
    pub over_middle: Option<Point>,
    /// The last point follows the pointer until it is put down.
    pub loose: bool,
}

impl LineEdit {
    pub fn new(id: Name) -> Self {
        Self { id, open: false, chosen: Vec::new(), over: None, over_middle: None, loose: false }
    }
}

/// What of a line the pointer has taken.
#[derive(Clone, Debug)]
pub struct Grip {
    pub id: Name,
    /// The point under it.
    pub point: Option<usize>,
    /// The end of the piece whose middle is under it.
    pub middle: Option<usize>,
    /// How far from the middle of the point it was taken.
    missed: Point,
    /// Chosen before that.
    before: Vec<usize>,
    pub dragging: bool,
}

impl Sketch {
    pub(crate) fn edited_line(&self) -> Option<&Rc<Element>> {
        self.scene.get(&self.line.as_ref()?.id)
    }

    /// The point of a line at a place. Those further to the end lie above.
    pub(crate) fn point_at(&self, line: &Element, p: Point) -> Option<usize> {
        let reach = (POINT + 1.0) / self.eye.zoom;
        self.scene.points_of(line).iter().rposition(|point| point.to(p) < reach)
    }

    /// Too short for a new point in its middle.
    fn is_short(&self, line: &Element, at: usize) -> bool {
        let least = if line.is_elbow() { POINT / 2.0 } else { POINT * 4.0 };
        self.scene.piece_length(line, at) * self.eye.zoom < least
    }

    /// The middles of the pieces at which one can take hold, with the end of the piece.
    pub(crate) fn middles(&self, line: &Element) -> Vec<(usize, Point)> {
        let count = line.points().map_or(0, |points| points.len());
        let open = self.line.as_ref().is_some_and(|edit| edit.open);
        if count < 2 || (count > 2 && !open && !line.is_elbow()) {
            return Vec::new();
        }
        let pieces = (0..count - 1).filter(|at| !self.is_short(line, *at));
        pieces.filter_map(|at| Some((at + 1, self.scene.piece_middle(line, at)?))).collect()
    }

    pub(crate) fn middle_at(&self, line: &Element, p: Point) -> Option<(usize, Point)> {
        if !line.is_elbow() && self.point_at(line, p).is_some() {
            return None;
        }
        let reach = (POINT + 1.0) / self.eye.zoom;
        self.middles(line).into_iter().find(|(_, middle)| middle.to(p) <= reach)
    }

    /// Looks what of the line is under the pointer. Returns whether something is.
    pub(crate) fn hover_line(&mut self, p: Point) -> bool {
        let Some(line) = self.edited_line().cloned() else { return false };
        let near = self.scene.is_at(&line, p, REACH + 2.0);
        let over = near.then(|| self.point_at(&line, p)).flatten();
        let last = line.points().map_or(0, |points| points.len()).saturating_sub(1);
        // Between the ends of an arrow with corners there are only pieces.
        let over = over.filter(|at| !line.is_elbow() || *at == 0 || *at == last);
        let middle = near.then(|| self.middle_at(&line, p)).flatten().map(|(_, middle)| middle);
        let Some(edit) = &mut self.line else { return false };
        (edit.over, edit.over_middle) = (over, middle);
        over.is_some() || middle.is_some()
    }

    /// The pointer was pressed on the canvas while a line is selected. Returns whether it has
    /// taken something of it, or put a new point down.
    pub(crate) fn grip_line(&mut self, p: Point, keys: Keys) -> (Option<Grip>, bool) {
        let Some(line) = self.edited_line().cloned() else { return (None, false) };
        let Some(edit) = self.line.clone() else { return (None, false) };
        let count = line.points().map_or(0, |points| points.len());
        let middle = self.middle_at(&line, p).map(|(at, _)| at);
        if middle.is_none() && keys.alt && edit.open {
            // The point that followed the pointer stays, or a new one is made here.
            if !edit.loose {
                let at = self.scene.local(&line, on_grid(p, self.grid_for(keys)));
                self.scene.add_point(&line.id, count, at);
            }
            let last = self.scene.get(&line.id).and_then(|line| line.points()).map_or(0, |points| points.len() - 1);
            if let Some(edit) = &mut self.line {
                (edit.loose, edit.chosen) = (false, vec![last]);
            }
            self.hold_line_again(&line.id, keys, &[last]);
            return (None, true);
        }
        let point = self.point_at(&line, p);
        let chosen = match point {
            Some(at) if keys.shift || edit.chosen.contains(&at) => {
                let mut chosen = edit.chosen.clone();
                if !chosen.contains(&at) {
                    chosen.push(at);
                }
                chosen.sort_unstable();
                chosen
            }
            Some(at) => vec![at],
            None if keys.shift => edit.chosen.clone(),
            None => Vec::new(),
        };
        if let Some(edit) = &mut self.line {
            edit.chosen = chosen;
        }
        if point.is_none() && middle.is_none() {
            return (None, false);
        }
        let missed = point.map_or(pt(0.0, 0.0), |at| p - self.scene.points_of(&line)[at]);
        (Some(Grip { id: line.id.clone(), point, middle, missed, before: edit.chosen, dragging: false }), false)
    }

    /// Drags a point, or makes one out of the middle of a piece.
    pub(crate) fn drag_grip(&mut self, grip: &mut Grip, from: Point, p: Point, keys: Keys) -> bool {
        let Some(line) = self.scene.get(&grip.id).cloned() else { return false };
        let grid = self.grid_for(keys);
        if let Some(at) = grip.middle.filter(|_| line.is_elbow()) {
            if let Some((index, middle)) = self.scene.move_piece(&grip.id, at, on_grid(p, grid)) {
                grip.middle = Some(index);
                if let Some(edit) = &mut self.line {
                    edit.over_middle = Some(middle);
                }
            }
            grip.dragging = true;
            return true;
        }
        if let Some(at) = grip.middle.filter(|_| grip.point.is_none()) {
            let open = self.line.as_ref().is_some_and(|line| line.open);
            if !open && from.to(p) < DRAG / self.eye.zoom {
                return false;
            }
            let place = self.scene.local(&line, on_grid(p, grid));
            self.scene.add_point(&grip.id, at, place);
            (grip.point, grip.dragging) = (Some(at), true);
            if let Some(edit) = &mut self.line {
                (edit.chosen, edit.over_middle, edit.over) = (vec![at], None, Some(at));
            }
            return true;
        }
        let Some(point) = grip.point else { return false };
        let Some(points) = line.points() else { return false };
        let last = points.len() - 1;
        let mut chosen = self.line.as_ref().map(|line| line.chosen.clone()).unwrap_or_default();
        let mut point = point;
        if line.is_elbow() {
            if point != 0 && point != last && !grip.dragging {
                return false;
            }
            // It gets other points between its ends while it is dragged.
            point = if point == 0 { 0 } else { last };
            chosen = vec![point];
        }
        let place = if keys.shift && chosen.len() == 1 && points.len() > 1 {
            let other = if point == 0 { 1 } else { point - 1 };
            let from = self.scene.points_of(&line)[other];
            let to = if line.is_elbow() { p } else { in_steps(from, on_grid(p, grid)) };
            self.scene.local(&line, to)
        } else {
            self.scene.local(&line, on_grid(p - grip.missed, grid))
        };
        let by = place - points[point];
        let moved: Vec<(usize, Point)> =
            chosen.iter().filter(|at| **at <= last).map(|at| (*at, points[*at] + by)).collect();
        self.scene.move_points(&grip.id, &moved, true);
        self.scene.follow_container(&grip.id, true, false);
        grip.dragging = true;
        grip.point = Some(point);
        if let Some(edit) = &mut self.line {
            edit.chosen = chosen;
        }
        self.suggest_for(&grip.id, &moved, last);
        true
    }

    /// Shows what the ends of a line would hold on to.
    fn suggest_for(&mut self, id: &Name, moved: &[(usize, Point)], last: usize) {
        self.suggested.clear();
        let Some(line) = self.scene.get(id).filter(|line| line.is_arrow()).cloned() else { return };
        let places = self.scene.points_of(&line);
        for (at, _) in moved.iter().filter(|(at, _)| *at == 0 || *at == last) {
            let place = if *at == 0 { places.first() } else { places.last() };
            let Some(place) = place else { continue };
            self.suggested.extend(self.scene.holder_at(*place, Some(self.eye.zoom), line.is_elbow()));
        }
    }

    /// The pointer let go of a point.
    pub(crate) fn drop_grip(&mut self, grip: &Grip, keys: Keys) {
        let chosen = self.line.as_ref().map(|line| line.chosen.clone()).unwrap_or_default();
        if grip.dragging {
            let Some(line) = self.scene.get(&grip.id).cloned() else { return };
            let points = line.points().map(|points| points.to_vec()).unwrap_or_default();
            let last = points.len().saturating_sub(1);
            // An end that comes close to the other one closes the line.
            let end = chosen.iter().find(|at| **at == 0 || **at == last).copied();
            if let Some(at) = end.filter(|_| !line.is_elbow() && shape::is_loop(&points, self.eye.zoom)) {
                let other = if at == 0 { points[last] } else { points[0] };
                self.scene.move_points(&grip.id, &[(at, other)], false);
            }
            if line.is_elbow() {
                self.scene.renew_elbow(&grip.id);
            }
            self.hold_line_again(&grip.id, keys, &chosen);
            self.let_line_out(&grip.id);
        }
        let Some(edit) = &mut self.line else { return };
        if !edit.open {
            edit.chosen.clear();
        } else if !grip.dragging
            && let Some(point) = grip.point
        {
            if !keys.shift {
                edit.chosen = vec![point];
            } else if grip.before.contains(&point) {
                edit.chosen.retain(|at| *at != point);
            }
        }
    }

    /// The ends of an arrow hold on to what is there, unless Ctrl is held.
    pub(crate) fn hold_line_again(&mut self, id: &Name, keys: Keys, dragged: &[usize]) {
        let zoom = Some(self.eye.zoom);
        if self.scene.get(id).is_some_and(|line| line.is_arrow()) {
            self.scene.hold_again(std::slice::from_ref(id), !keys.command, Some(dragged), zoom);
        }
    }

    /// A line whose points were dragged out of its frame doesn't belong to it any more.
    fn let_line_out(&mut self, id: &Name) {
        let Some(line) = self.scene.get(id).cloned() else { return };
        if self.scene.frame_of(&line).is_some_and(|frame| !self.scene.overlaps_frame(&line, frame)) {
            self.scene.change(id, |line| line.groups.clear());
            self.scene.take_from_frame(std::slice::from_ref(id));
        }
    }

    /// While Alt is held the line goes on to where the pointer is.
    pub(crate) fn extend_line(&mut self, p: Point, keys: Keys) {
        let Some(edit) = self.line.clone().filter(|line| line.open) else { return };
        let Some(line) = self.scene.get(&edit.id).cloned() else { return };
        let Some(points) = line.points() else { return };
        let last = points.len() - 1;
        if !keys.alt {
            if edit.loose {
                self.scene.delete_points(&edit.id, &[last]);
            }
        } else {
            let from = if edit.loose { last.checked_sub(1) } else { Some(last) };
            let grid = self.grid_for(keys);
            let to = match from.filter(|_| keys.shift) {
                Some(from) => in_steps(self.scene.points_of(&line)[from], on_grid(p, grid)),
                None => on_grid(p, grid),
            };
            let place = self.scene.local(&line, to);
            if edit.loose {
                self.scene.move_points(&edit.id, &[(last, place)], false);
            } else {
                self.scene.add_point(&edit.id, last + 1, place);
            }
        }
        if let Some(line) = &mut self.line {
            line.loose = keys.alt;
        }
    }

    /// Chooses the points in a box.
    pub(crate) fn box_points(&mut self, around: &crate::math::Bounds, keys: Keys) {
        let Some(line) = self.edited_line().cloned() else { return };
        let places = self.scene.points_of(&line);
        let Some(edit) = &mut self.line else { return };
        let before = std::mem::take(&mut edit.chosen);
        let last = places.len().saturating_sub(1);
        edit.chosen = (0..places.len())
            .filter(|at| around.has(places[*at]) || (keys.shift && before.contains(at)))
            .filter(|at| !line.is_elbow() || *at == 0 || *at == last)
            .collect();
    }

    /// Starts or ends changing the points of a line one by one.
    pub(crate) fn open_line(&mut self, open: bool) {
        let Some(edit) = self.line.clone() else { return };
        if edit.loose
            && let Some(points) = self.scene.get(&edit.id).and_then(|line| line.points())
        {
            let last = points.len() - 1;
            self.scene.delete_points(&edit.id, &[last]);
        }
        self.line = Some(LineEdit { open, ..LineEdit::new(edit.id.clone()) });
        if self.scene.get(&edit.id).is_some_and(|line| line.is_nothing()) {
            self.scene.change(&edit.id, |line| line.deleted = true);
            self.pick_nothing();
        }
    }
}

/// How far something is dragged before it counts, on screen.
pub const DRAG: f64 = 10.0;
