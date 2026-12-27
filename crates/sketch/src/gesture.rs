//! What the pointer does on the canvas from when it is pressed until it is let go. This is
//! the part of Excalidraw's `App.tsx` (0.18, MIT) that handles pointers, taken apart by
//! what is being done.

mod hover;
mod pull;
mod release;

use std::collections::HashSet;
use std::rc::Rc;

use crate::drag::on_grid;
use crate::element::{Elbow, Element, Freedraw, Kind, Linear, Name};
use crate::frames::{PLAIN_COLOUR, PLAIN_WIDTH};
use crate::handle::{self, Handle};
use crate::line::Grip;
use crate::math::{Bounds, Point, pt};
use crate::scene::Scene;
use crate::select::Among;
use crate::shape;
use crate::state::Sketch;
use crate::tool::{ArrowKind, Tool};

/// Held on the keyboard meanwhile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub shift: bool,
    /// Ctrl, or the key with the four leaves on a Mac.
    pub command: bool,
    pub alt: bool,
}

/// What presses. A pen knows how hard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pointer {
    #[default]
    Mouse,
    Pen(f64),
    Touch,
}

impl Pointer {
    /// How large the handles are for it.
    fn size(self) -> f64 {
        match self {
            Self::Mouse => handle::SIZE,
            Self::Pen(_) => 16.0,
            Self::Touch => 28.0,
        }
    }
}

pub(crate) enum Does {
    /// Selects, or moves what is selected.
    Pick,
    /// Draws a box around what is to be selected.
    Box,
    Grip(Grip),
    Resize {
        handle: Handle,
        missed: Point,
        center: Point,
    },
    Crop {
        handle: Handle,
        missed: Point,
    },
    /// A shape, a frame, a text or a picture that is being drawn.
    Draw(Name),
    Line {
        id: Name,
        holder: Option<Name>,
    },
    /// Another point of a line that is made by clicks.
    More,
    Ink(Name),
    Erase {
        last: Point,
    },
    Laser,
    /// Moves the view, from where it was.
    Pan {
        scroll: Point,
    },
    Nothing,
}

pub(crate) struct Gesture {
    pub does: Does,
    /// Where it began and where it is, in the sketch.
    from: Point,
    now: Point,
    /// The sketch when it began.
    origin: Scene,
    /// Something was dragged, so it isn't a click.
    moved: bool,
    hit: Option<Name>,
    /// Something that is selected was under the pointer, or the box around several was.
    on_picked: bool,
    in_box: bool,
    /// It was selected by this press.
    added: bool,
    /// Ctrl was held, by which nothing is moved.
    command: bool,
    doubled: bool,
    resizing: bool,
    dragging: bool,
    pointer: Pointer,
}

impl Gesture {
    /// The element that is being made.
    pub fn drawn(&self) -> Option<&Name> {
        match &self.does {
            Does::Draw(id) | Does::Line { id, .. } | Does::Ink(id) => Some(id),
            _ => None,
        }
    }

    pub fn is_resizing(&self) -> bool {
        self.resizing
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// The box that is drawn around what is to be selected.
    pub fn boxed(&self) -> Option<Bounds> {
        matches!(self.does, Does::Box).then(|| Bounds::of([self.from, self.now]))
    }

    /// Another device changed the sketch in the meantime. Only what is in the hand goes on
    /// from where it was.
    pub fn start_from(&mut self, scene: &Scene, picked: &HashSet<Name>) {
        let before = std::mem::replace(&mut self.origin, scene.copy());
        let held = picked.iter().filter(|id| scene.get(id).is_some());
        for one in held.filter_map(|id| before.get(id)) {
            self.origin.put(one.clone());
        }
    }

    pub fn is_panning(&self) -> bool {
        matches!(self.does, Does::Pan { .. })
    }
}

impl Sketch {
    pub(crate) fn grid_for(&self, keys: Keys) -> Option<f64> {
        self.grid_size().filter(|_| !keys.command)
    }

    /// The pointer is pressed at a place of the sketch.
    pub(crate) fn press(&mut self, p: Point, keys: Keys, pointer: Pointer) {
        if self.gesture.is_some() {
            self.release(p, keys, pointer);
        }
        self.finish_growing();
        if self.writing.is_some() {
            // A click elsewhere only ends the writing.
            self.finish_writing();
            if self.tool == Tool::Text {
                return;
            }
        }
        self.guides.clear();
        let mut gesture = Gesture {
            does: Does::Nothing,
            from: p,
            now: p,
            origin: self.scene.copy(),
            moved: false,
            hit: None,
            on_picked: false,
            in_box: false,
            added: false,
            command: keys.command,
            doubled: false,
            resizing: false,
            dragging: false,
            pointer,
        };
        if self.tool == Tool::Hand || (self.readonly && self.tool != Tool::Laser) {
            gesture.does = Does::Pan { scroll: self.eye.scroll };
            self.gesture = Some(gesture);
            return;
        }
        if self.tool != Tool::Select {
            self.pick_nothing();
        }
        let grid = on_grid(p, self.grid_for(keys));
        gesture.does = match self.tool {
            Tool::Select => self.press_select(p, keys, &mut gesture),
            Tool::Eraser => {
                self.erase_at(p, keys);
                Does::Erase { last: p }
            }
            Tool::Laser => Does::Laser,
            Tool::Freedraw => Does::Ink(self.begin_ink(p, pointer)),
            Tool::Arrow | Tool::Line => self.press_line(p, grid, keys),
            Tool::Text => match self.begin_text(p, keys) {
                Some(id) => Does::Draw(id),
                None => Does::Nothing,
            },
            Tool::Image => match self.in_hand.take() {
                Some(id) => {
                    let frame = self.scene.frame_at(p);
                    self.scene.change(&id, |one| {
                        (one.x, one.y, one.frame) = (p.x, p.y, frame);
                    });
                    Does::Draw(id)
                }
                None => Does::Nothing,
            },
            tool => {
                let kind = match tool {
                    Tool::Diamond => Kind::Diamond,
                    Tool::Ellipse => Kind::Ellipse,
                    Tool::Frame => Kind::Frame(None),
                    _ => Kind::Rectangle,
                };
                let mut one = self.style.draw(kind, grid);
                if one.is_frame() {
                    (one.stroke, one.stroke_width, one.roughness) = (PLAIN_COLOUR.into(), PLAIN_WIDTH, 0.0);
                    (one.stroke_style, one.background) =
                        (crate::element::StrokeStyle::Solid, crate::element::TRANSPARENT.into());
                    (one.fill, one.roundness) = (crate::element::FillStyle::Solid, None);
                } else {
                    one.frame = self.scene.frame_at(grid);
                }
                gesture.from = grid;
                Does::Draw(self.scene.add(one))
            }
        };
        self.gesture = Some(gesture);
        // A new frame gets the line that was chosen for it.
        self.look_after_frames();
    }

    fn press_select(&mut self, p: Point, keys: Keys, gesture: &mut Gesture) -> Does {
        let over_point = self.line.as_ref().is_some_and(|line| line.over.is_some());
        let handle =
            self.held().filter(|_| !over_point).and_then(|held| held.at(p, self.eye.zoom, gesture.pointer.size()));
        if let Some(handle) = handle {
            let chosen = self.chosen();
            let missed = handle::missed(&self.scene, &chosen, handle, p);
            if self.cropping.is_some() && handle != Handle::Turn {
                return Does::Crop { handle, missed };
            }
            let center = self.scene.common_bounds(&chosen).unwrap_or(Bounds::NONE).center();
            return Does::Resize { handle, missed, center };
        }
        let (grip, added) = self.grip_line(p, keys);
        if added {
            self.settle();
            return Does::Nothing;
        }
        let gripped = grip.as_ref().and_then(|grip| self.scene.get(&grip.id)).cloned();
        let hit = gripped.or_else(|| self.hit(p, Among::default()));
        if self.cropping.is_some() && hit.as_ref().map(|one| &one.id) != self.cropping.as_ref() {
            self.finish_cropping();
        }
        let all = self.all_at(p, Among::default());
        gesture.on_picked = all.iter().any(|one| self.picked.contains(&one.id));
        gesture.in_box = self.in_common_box(p);
        gesture.hit = hit.as_ref().map(|one| one.id.clone());
        if (hit.is_none() || !gesture.on_picked) && !keys.shift && !gesture.in_box && grip.is_none() {
            let stays =
                hit.as_ref().is_some_and(|hit| self.inner.as_ref().is_some_and(|inner| hit.groups.contains(inner)));
            let inner = self.inner.take().filter(|_| stays);
            let open = self.line.take().filter(|line| line.open);
            self.pick_nothing();
            self.inner = inner;
            self.line = open;
        }
        if let Some(line) = self.line.clone().filter(|line| line.open) {
            self.picked = HashSet::from([line.id]);
        } else if let Some(hit) = &hit {
            let was_picked = self.picked.contains(&hit.id);
            if keys.command && grip.is_none() {
                // Down to the element itself, regardless of its groups.
                gesture.added = !was_picked;
                self.open_group(&hit.id);
            } else if !was_picked {
                if self.inner.as_ref().is_some_and(|inner| !hit.groups.contains(inner)) {
                    self.pick_nothing();
                }
                if !gesture.on_picked && !gesture.in_box {
                    self.add_to_picked(hit);
                    gesture.added = true;
                }
            }
        }
        if gesture.added {
            gesture.on_picked = true;
        }
        match grip {
            Some(grip) => Does::Grip(grip),
            None => Does::Pick,
        }
    }

    /// Selects one more element. A frame and what is in it aren't selected at the same time.
    fn add_to_picked(&mut self, hit: &Rc<Element>) {
        let mut next = self.picked.clone();
        next.insert(hit.id.clone());
        let before = self.chosen();
        if hit.is_frame() {
            before.iter().filter(|one| one.frame.as_ref() == Some(&hit.id)).for_each(|one| {
                next.remove(&one.id);
            });
        } else if let Some(frame) = &hit.frame {
            if next.contains(frame) {
                next.remove(&hit.id);
            }
        } else {
            let grouped = hit.groups.iter().flat_map(|group| self.scene.group(group));
            let frames: HashSet<Name> = grouped.filter(|one| one.is_frame()).map(|one| one.id.clone()).collect();
            for one in before.iter().filter(|one| one.frame.as_ref().is_some_and(|frame| frames.contains(frame))) {
                next.remove(&one.id);
                for other in one.groups.iter().flat_map(|group| self.scene.group(group)) {
                    next.remove(&other.id);
                }
            }
        }
        self.pick(next);
    }

    fn begin_ink(&mut self, p: Point, pointer: Pointer) -> Name {
        let pressures: Rc<[f64]> = if let Pointer::Pen(pressure) = pointer { Rc::new([pressure]) } else { Rc::new([]) };
        let simulate = pressures.is_empty();
        let stroke = Freedraw { points: vec![pt(0.0, 0.0)].into(), pressures, simulate };
        let mut one = self.style.draw(Kind::Freedraw(stroke), p);
        (one.roundness, one.frame) = (None, self.scene.frame_at(p));
        self.scene.add(one)
    }

    fn press_line(&mut self, p: Point, grid: Point, keys: Keys) -> Does {
        if let Some(id) = self.multi.clone() {
            let Some(line) = self.scene.get(&id).cloned() else {
                self.multi = None;
                return Does::Nothing;
            };
            let points = line.points().map(|points| points.to_vec()).unwrap_or_default();
            let last = points.len().saturating_sub(1);
            let loop_closed = !line.is_arrow() && shape::is_loop(&points, self.eye.zoom);
            // The last one follows the pointer, the one before it was put down.
            let near = last >= 2 && points[last - 1].to(p - line.at()) < shape::CLOSE;
            if loop_closed || line.is_elbow() {
                self.finish_line(true, keys);
            } else if near {
                self.finish_line(false, keys);
            } else {
                self.scene.add_point(&id, last + 1, points[last]);
                return Does::More;
            }
            return Does::Nothing;
        }
        let arrow = self.tool == Tool::Arrow;
        let elbow = arrow && self.style.arrow == ArrowKind::Elbow;
        let linear = Linear {
            points: vec![pt(0.0, 0.0)].into(),
            start_head: self.style.start_head.clone().filter(|_| arrow),
            end_head: self.style.end_head.clone().filter(|_| arrow),
            elbow: elbow.then(Elbow::default),
            ..Linear::default()
        };
        let mut one = self.style.draw(if arrow { Kind::Arrow(linear) } else { Kind::Line(linear) }, grid);
        one.frame = self.scene.frame_at(grid);
        let holder = (arrow && !keys.command).then(|| self.scene.holder_at(p, Some(self.eye.zoom), elbow)).flatten();
        Does::Line { id: self.scene.add(one), holder }
    }
}

fn has_fill(colour: &str) -> bool {
    !crate::element::is_transparent(colour)
}

/// One more point of a stroke, unless the pointer didn't move.
fn add_ink(element: &mut Element, p: Point, pointer: Pointer) {
    let at = p - element.at();
    let Kind::Freedraw(stroke) = &mut element.kind else { return };
    if stroke.points.last() == Some(&at) {
        return;
    }
    let mut points = stroke.points.to_vec();
    points.push(at);
    if !stroke.simulate {
        let last = stroke.pressures.last().copied().unwrap_or(0.5);
        let pressure = if let Pointer::Pen(pressure) = pointer { pressure } else { last };
        stroke.pressures = stroke.pressures.iter().copied().chain([pressure]).collect();
    }
    element.set_points(points.into());
}
