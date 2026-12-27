//! Both edges of a text. Nothing shows until the pointer comes near one, which can then
//! be dragged to change the width of the page. For the keyboard there is the slider
//! under Aa.

use std::cell::Cell;

use huangnotes_base::fonts::{NORMAL, T2, ui};
use huangnotes_base::look::{Look, MEASURE, Measure, OwnLook};
use huangnotes_base::tasks::{Timer, ms};
use huangnotes_base::types::Kind;
use huangnotes_base::ui::R2;
use huangnotes_base::{Id, Window, attempt, with};
use rune::{Align, Cursor, Drag, El, Key, KeyEvent, Live, Phase, PointerEvent, Side as Place, Tx, col, el, text};

use crate::state::library::{self, one};
use crate::state::session::{self, Session, set_look};
use crate::state::settings::change;
use crate::views::note::gutter;
use crate::views::shell::page_width;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Nobody finds a line that shows only once the pointer is right on it. So it shows from
/// a little inside the text to well outside of it, for everyone who doesn't just hurry
/// past, and stays for a moment. Distances are in pixels, times in milliseconds; the last
/// is for a pointer that somebody left there.
const INSIDE: f32 = 6.0;
const OUTSIDE: f32 = 56.0;
const SHOW: u64 = 50;
const HIDE: u64 = 300;
const REST: u64 = 2500;

struct Held {
    /// How wide the text was when somebody took hold of its edge.
    width: f32,
    look: Look,
    /// Nothing until it has moved. A click, or the first of two, is no change.
    measure: Option<Measure>,
}

pub struct Edges {
    session: Id<Session>,
    /// How much of the page is on screen.
    height: Cell<f32>,
    /// The edge that the pointer is near. Its line shows, and can be dragged.
    near: Option<Side>,
    next: Option<Side>,
    turn: Timer,
    rest: Timer,
    /// Height of the pointer, for the grip, and where it is in the window.
    y: Live<[f32; 2]>,
    at: [f32; 2],
    held: Option<Held>,
    hint: Timer,
    /// Words beside the pointer.
    says: Option<(String, [f32; 2])>,
}

impl Edges {
    pub fn new(session: Id<Session>) -> Self {
        Self {
            session,
            height: Cell::new(0.0),
            near: None,
            next: None,
            turn: Timer::default(),
            rest: Timer::default(),
            y: Live::new([0.0, 0.0]),
            at: [0.0, 0.0],
            held: None,
            hint: Timer::default(),
            says: None,
        }
    }

    fn quiet(&mut self) {
        self.hint.stop();
        self.says = None;
    }
}

/// Turns to another edge, or away from both, after a while.
fn turn(w: &mut Window, id: Id<Edges>, to: Option<Side>, after: u64) {
    let Some(edges) = w.get_mut(id) else { return };
    edges.rest.stop();
    if std::mem::replace(&mut edges.next, to) == to {
        return;
    }
    edges.turn.set(ms(after), async move {
        with(move |w, _| {
            if let Some(edges) = w.get_mut(id) {
                edges.near = to;
            }
        })
        .await;
    });
}

fn on_move(w: &mut Window, id: Id<Edges>, at: PointerEvent, tx: &mut Tx) {
    let Some(edges) = w.get_mut(id) else { return };
    let grip = (at.y - 26.0).clamp(12.0, (at.h - 64.0).max(12.0));
    edges.y.set([0.0, grip]);
    edges.at = [at.window_x, at.window_y];
    tx.live_only();
    // A finger scrolls, and a pressed button selects text.
    if at.touch() || at.pressing || edges.held.is_some() {
        return;
    }
    let owner = edges.session;
    let Some(session) = w.get(owner) else { return };
    let gutter = gutter(&session.look(w), at.w);
    let beside = |distance: f32| (-INSIDE..=OUTSIDE).contains(&distance);
    let side = match at.x {
        x if beside(gutter - x) => Some(Side::Left),
        x if beside(x - (at.w - gutter)) => Some(Side::Right),
        _ => None,
    };
    turn(w, id, side, if side.is_some() { SHOW } else { HIDE });
    if side.is_some()
        && let Some(edges) = w.get(id)
    {
        edges.rest.set(ms(REST), async move { with(move |w, _| turn(w, id, None, 0)).await });
    }
}

/// Lets a page notice the pointer near the edges of its text.
pub fn watch(page: El, id: Id<Edges>) -> El {
    page.on_layout(move |w: &mut Window, area: [f32; 4]| {
        if let Some(edges) = w.get(id) {
            edges.height.set(area[3]);
        }
    })
    .on_pointer_move_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| on_move(w, id, at, tx))
    .on_hover_change(move |w: &mut Window, over: bool, _: &mut Tx| {
        if !over {
            turn(w, id, None, HIDE);
        }
    })
    // Whoever writes looks at the words.
    .on_key_preview(move |w: &mut Window, event: &KeyEvent, _: &mut Tx| {
        let held = w.get(id).is_some_and(|edges| edges.held.is_some());
        if held && event.key == Key::Escape {
            return false;
        }
        turn(w, id, None, 0);
        false
    })
}

pub fn follow(w: &mut Window, id: Id<Edges>) {
    // The words go with the line that they are about.
    if let Some(edges) = w.get_mut(id)
        && edges.held.is_none()
        && edges.near.is_none()
        && edges.says.is_some()
    {
        edges.quiet();
    }
}

fn on_drag(w: &mut Window, id: Id<Edges>, side: Side, drag: &mut Drag) {
    let Some(owner) = w.get(id).map(|edges| edges.session) else { return };
    let page = page_width(w);
    if drag.phase == Phase::Down {
        let Some(look) = w.get(owner).map(|session| session.look(w)) else { return };
        if let Some(edges) = w.get_mut(id) {
            edges.quiet();
            edges.held = Some(Held { width: look.text_width(page), look, measure: None });
        }
        return;
    }
    let Some(edges) = w.get_mut(id) else { return };
    if drag.phase == Phase::Up {
        let held = edges.held.take();
        edges.quiet();
        if let Some(session) = w.get_mut(owner) {
            session.trying = None;
        }
        if let Some(measure) = held.and_then(|held| held.measure).filter(|_| !drag.cancelled()) {
            keep(w, owner, measure);
        }
        return;
    }
    let Some(held) = &mut edges.held else { return };
    let moved = if side == Side::Left { -drag.dx } else { drag.dx };
    if held.measure.is_none() && moved.abs() < 3.0 {
        return;
    }
    // The text stays in the middle, so its other edge moves as well.
    let measure = held.look.measure_for(held.width + 2.0 * moved, page);
    held.measure = Some(measure);
    let words = match measure {
        Measure::Full => "Full width".into(),
        Measure::Characters(n) => format!("{} characters", n.round()),
    };
    edges.says = Some((words, drag.window_point()));
    if let Some(session) = w.get_mut(owner) {
        session.trying = Some(OwnLook { measure: Some(measure), ..OwnLook::default() });
    }
}

/// The width is for this note, as under Aa. The first time it can go on to all others.
fn keep(w: &mut Window, id: Id<Session>, measure: Measure) {
    let measure = match measure {
        Measure::Characters(n) => Measure::Characters(n.round()),
        Measure::Full => Measure::Full,
    };
    let Some(session) = w.get(id) else { return };
    let first = session.meta.look().measure.is_none();
    let is_book = session.kind() == Some(Kind::Book);
    let book = session.path().iter().find(|crumb| crumb.kind == Kind::Book).cloned();
    set_look(w, id, |own| own.measure = Some(measure));
    if !first {
        return;
    }
    let text = format!("Only this {} has the new page width.", if is_book { "book" } else { "note" });
    let label = if book.is_some() { "Use it for the whole book" } else { "Use it for all notes" };
    w.offer(text, label, move |w, _| {
        let Some(book) = book.clone() else {
            change(w, |all| all.measure = measure);
            set_look(w, id, |own| own.measure = None);
            return;
        };
        attempt(async move {
            let look = OwnLook { measure: Some(measure), ..OwnLook::read(book.look.as_ref()) };
            library::set_meta(&book.id, one("look", look.write())).await?;
            session::load(id).await?;
            with(move |w, _| set_look(w, id, |own| own.measure = None)).await;
            Ok(())
        });
    });
}

/// Says what the line is for, once the pointer rests on it.
fn explain(w: &mut Window, id: Id<Edges>, over: bool) {
    let Some(edges) = w.get(id).filter(|edges| edges.held.is_none()) else { return };
    let own = w.get(edges.session).is_some_and(|session| session.meta.look().measure.is_some());
    let Some(edges) = w.get_mut(id) else { return };
    edges.rest.stop();
    if !over {
        edges.quiet();
        return;
    }
    edges.hint.set(ms(700), async move {
        with(move |w, _| {
            let Some(edges) = w.get_mut(id).filter(|edges| edges.near.is_some()) else { return };
            let back = if own { "\nDouble-click: back to the default" } else { "" };
            edges.says = Some((format!("Drag to change the page width{back}"), edges.at));
        })
        .await;
    });
}

fn line(w: &Window, id: Id<Edges>, edges: &Edges, side: Side, gutter: f32) -> El {
    let t = &w.theme;
    let (held, near) = (edges.held.is_some(), edges.near == Some(side));
    let ink = if held { t.accent } else { t.line_strong };
    let rule = el().pin(Some(11.0), Some(8.0), None, Some(8.0)).w(2.0).radius(1.0).fill(ink).group_fill(t.accent);
    let grip = el().absolute(9.0, 0.0).size(6.0, 52.0).radius(3.0).fill(ink).group_fill(t.accent);
    let grip = grip.live_offset(&edges.y);
    // From 6 to 30 pixels beside the text. A selection may begin right before its first
    // letter.
    let away = Some(gutter - 30.0);
    let (left, right) = if side == Side::Left { (away, None) } else { (None, away) };
    let name = if side == Side::Left { "edge-left" } else { "edge-right" };
    let base = el()
        .key(name)
        .pin(left, Some(0.0), right, Some(0.0))
        .w(24.0)
        .a11y_hidden()
        .opacity(if held || near { 1.0 } else { 0.0 })
        .child(rule)
        .child(grip);
    if !held && !near {
        return base.inert();
    }
    base.hover_group()
        .cursor(Cursor::ResizeEw)
        .preserve_focus_on_press(true)
        .on_hover_change(move |w: &mut Window, over: bool, _: &mut Tx| explain(w, id, over))
        .on_drag(move |w: &mut Window, drag: &mut Drag, _: &mut Tx| on_drag(w, id, side, drag))
        .on_double_press(move |w: &mut Window| {
            if let Some(session) = w.get(id).map(|edges| edges.session) {
                set_look(w, session, |own| own.measure = None);
            }
        })
}

/// The lines, and what is said beside the pointer: the first thing in what scrolls.
pub fn view(w: &Window, id: Id<Edges>, look: &Look, width: f32) -> Option<El> {
    // On a small page the text takes all there is, and there is nothing to choose.
    let edges = w.get(id).filter(|_| look.widest(width) > MEASURE.0)?;
    let t = &w.theme;
    let gutter = gutter(look, width);
    let says = edges.says.as_ref().map(|(words, [x, y])| {
        let lines = words.split('\n').map(|line| text(line.to_owned()).font(ui(T2, NORMAL)).color(t.page));
        let box_ = col().px(9.0).py(5.0).radius(R2).fill(t.ink).children(lines).a11y_hidden().inert();
        box_.anchored_rect([*x, *y, 0.0, 0.0], Place::Bottom, Align::Center, 20.0)
    });
    let all = el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(edges.height.get()).key("edges");
    let all = all.child(line(w, id, edges, Side::Left, gutter)).child(line(w, id, edges, Side::Right, gutter));
    // It stays with what is on screen while the text scrolls under it.
    Some(el().w_full().h(0.0).sticky_top(0.0).paint_order(1).child(all.children(says)))
}
