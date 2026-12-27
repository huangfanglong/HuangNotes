//! What the pointer does on a relation map.

use huangnotes_base::types::GraphEdge;
use huangnotes_base::{Id, Window};
use rune::{Drag, El, PointerButton, PointerEvent, Tx};

use super::editing::{Ends, Picked};
use super::plan::{Guide, snap};
use super::{RelationMap, menus};
use crate::board::part::act;
use crate::board::press::{Press, Step};
use crate::board::space::{Point, Rect};
use crate::board::way::main_key;
use crate::host::Where;

/// Items line up with others from this many pixels away.
const SNAP: f64 = 6.0;
/// The handle at the right edge of a card. It is easier to catch than it is large.
pub const HANDLE: f64 = 38.0;

/// What a place on the map is about.
#[derive(Default)]
pub struct About {
    pub item: Option<String>,
    /// It is the handle of that card.
    pub handle: bool,
    pub relation: Option<GraphEdge>,
}

/// A relation that is being drawn, and the card it would end at.
pub struct Reach {
    pub from: String,
    pub to: Point,
    pub over: Option<String>,
}

/// What the press that is held down took hold of.
#[derive(Default)]
enum Hold {
    #[default]
    Nothing,
    /// The view goes along. Let go at once, it takes the selection away.
    Ground { clear: bool },
    /// All that is selected, with the box around it and the boxes of the rest.
    Items { id: String, from: Point, own: Rect, others: Vec<Rect>, alone: bool },
    /// The handle of a card.
    Handle(String),
    /// A corner of a frame, and what was selected before.
    Frame(Point, Picked),
}

#[derive(Default)]
pub struct Pointer {
    press: Press,
    hold: Hold,
    /// Where it was last, on the board.
    at: Point,
    /// Alt puts things exactly where they are let go.
    exactly: bool,
    /// How far the selected items have been dragged so far.
    lift: Option<Point>,
    pub guides: Vec<Guide>,
    pub reach: Option<Reach>,
    pub frame: Option<Rect>,
    /// The next press on the ground draws a frame instead of moving the view.
    pub framing: bool,
    /// The relation under it.
    pub over: Option<String>,
    /// Notes from elsewhere are held over the map.
    pub dropping: bool,
    /// A finger can't point at a card to see its handle.
    pub touched: bool,
}

impl Pointer {
    pub fn lift(&self) -> Option<Point> {
        self.lift
    }

    /// Whether it moves something, and not only a frame or a line.
    pub fn grabs(&self) -> bool {
        self.lift.is_some() || (self.press.moving() && matches!(self.hold, Hold::Ground { .. }))
    }

    pub fn draws(&self) -> bool {
        self.framing || self.frame.is_some() || self.reach.is_some()
    }
}

impl RelationMap {
    /// What a point of the board is about, the uppermost first.
    pub(super) fn about(&self, at: Point) -> About {
        let (p, items) = (self.base.port.under(at), self.items());
        let lines = items.lines(|id, rect| self.now(id, rect));
        let relation = |edge: &GraphEdge| About { relation: Some(edge.clone()), ..About::default() };
        if let Some(line) = lines.iter().rev().find(|line| line.label.holds(p, 0.0)) {
            return relation(line.edge);
        }
        if let Some(text) = items.texts.iter().rev().find(|text| self.now(&text.id, text.rect).holds(p, 0.0)) {
            return About { item: Some(text.id.clone()), ..About::default() };
        }
        for card in items.cards.iter().rev() {
            let rect = self.now(&card.id, card.rect);
            let edge = Point::new(rect.right(), rect.middle().y);
            let handle = !self.readonly
                && card.note.is_some()
                && (p.x - edge.x).abs() <= HANDLE / 2.0
                && (p.y - edge.y).abs() <= HANDLE / 2.0;
            if handle || rect.holds(p, 0.0) {
                return About { item: Some(card.id.clone()), handle, relation: None };
            }
        }
        lines.iter().rev().find(|line| line.holds(p)).map(|line| relation(line.edge)).unwrap_or_default()
    }

    fn on_drag(&mut self, d: &Drag, tx: &mut Tx) {
        let [x, y] = d.window_point();
        let at = self.base.port.inside(Point::new(x.into(), y.into()));
        let before = std::mem::replace(&mut self.pointer.at, at);
        self.pointer.exactly = tx.mods().alt;
        match self.pointer.press.step(d) {
            Step::Down => self.on_press(at, d, tx),
            Step::Start | Step::Move => match &self.pointer.hold {
                Hold::Ground { .. } => self.base.port.pan(at.minus(before)),
                _ => self.drag_on(tx.clock()),
            },
            Step::Click => {
                self.on_click();
                if d.clicks == 2 && tx.button() == PointerButton::Primary {
                    self.on_double_click(at, tx);
                }
            }
            Step::Drop => self.let_go(true, tx),
            Step::Cancel => self.let_go(false, tx),
            Step::Nothing => {}
        }
    }

    fn on_press(&mut self, at: Point, d: &Drag, tx: &mut Tx) {
        self.pointer.touched = d.touch();
        self.map.finish_text();
        self.pointer.hold = Hold::Ground { clear: false };
        if tx.button() != PointerButton::Primary {
            return;
        }
        let (mods, About { item, handle, relation }) = (tx.mods(), self.about(at));
        self.pointer.hold = match (item, relation) {
            (Some(id), _) if handle => Hold::Handle(id),
            (Some(id), _) => self.take(id, at, mods.shift || main_key(mods)),
            (None, Some(edge)) => {
                self.map.pick_relation(edge.id);
                Hold::Nothing
            }
            _ if self.pointer.framing || mods.shift => {
                let before = if mods.shift { self.map.picked.clone() } else { Picked::new() };
                Hold::Frame(self.base.port.under(at), before)
            }
            _ => Hold::Ground { clear: true },
        };
    }

    /// Selects an item and takes hold of all that are selected. `more` adds it to them, or
    /// takes it out.
    fn take(&mut self, id: String, at: Point, more: bool) -> Hold {
        let before = self.map.picked.contains(&id);
        if more {
            self.map.toggle(&id);
        } else if !before {
            self.map.pick([id.clone()]);
        }
        let (items, picked) = (self.items(), &self.map.picked);
        let Some(own) = items.around(picked).filter(|_| !self.readonly && picked.contains(&id)) else {
            return Hold::Nothing;
        };
        let others = items.all().filter(|(id, _)| !picked.contains(*id)).map(|(_, rect)| rect).collect();
        Hold::Items { id, from: self.base.port.under(at), own, others, alone: before && !more }
    }

    /// What is held goes to where the pointer is. Near the edge the view goes along.
    pub(super) fn drag_on(&mut self, now: f64) {
        let port = &mut self.base.port;
        let (p, k) = (port.under(self.pointer.at), port.view().k);
        match &self.pointer.hold {
            Hold::Items { from, own, others, .. } => {
                port.drift(self.pointer.at, now);
                let by = p.minus(*from);
                let others = if self.pointer.exactly { &[] } else { &others[..] };
                let (lined, guides) = snap(own.shifted(by), others, SNAP / k);
                self.pointer.lift = Some(by.plus(lined));
                self.pointer.guides = guides;
            }
            Hold::Handle(from) => {
                port.drift(self.pointer.at, now);
                let from = from.clone();
                let ends = |id: &str, rect: Rect| id != from && self.now(id, rect).holds(p, 4.0);
                let items = self.items();
                let over = items.cards.iter().rev().find(|card| card.note.is_some() && ends(&card.id, card.rect));
                self.pointer.reach = Some(Reach { from, to: p, over: over.map(|card| card.id.clone()) });
            }
            Hold::Frame(from, before) => {
                let (frame, before) = (Rect::spanning(*from, p), before.clone());
                let items = self.items();
                let touched = items.all().filter(|(_, rect)| rect.touches(frame, 0.0)).map(|(id, _)| id.to_owned());
                self.map.pick(before.into_iter().chain(touched));
                self.pointer.frame = Some(frame);
            }
            Hold::Ground { .. } | Hold::Nothing => {}
        }
    }

    fn let_go(&mut self, kept: bool, tx: &mut Tx) {
        self.base.port.rest();
        let pointer = &mut self.pointer;
        let (hold, lift, reach) = (std::mem::take(&mut pointer.hold), pointer.lift.take(), pointer.reach.take());
        pointer.guides.clear();
        pointer.frame = None;
        match hold {
            Hold::Items { .. } => {
                if let Some(by) = lift.filter(|_| kept) {
                    self.glide.carry(&self.map.picked, by);
                    self.map.move_by(by);
                }
            }
            Hold::Frame(_, before) if !kept => self.map.pick(before),
            Hold::Handle(from) if kept => {
                if let Some(to) = reach.and_then(|reach| reach.over) {
                    self.ask_words(Ends { from, to, label: String::new() }, None, tx);
                }
            }
            _ => {}
        }
    }

    /// The press was let go where it was.
    fn on_click(&mut self) {
        match std::mem::take(&mut self.pointer.hold) {
            // It might have begun to drag all of them. Let go, it was about this one.
            Hold::Items { id, alone: true, .. } | Hold::Handle(id) => self.map.pick([id]),
            Hold::Frame(_, before) => self.map.pick(before),
            Hold::Ground { clear: true } => self.map.pick([]),
            _ => {}
        }
    }

    fn on_double_click(&mut self, at: Point, tx: &mut Tx) {
        let About { item, handle, relation } = self.about(at);
        if handle {
            return;
        }
        match (item, relation) {
            (Some(item), _) if self.map.plan.has(&item) => self.open(&item, Where::Beside),
            _ if self.readonly => {}
            (Some(item), _) => self.write(|map| map.edit_text(&item), tx),
            (None, Some(edge)) => self.ask_words(Ends::of(&edge), Some(edge), tx),
            (None, None) => {
                let at = self.base.port.under(at);
                self.write(|map| map.add_text(at), tx);
            }
        }
    }

    fn on_context_menu(&mut self, id: Id<Self>, at: PointerEvent, w: &mut Window, tx: &mut Tx) {
        let window = Point::new(at.window_x.into(), at.window_y.into());
        let place = self.base.port.inside(window);
        let about = self.about(place);
        if let Some(edge) = &about.relation {
            self.map.pick_relation(edge.id.clone());
        } else if let Some(item) = about.item.as_ref().filter(|item| !self.map.picked.contains(*item)) {
            self.map.pick([item.clone()]);
        }
        menus::open(self, id, about, window, self.base.port.under(place), w, tx);
    }
}

/// Presses on this element are about the map, whether it is the board or something on it:
/// what the keyboard can go to doesn't pass them on by itself.
pub fn takes_presses(base: El, id: Id<RelationMap>) -> El {
    base.pointer_buttons([PointerButton::Middle])
        .on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
            act(id, w, tx, |map, _, tx| map.on_drag(d, tx));
        })
        .on_secondary_press_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| {
            act(id, w, tx, |map, w, tx| map.on_context_menu(id, at, w, tx));
        })
}

/// The pointer is over another relation now, or over none.
pub fn on_move(id: Id<RelationMap>, w: &mut Window, at: Option<PointerEvent>, tx: &mut Tx) {
    let Some(map) = w.get(id) else { return };
    let over = at.and_then(|at| {
        let about = map.about(Point::new(at.x.into(), at.y.into()));
        about.relation.and_then(|edge| edge.id)
    });
    // While something is dragged, it is about that.
    if map.pointer.over == over || map.pointer.press.moving() {
        tx.live_only();
        return;
    }
    act(id, w, tx, |map, _, _| map.pointer.over = over);
}
