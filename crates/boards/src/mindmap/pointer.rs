//! What the pointer does on a mind map.

use huangnotes_base::{Id, Window};
use rune::{Drag, PointerButton, PointerEvent, Tx};

use super::moves::{Drop, drop_at};
use super::{Mindmap, menus};
use crate::board::press::{Press, Step};
use crate::board::space::Point;

/// A topic under way to another place.
pub struct Dragged {
    pub id: String,
    /// Where it is drawn: below the pointer, so that it doesn't cover the place it would go to.
    pub at: Point,
    pub drop: Option<Drop>,
}

/// What the press that is held down took hold of.
#[derive(Default)]
enum Hold {
    #[default]
    Ground,
    /// A topic, and where it was.
    Topic(String, Point),
}

#[derive(Default)]
pub struct Pointer {
    press: Press,
    hold: Hold,
    /// Where it was last, on the board.
    at: Point,
    dragged: Option<Dragged>,
    /// A finger selects without calling up the keyboard on screen.
    pub touched: bool,
}

impl Pointer {
    pub fn dragged(&self) -> Option<&Dragged> {
        self.dragged.as_ref()
    }

    /// Whether it has hold of something and moves it.
    pub fn grabs(&self) -> bool {
        self.press.moving()
    }
}

impl Mindmap {
    /// The topic at a point of the board.
    fn topic_at(&self, at: Point) -> Option<String> {
        let p = self.base.port.under(at);
        let layout = self.layout();
        layout.topics.iter().rev().find(|one| self.now(one).holds(p, 0.0)).map(|one| one.id().to_owned())
    }

    pub(super) fn on_drag(&mut self, d: &Drag, tx: &mut Tx) {
        let at = Point::new(d.x.into(), d.y.into());
        let before = std::mem::replace(&mut self.pointer.at, at);
        match self.pointer.press.step(d) {
            Step::Down => self.on_press(at, d, tx),
            Step::Start | Step::Move => match self.pointer.hold {
                Hold::Ground => self.base.port.pan(at.minus(before)),
                Hold::Topic(..) => self.drag_on(tx.clock()),
            },
            Step::Click if d.clicks == 2 && tx.button() == PointerButton::Primary => {
                if self.topic_at(at).is_some() {
                    self.edit(None, tx);
                }
            }
            Step::Drop => self.let_go(true),
            Step::Cancel => self.let_go(false),
            Step::Click | Step::Nothing => {}
        }
        self.say(tx);
    }

    fn on_press(&mut self, at: Point, d: &Drag, tx: &mut Tx) {
        self.pointer.touched = d.touch();
        self.map.commit();
        if !self.pointer.touched {
            self.focus(tx);
        }
        let id = if tx.button() == PointerButton::Primary { self.topic_at(at) } else { None };
        if let Some(id) = &id {
            self.map.select(id);
        }
        self.pointer.hold = match id {
            Some(id) if id != self.map.root.id && !self.readonly => {
                let from = self.now(&self.here()).corner();
                Hold::Topic(id, from)
            }
            _ => Hold::Ground,
        };
    }

    /// The topic goes to where the pointer is. Near the edge the view goes along.
    pub(super) fn drag_on(&mut self, now: f64) {
        let Hold::Topic(id, _) = &self.pointer.hold else { return };
        let port = &mut self.base.port;
        let (p, k) = (port.under(self.pointer.at), port.view().k);
        port.drift(self.pointer.at, now);
        let at = Point::new(p.x + 16.0 / k, p.y + 18.0 / k);
        self.pointer.dragged = Some(Dragged { id: id.clone(), at, drop: drop_at(&self.layout(), p, id) });
    }

    fn let_go(&mut self, kept: bool) {
        self.base.port.rest();
        let moving = self.moving();
        let (hold, dragged) = (std::mem::take(&mut self.pointer.hold), self.pointer.dragged.take());
        if let (true, Hold::Topic(_, from), Some(Dragged { id, at, drop: Some(drop) })) = (kept, hold, dragged) {
            self.glide.carry(&moving, at.minus(from));
            self.map.move_to(&id, &drop.slot);
        }
    }

    pub(super) fn on_context_menu(&mut self, id: Id<Self>, at: PointerEvent, w: &mut Window, tx: &mut Tx) {
        if let Some(topic) = self.topic_at(Point::new(at.x.into(), at.y.into())) {
            self.map.select(&topic);
        }
        menus::open(self, id, Point::new(at.window_x.into(), at.window_y.into()), w, tx);
    }
}
