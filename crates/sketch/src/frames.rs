//! Frames in sketches. They fit around what they are drawn around and stay so when it
//! changes, and they can have a line of their own.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Map, Value};

use crate::element::{Colour, Element, Name};
use crate::math::{Bounds, pt};
use crate::scene::Scene;

/// How Excalidraw draws all frames.
pub const PLAIN_COLOUR: &str = "#bbb";
pub const PLAIN_WIDTH: f64 = 2.0;
/// Between the line and everything but pictures.
const MARGIN: f64 = 12.0;
/// On the screen. A frame is drawn by hand, and may miss an edge by this.
const NEAR: f64 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub colour: Colour,
    pub width: f64,
}

impl Default for Line {
    fn default() -> Self {
        Self { colour: PLAIN_COLOUR.into(), width: PLAIN_WIDTH }
    }
}

/// What can be changed in a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameChange {
    pub colour: Option<Colour>,
    pub width: Option<f64>,
    pub fit: Option<bool>,
}

fn own(frame: &Element, name: &str) -> Option<bool> {
    frame.custom.as_ref()?.get(name)?.as_bool()
}

fn keep(frame: &mut Element, name: &str, value: bool) {
    frame.custom.get_or_insert_with(Map::new).insert(name.into(), Value::Bool(value));
}

/// Whether a colour and a thickness were chosen for it.
pub fn has_line(frame: &Element) -> bool {
    own(frame, "line") == Some(true)
}

/// Whether it stays around what is in it. No is an answer, too: then somebody wants it to
/// be larger or smaller.
pub fn fits(frame: &Element) -> bool {
    own(frame, "fit") == Some(true)
}

pub fn line_of(frame: &Element) -> Line {
    if has_line(frame) { Line { colour: frame.stroke.clone(), width: frame.stroke_width } } else { Line::default() }
}

/// "Wrap selection in frame" of Excalidraw gives frames another colour than it draws them in.
pub fn plain(all: Vec<Rc<Element>>) -> Vec<Rc<Element>> {
    let plain = |mut one: Rc<Element>| {
        if one.is_frame() && !has_line(&one) && &*one.stroke != PLAIN_COLOUR {
            Rc::make_mut(&mut one).stroke = PLAIN_COLOUR.into();
        }
        one
    };
    all.into_iter().map(plain).collect()
}

fn set_line(frame: &mut Element, line: &Line) {
    (frame.stroke, frame.stroke_width) = (line.colour.clone(), line.width);
    keep(frame, "line", true);
}

fn same(a: &Bounds, b: &Bounds) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    near(a.x1, b.x1) && near(a.y1, b.y1) && near(a.x2, b.x2) && near(a.y2, b.y2)
}

/// The older version only takes in what is inside to the last digit, so there is a trace more.
fn place(frame: &mut Element, around: &Bounds) {
    (frame.x, frame.y) = (around.x1, around.y1);
    (frame.width, frame.height) = (around.width() + 1e-6, around.height() + 1e-6);
}

/// An arrow from something in a frame to something outside of it.
fn leads_out(element: &Element, around: &Bounds) -> bool {
    let ends = element.points().map(|points| [points.first().copied(), points.last().copied()]);
    let outside = |p| {
        let p = element.at() + p;
        !around.holds(&Bounds::new(p.x, p.y, p.x, p.y))
    };
    ends.into_iter().flatten().flatten().any(outside)
}

/// What the sketch is doing while frames follow.
#[derive(Clone, Debug, Default)]
pub struct Doing<'a> {
    /// Being drawn right now.
    pub drawn: Option<&'a Name>,
    pub resizing: bool,
    pub dragging: bool,
    pub zoom: f64,
}

#[derive(Default)]
pub struct Frames {
    /// Chosen last, and so for the next frame that is drawn.
    pub next: Option<Line>,
    /// Where each frame was, and where it belonged.
    seen: HashMap<Name, (Bounds, Option<Bounds>)>,
    /// Frames that are only selected as long as what fills them is dragged.
    along: HashSet<Name>,
}

/// Pictures touch the line. Everything else has a margin, unless it lies on a picture.
fn around(scene: &Scene, inside: &[Rc<Element>], width: f64) -> Option<Bounds> {
    let (pictures, others): (Vec<_>, Vec<_>) = inside.iter().partition(|one| one.is_image());
    let pictures: Vec<Bounds> = pictures.into_iter().map(|one| scene.bounds(one)).collect();
    let others = others
        .into_iter()
        .map(|one| scene.bounds(one))
        .filter(|one| !pictures.iter().any(|picture| picture.holds(one)))
        .map(|one| one.grown(MARGIN + width / 2.0));
    let all = pictures.iter().copied().chain(others).fold(Bounds::NONE, Bounds::join);
    (!all.is_empty()).then_some(all)
}

/// What was meant by a frame that was drawn here.
fn meant(scene: &Scene, frame: &Element, zoom: f64) -> Vec<Rc<Element>> {
    let drawn = frame.frame_box();
    let mut parts: Vec<(Name, Vec<Rc<Element>>)> = Vec::new();
    for one in scene.live() {
        if one.locked || one.frame.is_some() || one.is_frame() || one.container().is_some() {
            continue;
        }
        let key = one.groups.last().unwrap_or(&one.id);
        match parts.iter_mut().find(|(name, _)| name == key) {
            Some((_, part)) => part.push(one.clone()),
            None => parts.push((key.clone(), vec![one.clone()])),
        }
    }
    let parts = parts.into_iter().map(|(_, part)| part);
    if frame.width.max(frame.height) * zoom < NEAR / 2.0 {
        // Only a click, which is enough for a picture or a text.
        let clicked = |part: &Vec<Rc<Element>>| {
            let one = &part[0];
            (one.is_image() || one.is_text()) && scene.bounds(one).holds(&drawn)
        };
        return parts.filter(clicked).last().unwrap_or_default();
    }
    let covered = |part: &Vec<Rc<Element>>| {
        scene.common_bounds(part).is_some_and(|around| {
            let middle = around.center();
            drawn.grown(NEAR / zoom).holds(&around) && drawn.holds(&Bounds::new(middle.x, middle.y, middle.x, middle.y))
        })
    };
    parts.filter(covered).flatten().collect()
}

fn fit(scene: &mut Scene, id: &str, inside: &[Rc<Element>]) {
    let Some(frame) = scene.get(id) else { return };
    let around = around(scene, inside, line_of(frame).width);
    scene.change(id, |frame| {
        if let Some(around) = &around {
            place(frame, around);
        }
        keep(frame, "fit", true);
    });
}

/// What starts in a frame belongs to it, and is cut off at the edge. Arrows that lead out,
/// and what is drawn across the edge of a picture, don't stay in.
fn let_go(scene: &mut Scene, all: Vec<Rc<Element>>, at: &Bounds, width: f64, drawn: Option<&Name>) -> Vec<Rc<Element>> {
    let is_label = |one: &Element| one.container().is_some();
    let solid: Vec<Rc<Element>> = all.iter().filter(|one| !one.is_linear() && !is_label(one)).cloned().collect();
    let others = around(scene, &solid, width);
    let picture = all.iter().any(|one| one.is_image());
    let is_drawn = |one: &Element| drawn == Some(&one.id);
    let out: HashSet<Name> = all
        .iter()
        .filter(|one| {
            if one.is_linear() {
                // One between two things that are in the frame stays, even while they are moved.
                return leads_out(one, at) && others.as_ref().map_or(is_drawn(one), |others| leads_out(one, others));
            }
            picture && is_drawn(one) && !at.holds(&scene.bounds(one))
        })
        .map(|one| one.id.clone())
        .collect();
    let (gone, stays): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|one| out.contains(&one.id) || one.container().is_some_and(|holder| out.contains(holder)));
    for one in gone {
        scene.change(&one.id, |one| one.frame = None);
    }
    stays
}

impl Frames {
    /// Another device changed the sketch, and its frames with it.
    pub fn forget(&mut self) {
        self.seen.clear();
    }

    /// The pointer was let go after a frame was drawn or got another size. What is in it
    /// is looked for right after this.
    pub fn released(&mut self, scene: &mut Scene, picked: &HashSet<Name>, doing: &Doing) {
        if let Some(drawn) = doing.drawn.and_then(|id| scene.get(id)).filter(|one| one.is_frame()).cloned() {
            let meant = meant(scene, &drawn, doing.zoom);
            if !meant.is_empty() {
                fit(scene, &drawn.id, &meant);
            }
            return;
        }
        if !doing.resizing {
            return;
        }
        let frames: Vec<Rc<Element>> =
            scene.live().filter(|one| one.is_frame() && picked.contains(&one.id)).cloned().collect();
        for frame in frames {
            let own_box = frame.frame_box();
            let mut held = scene.children_of(&frame.id);
            held.retain(|one| own_box.meets(&scene.bounds(one)));
            let more = meant(scene, &frame, doing.zoom);
            let before = self.seen.get(&frame.id).map_or(own_box, |(at, _)| *at);
            if !more.is_empty() && own(&frame, "fit") != Some(false) {
                // It was drawn over something else as well. Otherwise it is to have this size.
                held.extend(more);
                fit(scene, &frame.id, &held);
            } else if fits(&frame) && !same(&own_box, &before) {
                scene.change(&frame.id, |frame| keep(frame, "fit", false));
            }
        }
    }

    /// The menu has put a frame around these elements.
    pub fn wrapped(&mut self, scene: &mut Scene, id: &str) {
        let line = self.next.clone();
        scene.change(id, |frame| {
            frame.stroke = PLAIN_COLOUR.into();
            if let Some(line) = &line {
                set_line(frame, line);
            }
        });
        let inside = scene.children_of(id);
        fit(scene, id, &inside);
    }

    /// Called after every change. Changes what is picked: what fills its frame is dragged
    /// together with it.
    pub fn follow(&mut self, scene: &mut Scene, picked: &mut HashSet<Name>, doing: &Doing) {
        if let (Some(id), Some(line)) = (doing.drawn, &self.next)
            && scene.get(id).is_some_and(|one| one.is_frame() && !has_line(one))
        {
            scene.change(id, |frame| set_line(frame, line));
        }
        let frames: Vec<Rc<Element>> = scene.live().filter(|one| one.is_frame()).cloned().collect();
        for frame in frames {
            let id = &frame.id;
            // The older version can give a frame another colour without knowing about its line.
            if !has_line(&frame) && &*frame.stroke != PLAIN_COLOUR {
                let line = Line { colour: frame.stroke.clone(), width: PLAIN_WIDTH };
                scene.change(id, |frame| set_line(frame, &line));
            }
            let Some(frame) = scene.get(id).cloned() else { continue };
            if !fits(&frame) || (doing.resizing && picked.contains(id)) {
                continue;
            }
            let all = scene.children_of(id);
            if doing.dragging {
                let goes = |one: &Rc<Element>| picked.contains(&one.id) || one.container().is_some();
                // A frame moves with all that is in it, and with the arrows that lead there.
                if !all.is_empty() && all.iter().all(goes) && !picked.contains(id) {
                    self.along.insert(id.clone());
                }
                continue;
            }
            let at = frame.frame_box();
            let width = line_of(&frame).width;
            let held = let_go(scene, all, &at, width, doing.drawn);
            let around = around(scene, &held, width);
            if let (Some(around), Some((was, belonged))) = (&around, self.seen.get(id))
                && !same(&at, around)
            {
                if belonged.as_ref().is_none_or(|belonged| !same(belonged, around)) {
                    scene.change(id, |frame| place(frame, around));
                } else if !same(was, &at) {
                    // Given a size in another way, such as by numbers.
                    scene.change(id, |frame| keep(frame, "fit", false));
                }
            }
            let now = scene.get(id).map_or(at, |frame| frame.frame_box());
            self.seen.insert(id.clone(), (now, around));
        }
        if doing.dragging {
            picked.extend(self.along.iter().cloned());
        } else {
            for id in self.along.drain() {
                picked.remove(&id);
            }
        }
    }

    /// Gives a frame another line, or lets it fit or not.
    pub fn change(scene: &mut Scene, id: &str, change: &FrameChange) {
        let Some(frame) = scene.get(id).cloned() else { return };
        let before = line_of(&frame);
        let line = Line {
            colour: change.colour.clone().unwrap_or(before.colour),
            width: change.width.unwrap_or(before.width),
        };
        let chosen = has_line(&frame) || change.colour.is_some() || change.width.is_some();
        let fit = change.fit.or(own(&frame, "fit"));
        let around = (fit == Some(true)).then(|| around(scene, &scene.children_of(id), line.width)).flatten();
        scene.change(id, |frame| {
            if let Some(around) = &around {
                place(frame, around);
            }
            if let Some(fit) = fit {
                keep(frame, "fit", fit);
            }
            if chosen {
                set_line(frame, &line);
            }
        });
    }
}

/// The room for the name above a frame, in the sketch.
pub fn title_box(frame: &Element, width: f64, height: f64, zoom: f64) -> Bounds {
    let start = frame.at() - pt(0.0, (height + 3.0) / zoom);
    Bounds::new(start.x, start.y, start.x + (width / zoom).min(frame.width), frame.y)
}
