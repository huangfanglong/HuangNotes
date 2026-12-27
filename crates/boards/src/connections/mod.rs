//! What a note is connected to, as a graph.

mod frame;
mod hit;
mod lettering;
mod paint;
mod pointer;
mod spread;
mod view;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::tasks::{self, Timer, ms};
use huangnotes_base::types::{Changes, Graph, GraphNode};
use huangnotes_base::words::plural;
use huangnotes_base::{Id, Window, api, with};
use rune::{LiveRegion, Tx};
use serde_json::json;

use crate::board::links::{Connection, connections};
use crate::board::motion::Tween;
use crate::board::names::{kind_name, name};
use crate::board::part::{Base, Board, act};
use crate::board::space::{Point, Rect};
use lettering::{Lettering, Request, dot_scale, letter};
use paint::Fitter;
use pointer::Pointer;
use spread::{Dot, Field, spread};

pub use view::view;

/// More notes than this are not shown.
const LIMIT: u32 = 400;
/// How often a second the dots go on while they make room for one that is dragged.
const TICKS: f64 = 60.0;

/// How graphs are shown. It stays while the app is open, so the next note is shown the
/// same way.
struct Choice {
    /// How far from the note.
    steps: u32,
    /// Whether the tree counts as a connection.
    tree: bool,
    /// All that are on screen.
    open: Vec<Id<Connections>>,
}

impl Default for Choice {
    fn default() -> Self {
        Self { steps: 2, tree: false, open: Vec::new() }
    }
}

/// The graph as the library knows it.
struct Known {
    graph: Graph,
    /// What each note is connected to, by its id.
    connections: HashMap<String, Vec<Connection>>,
}

impl Known {
    fn of(&self, note: &str) -> &[Connection] {
        self.connections.get(note).map_or(&[], Vec::as_slice)
    }
}

/// The note under the pointer with its neighbours.
struct Lit {
    note: String,
    near: HashSet<String>,
}

/// Something that goes from one value to another.
struct Fade {
    tween: Tween,
    from: f64,
    to: f64,
}

/// What the lettering depends on, but for the view itself: it stays right while that only
/// moves.
#[derive(PartialEq)]
struct Placed {
    moved: u64,
    k: f64,
    over: Option<String>,
    selected: Option<String>,
}

pub struct Connections {
    /// The note in the middle.
    note: String,
    base: Base,
    known: Option<Rc<Known>>,
    failure: String,
    selected: Option<String>,
    field: Option<Field>,
    /// The way of the dots to new places.
    glide: Option<(Tween, Vec<Point>)>,
    /// When the dots moved last by the forces between them.
    ticked: Option<f64>,
    pointer: Pointer,
    /// Stays set while the others come back.
    lit: Option<Lit>,
    /// How far the others have stepped back, from 0 to 1.
    dim: f64,
    fade: Option<Fade>,
    focused: bool,
    fitter: Fitter,
    /// Rises whenever dots have moved, and whenever something else has to be drawn anew.
    moved: u64,
    drawn: u64,
    placed: RefCell<Option<(Placed, Rc<Lettering>)>>,
    asked: u64,
    later: Timer,
    /// What a screen reader was told last.
    said: String,
    own: Option<Id<Self>>,
}

impl Connections {
    pub fn new(note_id: &str) -> Self {
        Self {
            note: note_id.to_owned(),
            base: Base::new(0.45),
            known: None,
            failure: String::new(),
            selected: None,
            field: None,
            glide: None,
            ticked: None,
            pointer: Pointer::default(),
            lit: None,
            dim: 0.0,
            fade: None,
            focused: false,
            fitter: Fitter::default(),
            moved: 0,
            drawn: 0,
            placed: RefCell::default(),
            asked: 0,
            later: Timer::default(),
            said: String::new(),
            own: None,
        }
    }

    fn node(&self, id: &str) -> Option<&GraphNode> {
        self.known.as_ref()?.graph.nodes.iter().find(|node| node.id == id)
    }

    /// The selected note.
    fn picked(&self) -> Option<&GraphNode> {
        self.node(self.selected.as_ref()?)
    }

    fn select(&mut self, note: Option<String>) {
        self.selected = note;
        self.drawn += 1;
    }

    fn dots(&self) -> Vec<Dot> {
        self.field.as_ref().map(Field::dots).unwrap_or_default()
    }

    /// The names and lines as they are to be drawn.
    fn lettering(&self) -> Rc<Lettering> {
        let Some(field) = &self.field else { return Rc::default() };
        let over = self.lit.as_ref().map(|lit| lit.note.clone());
        let k = self.base.port.view().k;
        let now = Placed { moved: self.moved, k, over, selected: self.selected.clone() };
        let mut placed = self.placed.borrow_mut();
        if let Some((_, lettering)) = placed.as_ref().filter(|(before, _)| *before == now) {
            return lettering.clone();
        }
        let none = HashSet::new();
        let lettering = Rc::new(letter(&Request {
            dots: &field.dots(),
            lines: &field.lines,
            k,
            over: now.over.as_deref(),
            near: self.lit.as_ref().map_or(&none, |lit| &lit.near),
            selected: now.selected.as_deref(),
            fit: &|font, text, most| self.fitter.fit(font, text, most),
        }));
        *placed = Some((now, lettering.clone()));
        lettering
    }

    fn light(&mut self, note: &str) {
        let others = self.known.as_ref().map(|known| known.of(note)).unwrap_or_default();
        let near = others.iter().map(|one| one.other.id.clone()).chain([note.to_owned()]).collect();
        self.lit = Some(Lit { note: note.to_owned(), near });
    }

    /// Another note is under the pointer now, or none.
    fn point_at(&mut self, note: Option<String>, now: f64) {
        if note.is_none() && self.lit.is_none() {
            return;
        }
        if let Some(note) = &note {
            self.light(note);
        }
        let to = if note.is_some() { 1.0 } else { 0.0 };
        self.fade = Some(Fade { tween: Tween::new(now), from: self.dim, to });
        if self.base.port.motionless.get() {
            self.fade(f64::INFINITY);
        }
        self.drawn += 1;
    }

    fn fade(&mut self, now: f64) {
        let Some(Fade { tween, from, to }) = self.fade else { return };
        let t = tween.at(now);
        self.dim = from + (to - from) * t;
        if t >= 1.0 {
            self.fade = None;
            if to == 0.0 {
                self.lit = None;
            }
        }
        self.drawn += 1;
    }

    /// Shows a graph. Notes that are here already move to their new places.
    fn take(&mut self, graph: Graph, keep: bool, now: f64) {
        if keep && self.known.as_ref().is_some_and(|known| known.graph == graph) {
            return;
        }
        self.finish_glide();
        self.ticked = None;
        let before = self.field.as_ref().map(Field::places).unwrap_or_default();
        let field = spread(&graph, &before, keep);
        let there = |id: &String| graph.nodes.iter().any(|node| node.id == *id);
        self.selected = self.selected.take().filter(there);
        self.pointer.over = self.pointer.over.take().filter(there);
        self.pointer.forget();
        let connections = connections(&graph.nodes, &graph.edges);
        self.known = Some(Rc::new(Known { graph, connections }));
        if let Some(over) = self.pointer.over.clone() {
            self.light(&over);
        }
        (self.moved, self.drawn) = (self.moved + 1, self.drawn + 1);
        let (first, shift) = (self.field.is_none(), field.shift);
        let goal: Vec<Point> = (0..field.notes.len()).map(|dot| field.at(dot)).collect();
        self.field = Some(field);
        if first {
            let all = self.content();
            self.base.port.open(all, Point::default());
            return;
        }
        // The surface was shifted to put another note into the middle, so shift the view back.
        self.base.port.shift(Point::new(-shift.x, -shift.y));
        if shift != Point::default() {
            self.base.port.centre_on(Point::default(), now);
        }
        if !self.base.port.motionless.get() {
            self.glide = Some((Tween::new(now), goal));
            self.glide_to(now);
        }
    }

    fn glide_to(&mut self, now: f64) {
        let (Some((tween, goal)), Some(field)) = (&self.glide, &mut self.field) else { return };
        let t = tween.at(now);
        for ((body, from), to) in field.simulation.bodies.iter_mut().zip(&field.start).zip(goal) {
            let at = from.towards(*to, t);
            (body.x, body.y) = (at.x, at.y);
        }
        if t >= 1.0 {
            self.glide = None;
        }
        (self.moved, self.drawn) = (self.moved + 1, self.drawn + 1);
    }

    /// Puts everything where it was on its way to.
    fn finish_glide(&mut self) {
        self.glide_to(f64::INFINITY);
    }

    /// The dots go on by the forces between them.
    fn tick(&mut self, now: f64) {
        let (Some(last), Some(field)) = (self.ticked, &mut self.field) else { return };
        // Not all that was missed after a pause.
        let ticks = ((now - last) * TICKS).round().clamp(0.0, 4.0) as u32;
        if ticks == 0 {
            return;
        }
        for _ in 0..ticks {
            field.simulation.tick();
        }
        self.ticked = if field.simulation.at_rest() { None } else { Some(now) };
        (self.moved, self.drawn) = (self.moved + 1, self.drawn + 1);
    }

    /// The selected note in words.
    fn spoken(&self) -> String {
        let Some(note) = self.picked().filter(|_| self.focused) else { return String::new() };
        let count = self.known.as_ref().map_or(0, |known| known.of(&note.id).len());
        let words = if note.words > 0 { plural(note.words, "word") } else { String::new() };
        let all = [name(note).to_owned(), kind_name(note.kind).to_owned(), words, plural(count as u32, "connection")];
        all.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
    }

    /// Tells a screen reader which note is selected.
    fn say(&mut self, tx: &mut Tx) {
        let words = self.spoken();
        if words != self.said {
            if !words.is_empty() {
                tx.announce(words.clone(), LiveRegion::Polite);
            }
            self.said = words;
        }
    }
}

impl Board for Connections {
    fn base(&mut self) -> &mut Base {
        &mut self.base
    }

    /// Names are wider than the dots they belong to.
    fn content(&self) -> Option<Rect> {
        let around = |dot: Dot| {
            let Point { x, y } = dot.at;
            let r = dot.radius;
            Rect::new(x - r - 40.0, y - r, 2.0 * r + 80.0, 2.0 * r + 20.0)
        };
        Rect::around(self.dots().into_iter().map(around))
    }

    fn middle(&self) -> Point {
        Point::default()
    }

    fn settle(&mut self, _: f64) {}

    fn step(&mut self, now: f64) {
        self.base.port.step(now);
        self.glide_to(now);
        self.tick(now);
        self.fade(now);
    }

    fn moves(&self) -> bool {
        self.base.port.moves() || self.glide.is_some() || self.ticked.is_some() || self.fade.is_some()
    }
}

/// Asks for the graph. With `keep`, notes stay where they are, as after a change somewhere
/// in the library.
fn load(id: Id<Connections>, w: &mut Window, keep: bool) {
    let (steps, tree) = if w.has::<Choice>() {
        let choice = w.the::<Choice>();
        (choice.steps, choice.tree)
    } else {
        (Choice::default().steps, false)
    };
    let Some(part) = w.get_mut(id) else { return };
    part.asked += 1;
    let turn = part.asked;
    let args = json!({ "id": part.note, "depth": steps, "limit": LIMIT, "tree": tree });
    tasks::spawn(async move {
        let answer = api::call::<Graph>("graph.around", args).await;
        with(move |w, tx| {
            act(id, w, tx, |part, _, tx| {
                // Only the last question counts.
                if part.asked != turn {
                    return;
                }
                match answer {
                    Ok(graph) => {
                        part.failure.clear();
                        part.take(graph, keep, tx.clock());
                        part.say(tx);
                    }
                    Err(error) => part.failure = error.message,
                }
            });
        })
        .await;
    });
}

/// Changes how graphs are shown, for all that are open.
fn choose(w: &mut Window, change: impl FnOnce(&mut Choice)) {
    if !w.has::<Choice>() {
        w.set(Choice::default());
    }
    let choice = w.the_mut::<Choice>();
    change(choice);
    for id in choice.open.clone() {
        load(id, w, false);
    }
}

/// Shows the connections of another note. Notes that stay move to their new places.
pub fn centre(id: Id<Connections>, w: &mut Window, note: &str) {
    if let Some(part) = w.get_mut(id)
        && part.note != note
    {
        note.clone_into(&mut part.note);
        load(id, w, false);
    }
}

/// Call it when something in the library changed.
pub fn changed(id: Id<Connections>, w: &mut Window, changes: &Changes) {
    let Changes { everything, notes, parents, content, .. } = changes;
    // Any note may have got a link to one of these, so every change of a note counts.
    if (*everything || !notes.is_empty() || !parents.is_empty() || !content.is_empty())
        && let Some(part) = w.get(id)
    {
        part.later.set(ms(400), async move { with(move |w, _| load(id, w, true)).await });
    }
}

/// Gives the keyboard to the graph.
pub fn focus(id: Id<Connections>, tx: &mut Tx) {
    tx.focus_when_shown(view::board_key(id), false);
}

fn mount(id: Id<Connections>, w: &mut Window, tx: &mut Tx) {
    if !w.has::<Choice>() {
        w.set(Choice::default());
    }
    w.the_mut::<Choice>().open.push(id);
    act(id, w, tx, |part, _, _| part.own = Some(id));
    load(id, w, w.get(id).is_some_and(|part| part.known.is_some()));
}

fn unmount(id: Id<Connections>, w: &mut Window) {
    w.the_mut::<Choice>().open.retain(|open| open.number() != id.number());
    if let Some(part) = w.get_mut(id) {
        // Answers that are still to come no longer count.
        part.asked += 1;
        part.later.stop();
    }
}
