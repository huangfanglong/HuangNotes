//! The pointer is let go, and what it did is finished.

use std::collections::HashSet;
use std::rc::Rc;

use super::{Does, Gesture, Keys, Pointer, add_ink, has_fill};
use crate::element::{Element, Kind, Name};
use crate::frames::Doing;
use crate::line::LineEdit;
use crate::math::{Point, pt};
use crate::shape;
use crate::state::Sketch;
use crate::tool::Tool;

impl Sketch {
    /// The pointer is let go.
    pub(crate) fn release(&mut self, p: Point, keys: Keys, pointer: Pointer) {
        let Some(mut gesture) = self.gesture.take() else { return };
        gesture.now = p;
        let doing = Doing { drawn: gesture.drawn(), resizing: gesture.resizing, dragging: false, zoom: self.eye.zoom };
        self.frames.released(&mut self.scene, &self.picked, &doing);
        self.guides.clear();
        let suggested = std::mem::take(&mut self.suggested);
        let target = self.target.take();
        match &gesture.does {
            Does::Nothing | Does::Laser => {}
            Does::More => {
                self.look_after_frames();
                return;
            }
            Does::Pan { .. } => {
                if self.readonly && !gesture.moved {
                    self.pick_nothing();
                }
                return;
            }
            Does::Erase { .. } => self.erase(),
            Does::Grip(grip) => {
                self.drop_grip(grip, keys);
                if !gesture.moved {
                    self.click(&gesture, p, keys);
                }
            }
            Does::Resize { .. } | Does::Crop { .. } => {
                if gesture.moved {
                    self.after_resize(keys);
                }
            }
            Does::Draw(id) => {
                let id = id.clone();
                self.finish_drawn(&id, &gesture);
            }
            Does::Line { id, holder } => {
                let (id, holder) = (id.clone(), holder.clone());
                if !gesture.moved {
                    // From now on every click makes a point.
                    let line = self.scene.get(&id).cloned();
                    if let Some(line) = line {
                        self.draw_line_to(&line, p);
                    }
                    self.multi = Some(id);
                    self.suggested = suggested;
                    self.multi_holder = holder;
                    self.look_after_frames();
                    return;
                }
                self.end_line(&id, holder.as_ref(), p, keys);
            }
            Does::Ink(id) => {
                let id = id.clone();
                self.finish_ink(&id, p, pointer);
            }
            Does::Pick => {
                if gesture.moved {
                    self.drop_picked(&gesture, target.as_ref(), keys);
                } else {
                    self.click(&gesture, p, keys);
                }
            }
            Does::Box => {}
        }
        self.settle();
    }

    /// A click selects one thing out of several, or more with Shift.
    pub(super) fn click(&mut self, gesture: &Gesture, p: Point, keys: Keys) {
        let hit = gesture.hit.as_ref().and_then(|id| self.scene.get(id)).cloned();
        let open = self.line.as_ref().is_some_and(|line| line.open);
        let gripped = matches!(gesture.does, Does::Grip(_));
        if open && !gripped && hit.as_ref().map(|one| &one.id) != self.line.as_ref().map(|line| &line.id) {
            self.open_line(false);
            return;
        }
        let Some(hit) = hit else {
            if gesture.in_box {
                // Between several selected elements.
                self.pick_nothing();
            }
            return;
        };
        if !gesture.added && !open && !gripped {
            if keys.shift {
                self.shift_click(&hit);
            } else {
                self.pick([hit.id.clone()]);
            }
        }
        // Only the box of what was selected before was touched.
        let only_box = !gesture.added
            && !gripped
            && !hit.is_elbow()
            && !self.scene.is_at(&hit, p, self.reach())
            && !self.scene.on_label(&hit, p)
            && !hit.is_frame()
            && self.scene.bounds(&hit).has(p);
        if only_box && !keys.shift {
            self.pick_nothing();
        }
    }

    pub(super) fn shift_click(&mut self, hit: &Rc<Element>) {
        if self.picked.contains(&hit.id) {
            let mut next = self.picked.clone();
            if self.group_picked(hit).is_some() {
                for one in hit.groups.iter().flat_map(|group| self.scene.group(group)) {
                    next.remove(&one.id);
                }
            } else {
                next.remove(&hit.id);
            }
            self.pick(next);
        } else if let Some(frame) = hit.frame.as_ref().filter(|frame| self.picked.contains(*frame)) {
            let mut next = self.picked.clone();
            next.remove(frame);
            let grouped = self.scene.get(frame).map(|frame| frame.groups.clone()).unwrap_or_default();
            for one in grouped.iter().flat_map(|group| self.scene.group(group)) {
                next.remove(&one.id);
            }
            next.insert(hit.id.clone());
            self.pick(next);
        } else {
            let mut next = self.picked.clone();
            next.insert(hit.id.clone());
            self.pick(next);
        }
    }

    /// Elements were dropped: they belong to the frame that they are in now.
    pub(super) fn drop_picked(&mut self, gesture: &Gesture, target: Option<&Name>, keys: Keys) {
        if gesture.command || !gesture.dragging {
            return;
        }
        for bound in
            gesture.hit.as_ref().and_then(|id| self.scene.get(id)).map(|one| one.bound.clone()).unwrap_or_default()
        {
            if self.scene.get(&bound.id).is_some_and(|one| one.is_elbow()) {
                self.scene.renew_elbow(&bound.id);
            }
        }
        self.update_frames(target);
        let lines: Vec<Name> = self.chosen().iter().filter(|one| one.is_linear()).map(|one| one.id.clone()).collect();
        self.scene.hold_again(&lines, !keys.command, None, Some(self.eye.zoom));
    }

    /// What is selected belongs to `target` from now on, or to no frame if it isn't in its own.
    pub(crate) fn update_frames(&mut self, target: Option<&Name>) {
        let chosen = self.chosen();
        let mut out = Vec::new();
        if let Some(frame) = target.and_then(|id| self.scene.get(id)).cloned() {
            let ids: Vec<Name> =
                chosen.iter().filter(|one| one.frame.as_ref() != Some(&frame.id)).map(|one| one.id.clone()).collect();
            let ids = self.scene.eligible(&ids, &frame);
            self.leave_inner_group(&ids);
            self.scene.put_in_frame(&ids, &frame.id, &self.picked);
        }
        for one in self.chosen() {
            let Some(frame) = self.scene.frame_of(&one).cloned() else { continue };
            if one.is_frame() || self.picked.contains(&frame.id) {
                continue;
            }
            // A group stays as long as any of it is in the frame.
            let members: Vec<Rc<Element>> = match one.groups.last() {
                Some(group) => self.scene.group(group),
                None => vec![one.clone()],
            };
            if !members.iter().any(|one| self.scene.overlaps_frame(one, &frame)) {
                out.push(one.id.clone());
            }
        }
        if target.is_none() {
            self.leave_inner_group(&out);
        }
        self.scene.take_from_frame(&out);
    }

    /// Elements that were dragged out of the group that is open aren't in it any more, if
    /// they come into another frame.
    pub(super) fn leave_inner_group(&mut self, ids: &[Name]) {
        let Some(inner) = self.inner.clone().filter(|_| !ids.is_empty()) else { return };
        for id in ids {
            self.scene.change(id, |one| {
                if let Some(at) = one.groups.iter().position(|group| *group == inner) {
                    one.groups.truncate(at);
                }
            });
        }
        // Nobody is a group alone.
        let sizes = self.group_sizes();
        let alone: Vec<Name> = self
            .scene
            .live()
            .filter(|one| one.groups.last().is_some_and(|group| sizes.get(group).copied().unwrap_or(0) < 2))
            .map(|one| one.id.clone())
            .collect();
        for id in alone {
            self.scene.change(&id, |one| one.groups.clear());
        }
        self.inner = None;
    }

    pub(super) fn after_resize(&mut self, keys: Keys) {
        let chosen = self.chosen();
        self.update_frames(None);
        for frame in chosen.iter().filter(|one| one.is_frame()) {
            let Some(frame) = self.scene.get(&frame.id).cloned() else { continue };
            let inside = self.scene.in_resized_frame(&frame);
            let gone: Vec<Name> = self
                .scene
                .children_of(&frame.id)
                .iter()
                .filter(|one| one.container().is_none() && !inside.contains(&one.id))
                .map(|one| one.id.clone())
                .collect();
            self.scene.take_from_frame(&gone);
            self.scene.put_in_frame(&inside, &frame.id, &HashSet::new());
        }
        let nothing: Vec<Name> = chosen
            .iter()
            .filter_map(|one| self.scene.get(&one.id))
            .filter(|one| one.is_nothing())
            .map(|one| one.id.clone())
            .collect();
        for id in nothing {
            self.scene.change(&id, |one| one.deleted = true);
        }
        let lines: Vec<Name> = self.chosen().iter().filter(|one| one.is_linear()).map(|one| one.id.clone()).collect();
        self.scene.hold_again(&lines, !keys.command, None, Some(self.eye.zoom));
    }

    /// A shape, frame, text or picture was drawn.
    pub(super) fn finish_drawn(&mut self, id: &Name, gesture: &Gesture) {
        let Some(one) = self.scene.get(id).cloned() else { return };
        if one.is_text() {
            self.write_drawn(id);
            return;
        }
        if one.is_image() {
            self.finish_picture(id, gesture.moved);
        } else if one.is_nothing() || one.width == 0.0 || one.height == 0.0 {
            // Only a click. A frame may have found something to fit around by that already.
            self.scene.change(id, |one| one.deleted = true);
            return;
        } else if one.is_frame() {
            let inside = self.scene.in_new_frame(&one);
            self.scene.put_in_frame(&inside, id, &self.picked);
        }
        if !self.stay || one.is_image() {
            self.tool = Tool::Select;
            self.pick([id.clone()]);
        }
    }

    /// A new line gets no more points.
    pub(super) fn end_line(&mut self, id: &Name, holder: Option<&Name>, p: Point, keys: Keys) {
        let arrow = self.scene.get(id).is_some_and(|line| line.is_arrow());
        if arrow && !keys.command {
            self.scene.bind_new(id, holder, p, self.eye.zoom);
            for holder in [holder.cloned()].into_iter().flatten() {
                self.scene.follow(&holder, &HashSet::new(), None);
            }
        }
        if !self.stay {
            self.tool = Tool::Select;
            self.pick([id.clone()]);
            self.line = Some(LineEdit::new(id.clone()));
        }
    }

    /// Ends a line that is made by clicks. `whole` keeps the point that follows the pointer.
    pub(crate) fn finish_line(&mut self, whole: bool, keys: Keys) {
        let Some(id) = self.multi.take() else { return };
        self.suggested.clear();
        let holder = self.multi_holder.take();
        let Some(line) = self.scene.get(&id).cloned() else { return };
        let mut points = line.points().map(|points| points.to_vec()).unwrap_or_default();
        if !whole {
            points.pop();
        }
        if points.len() < 2 || points.iter().all(|p| p.same(points[0])) {
            self.scene.change(&id, |line| line.deleted = true);
            if !self.stay {
                self.tool = Tool::Select;
            }
            return self.settle();
        }
        let closed = !line.is_arrow() && shape::is_loop(&points, self.eye.zoom);
        if closed && let Some(last) = points.last_mut() {
            *last = pt(0.0, 0.0);
        }
        if !line.is_elbow() {
            self.scene.change(&id, |line| line.set_points(points.into()));
        }
        let end = self.scene.get(&id).map(|line| self.scene.end_of(line, crate::bind::End::End));
        self.end_line(
            &id,
            holder.as_ref(),
            end.unwrap_or(line.at()),
            if closed { Keys { command: true, ..keys } } else { keys },
        );
        self.settle();
    }

    pub(super) fn finish_ink(&mut self, id: &Name, p: Point, pointer: Pointer) {
        self.scene.change(id, |one| {
            add_ink(one, p, pointer);
            let Kind::Freedraw(stroke) = &mut one.kind else { return };
            let mut points = stroke.points.to_vec();
            if points.len() < 2 || points.iter().all(|p| *p == points[0]) {
                // A dot, which has to have some size.
                points = vec![pt(0.0, 0.0), pt(0.0001, 0.0001)];
            } else if shape::is_loop(&points, 1.0) && has_fill(&one.background) {
                let last = points.len() - 1;
                points[last] = points[0];
            }
            one.set_points(points.into());
        });
        // Drawing goes on until another tool is chosen.
    }
}
