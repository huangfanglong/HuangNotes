//! A graph on screen.

use std::rc::Rc;

use huangnotes_base::theme::Theme;
use huangnotes_base::{Id, Window};
use rune::{Cursor, Cx, Drag, El, KeyEvent, PointerButton, PointerEvent, Tx, col, el, row};

use super::frame::{legend, message, panel, what_is_shown};
use super::pointer::{on_key, on_move};
use super::{Choice, Connections, Known, mount, unmount};
use crate::board::bars::zoom_bar;
use crate::board::links::Connection;
use crate::board::names::name;
use crate::board::part::{act, shell};

/// Below this width the panel gets a place of its own.
const NARROW: f64 = 560.0;

pub fn board_key(id: Id<Connections>) -> String {
    format!("graph-board-{}", id.number())
}

pub fn view(id: Id<Connections>, w: &Window, cx: &mut Cx<Window>) -> El {
    let (Some(part), t) = (w.get(id), &w.theme) else { return el() };
    let start = Choice::default();
    let choice = if w.has::<Choice>() { w.the::<Choice>() } else { &start };
    part.base.port.motionless.set(cx.is_reduced_motion());
    let size = part.base.port.size();
    let narrow = size.width < NARROW;

    let panel = panel(t, part, id, choice.steps).map(|panel| {
        let most = if narrow { size.height * 0.46 } else { size.height - 76.0 };
        let base = if narrow { panel } else { panel.w(296.0) };
        base.max_h(most.max(0.0) as f32)
    });
    let top = if narrow { col().gap(12.0) } else { row().justify_between().gap(12.0) };
    let top = top.items_start().pin(Some(12.0), Some(12.0), Some(12.0), None);
    let more = part.known.as_ref().is_some_and(|known| known.graph.more);
    let bottom = row().pin(Some(12.0), None, Some(12.0), Some(12.0)).items_end().justify_between().gap(12.0);
    shell(id, t)
        .key(format!("graph-{}", id.number()))
        .on_mount(move |w: &mut Window, tx: &mut Tx| mount(id, w, tx))
        .on_unmount(move |w: &mut Window, _: &mut Tx| unmount(id, w))
        .child(board(part, id, t))
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(1.0).fill(t.line).inert())
        .children(message(t, part, id, choice.tree))
        .child(top.child(what_is_shown(t, choice)).children(panel))
        .child(bottom.child(legend(t, choice.tree, more, narrow)).child(zoom_bar(id, &part.base.port, t)))
        .children(part.known.as_ref().map(list))
}

/// Takes the pointer and the keys.
fn board(part: &Connections, id: Id<Connections>, t: &Theme) -> El {
    let first = part.known.as_ref().and_then(|known| known.graph.nodes.first());
    let label = format!(
        "Connections of {}. Arrow keys go from note to note, Enter opens one.",
        first.map_or("this note", name)
    );
    let base = el().key(board_key(id)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let base = base.role("application").label(label).focusable(true).focus_ring(2.0, -2.0, t.accent);
    let base = match part.pointer.pans() {
        true => base.cursor(Cursor::Grabbing),
        false if part.pointer.over.is_some() => base.cursor(Cursor::Pointer),
        false => base,
    };
    let view = part.base.port.view();
    // While the view only moves, all of it stays as it was drawn.
    let version = (part.drawn, view.k.to_bits(), t.dark, t.accent_name);
    let scene = rune::memo(format!("graph-scene-{}", id.number()), version, || part.scene(t));
    let surface = el().key("surface").absolute(0.0, 0.0).size(1.0, 1.0).instant_changes();
    base.pointer_buttons([PointerButton::Middle])
        .on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
            act(id, w, tx, |part, _, tx| part.on_drag(d, tx));
        })
        .on_secondary_press_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| {
            act(id, w, tx, |part, w, tx| part.on_context_menu(id, at, w, tx));
        })
        .on_pointer_move_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| on_move(id, w, Some(at), tx))
        .on_hover_change(move |w: &mut Window, on, tx: &mut Tx| {
            if !on {
                on_move(id, w, None, tx);
            }
        })
        .on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, w, event, tx))
        .on_focus_change(move |w: &mut Window, on, tx: &mut Tx| {
            act(id, w, tx, |part, _, tx| {
                part.focused = on;
                part.drawn += 1;
                part.say(tx);
            });
        })
        .child(surface.offset(view.x as f32, view.y as f32).child(scene))
}

/// The same in words, for those who can't see the lines.
fn list(known: &Rc<Known>) -> El {
    rune::memo("graph-in-words", Rc::as_ptr(known) as usize, || {
        let notes = known.graph.nodes.iter().map(|note| {
            let all: Vec<String> = known.of(&note.id).iter().map(Connection::sentence).collect();
            let words = if all.is_empty() { name(note).into() } else { format!("{}: {}", name(note), all.join(", ")) };
            el().role("listitem").label(words).size(1.0, 1.0)
        });
        let base = el().role("list").label("Notes and their connections").absolute(0.0, 0.0).size(1.0, 1.0);
        base.clip_soft(0.0).inert().children(notes)
    })
}
