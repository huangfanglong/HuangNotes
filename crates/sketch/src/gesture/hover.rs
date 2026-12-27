//! The pointer moves without being pressed, and what a gesture leaves aside: taking it back,
//! and double clicks.

use std::collections::HashSet;

use rune::Cursor;

use super::{Keys, Pointer};
use crate::drag::{in_steps, on_grid};
use crate::element::{Element, Name};
use crate::math::{Point, pt};
use crate::select::Among;
use crate::shape;
use crate::state::Sketch;
use crate::tool::Tool;

impl Sketch {
    /// The pointer moves without being pressed. Returns what it looks like there.
    pub(crate) fn hover(&mut self, p: Point, keys: Keys, pointer: Pointer) -> Cursor {
        if self.tool == Tool::Hand || self.readonly {
            return Cursor::Grab;
        }
        if let Some(id) = self.multi.clone() {
            return self.hover_new_line(&id, p, keys);
        }
        self.extend_line(p, keys);
        self.guides.clear();
        match self.tool {
            Tool::Select => {}
            Tool::Text => {
                let hit = self.hit(p, Among { labels: true, locked: false });
                return if hit.is_some_and(|one| one.is_text()) { Cursor::Text } else { Cursor::Crosshair };
            }
            Tool::Arrow => {
                self.suggested = if keys.command { None } else { self.scene.holder_at(p, Some(self.eye.zoom), false) }
                    .into_iter()
                    .collect();
                return Cursor::Crosshair;
            }
            Tool::Eraser => return Cursor::Crosshair,
            Tool::Rectangle | Tool::Diamond | Tool::Ellipse | Tool::Frame | Tool::Image => {
                self.snap_pointer(p, keys);
                return Cursor::Crosshair;
            }
            _ => return Cursor::Crosshair,
        }
        if self.hover_line(p) {
            return Cursor::Pointer;
        }
        if let Some(handle) = self.held().and_then(|held| held.at(p, self.eye.zoom, pointer.size())) {
            return handle.cursor(self.single().map(|one| &**one));
        }
        if keys.command {
            return Cursor::Default;
        }
        let hit = self.hit(p, Among::default());
        let fixed = |one: &Element| one.is_elbow() && self.scene.is_held(one);
        match hit {
            Some(one) if !fixed(&one) => Cursor::Move,
            None if self.in_common_box(p) => Cursor::Move,
            _ => Cursor::Default,
        }
    }

    pub(super) fn hover_new_line(&mut self, id: &Name, p: Point, keys: Keys) -> Cursor {
        let Some(line) = self.scene.get(id).cloned() else { return Cursor::Crosshair };
        let points = line.points().map(|points| points.to_vec()).unwrap_or_default();
        let grid = on_grid(p, self.grid_for(keys).filter(|_| !line.is_elbow()));
        let before = points.len().checked_sub(2).map_or(pt(0.0, 0.0), |at| points[at]);
        let to = if keys.shift && !line.is_elbow() { in_steps(line.at() + before, grid) } else { grid };
        self.draw_line_to(&line, to);
        if line.is_arrow() && !keys.command {
            self.suggested = self.scene.holder_at(p, Some(self.eye.zoom), line.is_elbow()).into_iter().collect();
        }
        let near = points.len() > 2 && (line.at() + before).to(p) < shape::CLOSE;
        let closes = !line.is_arrow() && shape::is_loop(&points, self.eye.zoom);
        if near || closes { Cursor::Pointer } else { Cursor::Crosshair }
    }

    /// Everything goes back to what it was when the pointer was pressed.
    pub(crate) fn cancel(&mut self) {
        let Some(gesture) = self.gesture.take() else { return };
        self.suggested.clear();
        self.guides.clear();
        self.target = None;
        self.erased.clear();
        if gesture.is_panning() {
            return;
        }
        self.scene = gesture.origin;
        let there: HashSet<Name> = self.picked.iter().filter(|id| self.scene.get(id).is_some()).cloned().collect();
        self.pick(there);
        self.look_after_frames();
    }

    /// Two quick clicks at a place.
    pub(crate) fn double_click(&mut self, p: Point, keys: Keys) {
        if self.multi.is_some() {
            return self.finish_line(false, keys);
        }
        if self.tool != Tool::Select || self.readonly {
            return;
        }
        let single = self.single().cloned();
        if let Some(line) = single.as_ref().filter(|one| one.is_linear()) {
            if keys.command && !line.is_elbow() {
                return self.open_line(true);
            }
            let fixed = line.linear().and_then(|linear| linear.elbow.as_ref()?.fixed.as_ref());
            if let Some((at, _)) = self.middle_at(line, p).filter(|_| line.is_elbow())
                && fixed.is_some_and(|fixed| fixed.iter().any(|segment| segment.index == at))
            {
                self.scene.free_piece(&line.id, at);
                return self.settle();
            }
        }
        if let Some(picture) = single.as_ref().filter(|one| one.is_image() && !one.locked) {
            self.cropping = Some(picture.id.clone());
            return;
        }
        let hit = self.hit(p, Among::default());
        if let Some(hit) = &hit
            && let Some(group) = hit.groups.iter().find(|group| self.groups.contains(*group)).cloned()
        {
            self.inner = Some(group);
            self.pick([hit.id.clone()]);
            return;
        }
        if !keys.command {
            self.write_at(p, keys);
        }
    }
}
