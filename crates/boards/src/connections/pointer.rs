//! What the pointer and the keys do on a graph.

use huangnotes_base::ui::keys::name;
use huangnotes_base::ui::menu::At;
use huangnotes_base::{Id, Window};
use rune::{Drag, KeyEvent, PointerButton, PointerEvent, Tx};

use super::hit::{dot_at, towards};
use super::{Connections, dot_scale};
use crate::board::part::{Board, act, item};
use crate::board::press::{Press, Step};
use crate::board::space::{Point, Rect};
use crate::board::way::{Way, main_key};
use crate::host::Where;

/// Dots are hit from this many pixels away.
const SLACK: f64 = 5.0;

/// What the press that is held down took hold of.
#[derive(Default)]
enum Hold {
    #[default]
    Nothing,
    /// The view goes along. Let go at once, it selects this note, or none.
    Ground { selects: bool, note: Option<String> },
    /// A dot, by its number.
    Dot(usize),
}

#[derive(Default)]
pub struct Pointer {
    press: Press,
    hold: Hold,
    /// Where it was last, on the board.
    at: Point,
    /// The note under it.
    pub over: Option<String>,
}

impl Pointer {
    /// Whether it has hold of the view and moves it.
    pub fn pans(&self) -> bool {
        self.press.moving() && matches!(self.hold, Hold::Ground { .. })
    }

    /// The dots have changed.
    pub fn forget(&mut self) {
        if matches!(self.hold, Hold::Dot(_)) {
            self.hold = Hold::Nothing;
        }
    }
}

impl Connections {
    /// The number of the dot at a point of the board.
    fn dot_under(&self, at: Point) -> Option<usize> {
        let (field, port) = (self.field.as_ref()?, &self.base.port);
        let k = port.view().k;
        let dots = (0..field.notes.len()).map(|dot| (field.at(dot), field.radii[dot]));
        dot_at(dots, port.under(at), SLACK / k, dot_scale(k) / k)
    }

    fn note_under(&self, at: Point) -> Option<String> {
        let dot = self.dot_under(at)?;
        Some(self.field.as_ref()?.notes[dot].id.clone())
    }

    pub(super) fn on_drag(&mut self, d: &Drag, tx: &mut Tx) {
        let at = Point::new(d.x.into(), d.y.into());
        let before = std::mem::replace(&mut self.pointer.at, at);
        let step = self.pointer.press.step(d);
        match step {
            Step::Down => {
                let primary = tx.button() == PointerButton::Primary;
                let dot = if primary { self.dot_under(at) } else { None };
                let note = dot.and_then(|dot| Some(self.field.as_ref()?.notes[dot].clone()));
                self.pointer.hold = match (dot, note) {
                    (Some(dot), Some(note)) if note.depth > 0 => Hold::Dot(dot),
                    // The one in the middle stays there, so it moves the view like the ground.
                    (_, note) => Hold::Ground { selects: primary, note: note.map(|note| note.id) },
                };
            }
            Step::Start | Step::Move => match self.pointer.hold {
                Hold::Ground { .. } => self.base.port.pan(at.minus(before)),
                Hold::Dot(dot) => self.carry(dot, at, step == Step::Start, tx.clock()),
                Hold::Nothing => {}
            },
            Step::Click => {
                match std::mem::take(&mut self.pointer.hold) {
                    Hold::Ground { selects: true, note } => self.select(note),
                    Hold::Dot(dot) => self.select(self.field.as_ref().map(|field| field.notes[dot].id.clone())),
                    _ => {}
                }
                if d.clicks == 2
                    && tx.button() == PointerButton::Primary
                    && let Some(note) = self.note_under(at)
                {
                    self.base.open(&note, Where::Here);
                }
            }
            // It stays where it was put, and the others come to rest around it.
            Step::Drop | Step::Cancel => {
                self.pointer.hold = Hold::Nothing;
                if let Some(field) = &mut self.field {
                    field.simulation.alpha_target = 0.0;
                }
            }
            Step::Nothing => {}
        }
        self.say(tx);
    }

    fn carry(&mut self, dot: usize, at: Point, first: bool, now: f64) {
        let (p, still) = (self.base.port.under(at), self.base.port.motionless.get());
        if first {
            self.finish_glide();
        }
        let Some(field) = &mut self.field else { return };
        if first && !still {
            // The others only make room, so this comes to rest within a second.
            let simulation = &mut field.simulation;
            (simulation.alpha_decay, simulation.alpha, simulation.alpha_target) = (0.09, 0.15, 0.15);
            self.ticked = Some(now);
        }
        field.simulation.bodies[dot].hold(p);
        (self.moved, self.drawn) = (self.moved + 1, self.drawn + 1);
    }

    fn command(&mut self, id: Id<Self>, event: &KeyEvent, w: &mut Window, tx: &mut Tx) -> bool {
        let key = name(&event.key).unwrap_or_default();
        let way = Way::of(&event.key).filter(|_| !event.mods.alt);
        if event.key == rune::Key::ContextMenu || (key == "F10" && event.mods.shift) {
            // From the keyboard it is about the selected note.
            let at = self.selected_at().map(|rect| Point::new(rect.x, rect.bottom()));
            if let (Some(note), Some(at)) = (self.selected.clone(), at) {
                open_menu(self, id, note, self.base.port.outside(at), w, tx);
            }
            return true;
        }
        match (&key[..], self.selected.clone(), way) {
            (_, now, Some(way)) => {
                let Some(field) = &self.field else { return false };
                let from = now.and_then(|now| field.notes.iter().position(|note| note.id == now));
                let places = (0..field.notes.len()).map(|dot| field.at(dot));
                let next = from.map_or(Some(0), |from| towards(places, field.at(from), way));
                let note = next.and_then(|next| field.notes.get(next)).map(|note| note.id.clone());
                if note.is_some() {
                    self.select(note);
                    if let Some(rect) = self.selected_at() {
                        self.base.port.show(rect, tx.clock(), false);
                    }
                }
            }
            ("Enter", Some(note), _) => {
                let place = if main_key(event.mods) { Where::Beside } else { Where::Here };
                self.base.open(&note, place);
            }
            ("Escape", Some(_), _) => self.select(None),
            _ => return false,
        }
        true
    }

    /// The selected dot with some room around it.
    fn selected_at(&self) -> Option<Rect> {
        let (field, selected) = (self.field.as_ref()?, self.selected.as_ref()?);
        let dot = field.notes.iter().position(|note| note.id == *selected)?;
        let at = field.at(dot);
        Some(Rect::new(at.x - 40.0, at.y - 40.0, 80.0, 80.0))
    }

    pub(super) fn on_context_menu(&mut self, id: Id<Self>, at: PointerEvent, w: &mut Window, tx: &mut Tx) {
        if let Some(note) = self.note_under(Point::new(at.x.into(), at.y.into())) {
            self.select(Some(note.clone()));
            let window = Point::new(at.window_x.into(), at.window_y.into());
            open_menu(self, id, note, window, w, tx);
        }
    }
}

fn open_menu(part: &Connections, id: Id<Connections>, note: String, at: Point, w: &mut Window, tx: &mut Tx) {
    let open = |label: &str, place: Where| {
        let note = note.clone();
        item(id, label, move |part: &mut Connections, _, _| part.base.open(&note, place))
    };
    let (open, beside) = (open("Open", Where::Here), open("Open beside", Where::Beside));
    let middle = note == part.note;
    let centre = item(id, "Centre here", move |part: &mut Connections, _, _| part.base.centre(&note));
    let entries = vec![
        open.icon("arrow-right").shortcut(Some("Enter")).into(),
        beside.icon("square-split-horizontal").shortcut(Some("Mod+Enter")).into(),
        centre.icon("target").off(middle).into(),
    ];
    w.open_menu(At::Point(at.x as f32, at.y as f32), entries, tx);
}

/// True if the key was a command.
pub fn on_key(id: Id<Connections>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mut taken = false;
    act(id, w, tx, |part, w, tx| {
        let all = part.content();
        taken = part.base.port.key(event, all, tx.clock()) || part.command(id, event, w, tx);
        part.say(tx);
    });
    taken
}

/// The pointer is somewhere else over the graph, or no longer over it.
pub fn on_move(id: Id<Connections>, w: &mut Window, at: Option<PointerEvent>, tx: &mut Tx) {
    let Some(part) = w.get(id) else { return };
    let over = at.and_then(|at| part.note_under(Point::new(at.x.into(), at.y.into())));
    // While something is dragged, it is about that.
    if part.pointer.over == over || part.pointer.press.moving() {
        tx.live_only();
        return;
    }
    act(id, w, tx, |part, _, tx| {
        part.pointer.over.clone_from(&over);
        part.point_at(over, tx.clock());
    });
}
