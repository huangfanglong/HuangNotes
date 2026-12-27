//! What all parts with a board in them have in common: they are moved and scaled, things
//! on them glide, and they know the notes they show.

use huangnotes_base::theme::Theme;
use huangnotes_base::ui::menu::Item;
use huangnotes_base::{Id, Window};
use rune::{El, MagnifyEvent, Tx, WheelEvent, el};

use super::known::{Known, ask};
use super::motion::{Moving, run};
use super::space::{Point, Rect, View};
use super::viewport::Viewport;
use super::way::main_key;
use crate::host::{Host, Where};

pub struct Base {
    pub port: Viewport,
    pub known: Known,
    frames: bool,
    out: Option<Out>,
}

/// Something that leads out of the board.
enum Out {
    Open(String, Where),
    Centre(String),
}

impl Base {
    /// If everything on it would be smaller than `least`, the board opens with its middle.
    pub fn new(least: f64) -> Self {
        Self { port: Viewport::new(least), known: Known::default(), frames: false, out: None }
    }

    /// Opens a note, when `act` is over.
    pub fn open(&mut self, note: &str, place: Where) {
        self.out = Some(Out::Open(note.to_owned(), place));
    }

    /// Shows the connections of a note, when `act` is over.
    pub fn centre(&mut self, note: &str) {
        self.out = Some(Out::Centre(note.to_owned()));
    }
}

pub trait Board: Sized + 'static {
    fn base(&mut self) -> &mut Base;

    /// All there is to see on it.
    fn content(&self) -> Option<Rect>;

    /// What it opens with when all of it would be too small.
    fn middle(&self) -> Point;

    /// Sees to what follows from a change, such as things that have to go elsewhere.
    fn settle(&mut self, now: f64);

    /// Goes on to this moment.
    fn step(&mut self, now: f64);

    fn moves(&self) -> bool;
}

impl<T: Board> Moving for T {
    fn step(&mut self, now: f64) -> bool {
        Board::step(self, now);
        self.moves()
    }

    fn frames(&mut self) -> &mut bool {
        &mut self.base().frames
    }
}

/// Sees to everything that follows from a change of a part.
pub fn settle<T: Board>(id: Id<T>, w: &mut Window, now: f64) {
    let Some(part) = w.get_mut(id) else { return };
    part.settle(now);
    if part.moves() {
        run(id, w);
    }
    ask(id, w);
}

/// Does something with a part that needs the window as well, and sees to what follows.
pub fn act<T: Board>(id: Id<T>, w: &mut Window, tx: &mut Tx, work: impl FnOnce(&mut T, &mut Window, &mut Tx)) {
    if w.lend(id, |part, w| work(part, w, tx)).is_none() {
        return;
    }
    settle(id, w, tx.clock());
    // Whoever opens a note may ask the window for this part, or take it out. So it has to
    // be back in there.
    match w.get_mut(id).and_then(|part| part.base().out.take()) {
        Some(Out::Open(note, place)) => Host::open(w, &note, place, tx),
        Some(Out::Centre(note)) => Host::centre(w, &note, tx),
        None => {}
    }
}

/// Shows everything on the board.
pub fn fit<T: Board>(part: &mut T, now: f64) {
    let all = part.content();
    part.base().port.fit(all, now);
}

/// An item of a menu that does something with a part.
pub fn item<T: Board>(id: Id<T>, label: &str, run: impl Fn(&mut T, &mut Window, &mut Tx) + 'static) -> Item {
    Item::new(label).run(move |w, tx| act(id, w, tx, &run))
}

/// The board itself: as large as there is room, and moved by a wheel and by two fingers.
pub fn shell<T: Board>(id: Id<T>, t: &Theme) -> El {
    let base = el().w_full().grow(1.0).min_h(0.0).fill(t.page).clip_soft(0.0);
    base.on_layout_tx(move |w: &mut Window, rect, tx: &mut Tx| {
        act(id, w, tx, |part, _, _| {
            let (all, middle) = (part.content(), part.middle());
            part.base().port.place(rect, all, middle);
        });
    })
    .on_wheel(move |w: &mut Window, event: WheelEvent, tx: &mut Tx| {
        let at = Point::new(event.x.into(), event.y.into());
        act(id, w, tx, |part, _, _| {
            let port = &mut part.base().port;
            let by = Point::new(event.dx.into(), event.dy.into());
            if main_key(event.mods) && !event.touch {
                port.wheel_zoom(at, -by.y);
            } else if event.mods.shift && by.x == 0.0 {
                port.pan(Point::new(by.y, 0.0));
            } else {
                port.pan(by);
            }
        });
        true
    })
    .on_magnify(move |w: &mut Window, event: MagnifyEvent, tx: &mut Tx| {
        let at = Point::new(event.x.into(), event.y.into());
        act(id, w, tx, |part, _, _| {
            let port = &mut part.base().port;
            // A wheel with Control comes as a pinch: so much for a notch, or for a pixel.
            match event.ticks {
                Some(ticks) if event.wheel => port.wheel_zoom(at, -f64::from(ticks) * 100.0),
                None if event.wheel => port.wheel_zoom(at, -f64::from(event.delta) * 200.0),
                _ => port.pinch(at, 1.0 + f64::from(event.delta)),
            }
        });
        true
    })
}

/// What lies on the board and moves with it.
pub fn surface(view: View) -> El {
    let base = el().key("surface").absolute(0.0, 0.0).size(1.0, 1.0).origin(0.0, 0.0).instant_changes();
    base.offset(view.x as f32, view.y as f32).scale(view.k as f32)
}

/// Puts something on the surface.
pub fn lies(one: El, rect: Rect) -> El {
    one.absolute(rect.x as f32, rect.y as f32).size(rect.width as f32, rect.height as f32)
}
