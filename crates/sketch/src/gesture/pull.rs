//! The pointer moves while it is pressed.

use std::collections::HashSet;
use std::rc::Rc;

use super::{Does, Gesture, Keys, Pointer, add_ink};
use crate::drag::{in_steps, on_grid};
use crate::element::{Element, Name};
use crate::handle::Handle;
use crate::line::DRAG;
use crate::math::{Bounds, Point, pt};
use crate::resize::Way;
use crate::scene::Scene;
use crate::select::Among;
use crate::state::Sketch;

impl Sketch {
    /// The pointer moves while it is pressed, or a key is pressed or let go meanwhile.
    pub(crate) fn pull(&mut self, p: Point, keys: Keys, pointer: Pointer) {
        let Some(mut gesture) = self.gesture.take() else { return };
        gesture.now = p;
        self.pull_gesture(&mut gesture, p, keys, pointer);
        self.gesture = Some(gesture);
        self.look_after_frames();
    }

    pub(super) fn pull_gesture(&mut self, gesture: &mut Gesture, p: Point, keys: Keys, pointer: Pointer) {
        let grid = on_grid(p, self.grid_for(keys));
        let from = gesture.from;
        match &mut gesture.does {
            Does::Nothing | Does::Laser => {}
            // The next point goes with the pointer until it is let go.
            Does::More => {
                if let Some(id) = self.multi.clone() {
                    self.hover_new_line(&id, p, keys);
                }
            }
            Does::Pan { scroll } => {
                // The place that was taken stays under the pointer.
                let by = p + self.eye.scroll - from - *scroll;
                self.eye.scroll = *scroll + by;
                gesture.moved |= by != pt(0.0, 0.0);
            }
            Does::Erase { last } => {
                let (start, reach) = (*last, self.reach());
                *last = p;
                let steps = (start.to(p) / reach).ceil().max(1.0) as usize;
                (1..=steps).for_each(|step| self.erase_at(start + (p - start) * (step as f64 / steps as f64), keys));
            }
            Does::Grip(grip) => {
                if self.drag_grip(grip, from, p, keys) {
                    gesture.moved = true;
                }
            }
            Does::Resize { handle, missed, center } => {
                let (handle, missed, center) = (*handle, *missed, *center);
                gesture.moved = true;
                gesture.resizing = handle != Handle::Turn;
                self.pull_handle(&gesture.origin, handle, missed, center, p, keys);
            }
            Does::Crop { handle, missed } => {
                gesture.moved = true;
                let place = on_grid(p - *missed, self.grid_for(keys));
                self.pull_crop(&gesture.origin, *handle, place, keys);
            }
            Does::Draw(id) => {
                let id = id.clone();
                gesture.moved = true;
                let Some(one) = self.scene.get(&id).cloned() else { return };
                let ratio = self.picture_ratio(&one);
                // Pictures keep their sides, everything else only with Shift.
                let way = Way { ratio: keys.shift != one.is_image(), center: keys.alt };
                let snapped = self.snap_new(&one, from, grid, keys);
                self.scene.draw_to(&id, from, snapped, way, ratio, self.eye.zoom);
            }
            Does::Line { id, holder } => {
                if !gesture.moved && from.to(p) < DRAG {
                    return;
                }
                gesture.moved = true;
                let (id, holder) = (id.clone(), holder.clone());
                let Some(line) = self.scene.get(&id).cloned() else { return };
                let to = if keys.shift && !line.is_elbow() { in_steps(line.at(), p) } else { grid };
                self.draw_line_to(&line, to);
                if line.is_arrow() && !keys.command {
                    let found = self.scene.holder_at(p, Some(self.eye.zoom), line.is_elbow());
                    self.suggested = found.into_iter().filter(|found| holder.as_ref() != Some(found)).collect();
                } else {
                    self.suggested.clear();
                }
            }
            Does::Ink(id) => {
                let id = id.clone();
                gesture.moved = true;
                self.scene.change(&id, |one| add_ink(one, p, pointer));
            }
            Does::Pick => {
                if gesture.on_picked || gesture.in_box {
                    self.drag_picked(gesture, p, keys);
                } else {
                    gesture.does = Does::Box;
                    self.pull_box(gesture, keys);
                }
            }
            Does::Box => self.pull_box(gesture, keys),
        }
    }

    /// The end of a new line follows the pointer.
    pub(super) fn draw_line_to(&mut self, line: &Element, to: Point) {
        let count = line.points().map_or(0, |points| points.len());
        let by = to - line.at();
        if count < 2 {
            self.scene.add_point(&line.id, 1, by);
            if line.is_elbow() {
                self.scene.move_points(&line.id, &[(1, by)], true);
            }
        } else if line.is_elbow() {
            self.scene.move_points(&line.id, &[(count - 1, by)], true);
        } else {
            let mut points = line.points().map(|points| points.to_vec()).unwrap_or_default();
            points[count - 1] = by;
            self.scene.change(&line.id, |line| line.set_points(points.into()));
        }
    }

    pub(super) fn pull_handle(
        &mut self,
        origin: &Scene,
        handle: Handle,
        missed: Point,
        center: Point,
        p: Point,
        keys: Keys,
    ) {
        let chosen = self.chosen();
        let ids: Vec<Name> = chosen.iter().map(|one| one.id.clone()).collect();
        if handle == Handle::Turn {
            match &ids[..] {
                [one] => self.scene.turn(one, p, keys.shift),
                _ => self.scene.turn_all(origin, &ids, center, p, keys.shift),
            }
        } else {
            let place = on_grid(p - missed, self.grid_for(keys));
            let place = self.snap_size(origin, &chosen, handle, place, keys);
            let ratio = keys.shift != chosen.iter().any(|one| one.is_image());
            let way = Way { ratio, center: keys.alt };
            match &ids[..] {
                [one] => self.scene.resize(origin, one, handle, place, way),
                _ => self.scene.resize_all(origin, &ids, handle, place, way),
            }
        }
        self.suggested = self.scene.held_by(&self.chosen(), self.eye.zoom);
    }

    pub(super) fn drag_picked(&mut self, gesture: &mut Gesture, p: Point, keys: Keys) {
        let chosen = self.chosen();
        if chosen.iter().all(|one| one.locked) {
            return;
        }
        gesture.moved = true;
        let has_frame = chosen.iter().any(|one| one.is_frame());
        self.target =
            if has_frame { None } else { self.scene.frame_at(p).filter(|frame| !self.picked.contains(frame)) };
        if gesture.command {
            return;
        }
        let mut by = p - gesture.from;
        if keys.shift {
            if by.x.abs() < by.y.abs() {
                by.x = 0.0;
            } else {
                by.y = 0.0;
            }
        }
        if let Some(id) = self.cropping.clone().filter(|id| gesture.hit.as_ref() == Some(id)) {
            self.pull_picture(&gesture.origin, &id, by);
            return;
        }
        if keys.alt && !gesture.doubled {
            // The copies go with the pointer, and what they are made of stays as it was.
            gesture.doubled = true;
            self.scene = gesture.origin.copy();
            self.double_picked(pt(0.0, 0.0), true);
            gesture.origin = self.scene.copy();
        }
        let ids = self.chosen_ids();
        let snap = self.snap_dragged(&gesture.origin, &ids, by, keys);
        self.scene.drag(&gesture.origin, &ids, by, snap, self.grid_for(keys));
        gesture.dragging = true;
        let chosen = self.chosen();
        self.suggested = match &chosen[..] {
            [one] if one.is_elbow() => Vec::new(),
            _ => self.scene.held_by(&chosen, self.eye.zoom),
        };
    }

    pub(super) fn pull_box(&mut self, gesture: &mut Gesture, keys: Keys) {
        let around = Bounds::of([gesture.from, gesture.now]);
        if self.line.as_ref().is_some_and(|line| line.open) {
            self.box_points(&around, keys);
            return;
        }
        let within = self.scene.within(&around, true);
        let mut next: HashSet<Name> = if keys.shift { self.picked.clone() } else { HashSet::new() };
        next.extend(within.iter().map(|one| one.id.clone()));
        if let Some(hit) = &gesture.hit {
            if within.is_empty() {
                next.insert(hit.clone());
            } else if !within.iter().any(|one| one.id == *hit) {
                next.remove(hit);
            }
        }
        if !keys.shift {
            self.inner = None;
        }
        self.pick(next);
    }

    /// Everything at a place is about to be erased, or not any more while Alt is held.
    pub(super) fn erase_at(&mut self, p: Point, keys: Keys) {
        let mut touched: Vec<Rc<Element>> = Vec::new();
        for one in self.all_at(p, Among::default()) {
            match one.groups.last() {
                Some(group) => touched.extend(self.scene.group(group)),
                None => touched.push(one),
            }
        }
        for one in touched {
            let label = self.scene.label_of(&one).map(|label| label.id.clone());
            for id in [Some(one.id.clone()), label].into_iter().flatten() {
                if keys.alt {
                    self.erased.remove(&id);
                } else {
                    self.erased.insert(id);
                }
            }
        }
    }
}
