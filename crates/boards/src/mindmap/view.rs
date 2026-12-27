//! A mind map on screen, and what it looks like in other notes.

use huangnotes_base::fonts::{NORMAL, T3};
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::menu::At;
use huangnotes_base::ui::{ABOVE, R2, keys, off};
use huangnotes_base::words::plural;
use huangnotes_base::{Id, Window};
use rune::{
    Align, Color, Cursor, Cx, Drag, El, KeyEvent, PointerButton, PointerEvent, Shape, Tx, canvas, el, text, text_input,
};
use serde_json::Value;

use super::layout::{Placed, branch, inner, outer};
use super::looks::look;
use super::moves::hint_for;
use super::pointer::Dragged;
use super::topic::{State, ghost, topic};
use super::{Mindmap, clipboard, editing, keys::on_key, menus, mount};
use crate::board::bars::{along_the_edge, bar, divider, tool, zoom_bar};
use crate::board::part::{act, lies, shell, surface};
use crate::board::picker;
use crate::board::ruler::{Type, ruler};
use crate::board::space::{Point, Rect};
use crate::board::wrap::balance;
use crate::host::Host;

const HELP: &str = "Arrow keys go from topic to topic. Enter adds a topic, Tab one inside, F2 edits, \
                    Space folds. Shift+Tab leaves the map.";
/// All of a large map would be slow to draw.
const MANY: usize = 250;
/// Topics this far outside of the window are drawn as well.
const AROUND: f64 = 300.0;

pub fn field_key(id: Id<Mindmap>) -> String {
    format!("topic-field-{}", id.number())
}

pub fn view(id: Id<Mindmap>, w: &Window, cx: &mut Cx<Window>) -> El {
    let (Some(mindmap), t) = (w.get(id), &w.theme) else { return el() };
    mindmap.base.port.motionless.set(cx.is_reduced_motion());
    let base = shell(id, t)
        .key(format!("mindmap-{}", id.number()))
        .role("group")
        .label(format!("Mind map {}", mindmap.title).trim_end().to_owned())
        .on_mount(move |w: &mut Window, tx: &mut Tx| mount(id, w, tx))
        .on_unmount(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |mindmap, _, _| mindmap.map.commit()))
        // The map is above the field, so that no press lands in that by mistake.
        .child(field(mindmap, id, w))
        .child(ground(mindmap, id).child(map(mindmap, id, t)))
        .child(bars(mindmap, id, t));
    match &mindmap.picker {
        Some(open) => base.portal(ABOVE, picker::view(id, open, t, cx.window_size())),
        None => base,
    }
}

/// Takes the pointer wherever there is no button.
fn ground(mindmap: &Mindmap, id: Id<Mindmap>) -> El {
    let base = el().key("ground").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let base = if mindmap.pointer.grabs() { base.cursor(Cursor::Grabbing) } else { base };
    base.pointer_buttons([PointerButton::Middle])
        .on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
            act(id, w, tx, |mindmap, _, tx| mindmap.on_drag(d, tx));
        })
        .on_secondary_press_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| {
            act(id, w, tx, |mindmap, w, tx| mindmap.on_context_menu(id, at, w, tx));
        })
}

fn field(mindmap: &Mindmap, id: Id<Mindmap>, w: &Window) -> El {
    let (t, place, port) = (&w.theme, mindmap.here(), &mindmap.base.port);
    let (writing, look, at) = (mindmap.writing(), look(place.depth), port.view().to_window(place.rect.corner()));
    let base = text_input(&mindmap.field, mindmap.set.style(place.depth))
        .key(field_key(id))
        .label("Selected topic")
        .description(HELP)
        .read_only(mindmap.readonly)
        .no_focus_ring()
        .instant_changes()
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.field))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |mindmap, _, tx| mindmap.typed(tx.clock()));
        })
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, w, event, tx))
        .on_input_copy(move |w: &mut Window, _, _: &mut Tx| {
            let mindmap = w.get(id).filter(|mindmap| !mindmap.writing())?;
            Some(rune::ClipboardContent::new(clipboard::keep(mindmap.map.topic())))
        })
        .on_input_paste(move |w: &mut Window, content: &rune::ClipboardContent, tx: &mut Tx| {
            let mut taken = false;
            act(id, w, tx, |mindmap, _, tx| {
                taken = !mindmap.writing();
                if taken && !mindmap.readonly {
                    mindmap.paste(content.text(), tx.clock());
                }
            });
            taken
        })
        .on_focus_change(move |w: &mut Window, on, tx: &mut Tx| {
            act(id, w, tx, |mindmap, _, tx| {
                mindmap.focused = on;
                if !on {
                    mindmap.map.commit();
                }
                mindmap.say(tx);
            });
        });
    if !writing {
        // Out of sight, but where the topic is: there the window of an input method opens.
        let size = port.size();
        let inside = |n: f64, room: f64| n.min(room - 24.0).max(0.0) as f32;
        let base = base.absolute(inside(at.x, size.width), inside(at.y, size.height)).size(1.0, 1.0).clip_soft(0.0);
        return base.color(Color::TRANSPARENT).caret(Color::TRANSPARENT, Color::TRANSPARENT).without_field_menu();
    }
    let color = place.topic.color.and_then(|mark| t.marks.get(usize::from(mark) - 1).copied());
    base.absolute(at.x as f32, at.y as f32)
        .size(place.rect.width as f32, place.rect.height as f32)
        .origin(0.0, 0.0)
        .scale(port.view().k as f32)
        .paint_order(1)
        .px(look.x as f32)
        .py(look.y as f32)
        .align(if place.depth == 0 { Align::Center } else { Align::Start })
        .wrap_anywhere()
        .radius(R2)
        .fill(color.unwrap_or(t.page))
        .color(t.ink)
        .caret(t.accent, t.selection())
        .outline(2.0, 1.0, t.accent)
        .spellcheck(Host::of(w).spelling)
}

/// What of the board is in the window, and somewhat more.
fn seen(mindmap: &Mindmap) -> Rect {
    let port = &mindmap.base.port;
    port.seen().grown(AROUND / port.view().k)
}

/// Everything that is moved and scaled with the board.
fn map(mindmap: &Mindmap, id: Id<Mindmap>, t: &Theme) -> El {
    let (layout, here, moving) = (mindmap.layout(), mindmap.here(), mindmap.moving());
    let (writing, seen) = (mindmap.writing(), seen(mindmap));
    let visible = |one: &&Placed| {
        let own = one.id() == here.id();
        !(writing && own) && (layout.topics.len() < MANY || own || one.rect.touches(seen, 0.0))
    };
    let active = mindmap.focused || mindmap.pointer.touched;
    let drawn = |one: &Placed| {
        let state = State { selected: one.id() == here.id(), active, faded: moving.contains(one.id()) };
        topic(t, mindmap, id, one, mindmap.now(one), state)
    };
    let tree = el().key("tree").role("tree").label("Mind map").absolute(0.0, 0.0).size(1.0, 1.0);
    let mut base = surface(mindmap.base.port.view())
        .child(branches(mindmap, t, "branches", |one| !moving.contains(one)))
        .child(tree.children(layout.topics.iter().filter(visible).map(drawn)));
    if let Some(Dragged { at, drop, id }) = mindmap.pointer.dragged() {
        base = base.child(branches(mindmap, t, "branches-faded", |one| moving.contains(one)).opacity(0.32));
        if let Some(hint) = drop.as_ref().and_then(|drop| Some((drop, hint_for(&layout, drop, id)?))) {
            let (drop, hint) = hint;
            let bar = Rect::new(hint.bar.x, hint.bar.y - 1.5, hint.width, 3.0);
            let all = [bar.grown(200.0), hint.parent.grown(8.0)];
            let all = Rect::around(all).unwrap_or(bar);
            let from = Point::new(-all.x, -all.y);
            let shape = hint.curve.shifted(from).fill(Shape::new(), t.accent);
            let shape = shape.rounded_rect(bar.shifted(from).f32(), 1.5, t.accent);
            base = base.child(lies(canvas(shape), all).key("hint").inert());
            if drop.onto {
                let frame = lies(el().radius(R2), hint.parent.grown(3.0)).border(2.0, t.accent);
                base = base.child(frame.key("onto").inert());
            }
        }
        base = base.child(ghost(t, mindmap, &here, Rect::at(*at, here.rect.size())));
    }
    if mindmap.map.bare() && !mindmap.readonly && mindmap.map.draft.as_deref().unwrap_or_default().is_empty() {
        let words = format!(
            "Type to name the topic. {} adds one inside the selected topic, {} one after it.",
            keys::write("Tab"),
            keys::write("Enter")
        );
        let style = Type::App.style(T3, NORMAL);
        let words = balance(&words, 320.0, &ruler(style)).join("\n");
        let hint = text(words).font(style).color(t.ink_3).nowrap().align(Align::Center);
        base = base.child(hint.key("help").absolute(-160.0, here.rect.bottom() as f32 + 18.0).w(320.0).inert());
    }
    base
}

/// The lines to all topics for which `with` is true, in one drawing.
fn branches(mindmap: &Mindmap, t: &Theme, key: &str, with: impl Fn(&str) -> bool) -> El {
    let layout = mindmap.layout();
    let places = layout.topics.iter().map(|one| mindmap.now(one));
    let bounds = Rect::around(places).unwrap_or(layout.bounds).grown(8.0);
    let from = Point::new(-bounds.x, -bounds.y);
    let color = t.page.mix(t.ink_3, 0.7);
    let (seen, many) = (seen(mindmap), layout.topics.len() >= MANY);
    let mut shape = Shape::new();
    for one in layout.topics.iter().filter(|one| with(one.id())) {
        let (Some(parent), Some(side)) = (one.parent.as_ref().and_then(|parent| layout.get(parent)), one.side) else {
            continue;
        };
        let (start, end) = (outer(mindmap.now(parent), side), inner(mindmap.now(one), side));
        if !many || Rect::spanning(start, end).touches(seen, 0.0) {
            shape = branch(start.plus(from), end.plus(from), parent.depth).fill(shape, color);
        }
    }
    lies(canvas(shape), bounds).key(key.to_owned()).a11y_hidden().inert()
}

fn bars(mindmap: &Mindmap, id: Id<Mindmap>, t: &Theme) -> El {
    let topic = mindmap.map.topic();
    let mut tools = Vec::new();
    if !mindmap.readonly {
        let plus = tool(t, "topic-add", "plus", "Add a topic inside", Some("Tab"), false);
        tools.push(plus.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |mindmap, _, tx| mindmap.add(editing::Where::Inside, tx));
        }));
        let key = format!("topic-colour-{}", id.number());
        let colour = tool(t, &key, "palette", "Colour", None, topic.color.is_some());
        tools.push(colour.on_press(move |w: &mut Window, tx: &mut Tx| {
            if let Some(entries) = w.get(id).map(|mindmap| menus::colours(mindmap, id)) {
                w.open_menu(At::Below(key.clone()), entries, tx);
            }
        }));
        let link = tool(t, "topic-link", "link-simple", "Link a note", None, topic.note.is_some());
        tools.push(link.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |mindmap, _, tx| mindmap.ask_link(id, tx));
        }));
        tools.push(divider(t));
        let undo = tool(t, "topic-undo", "arrow-u-up-left", "Undo", Some("Mod+Z"), false);
        let undo = undo.on_press(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |m, _, _| m.map.back()));
        tools.push(off(undo, !mindmap.map.undo.can_undo()));
        let redo = tool(t, "topic-redo", "arrow-u-up-right", "Redo", Some("Mod+Y"), false);
        let redo = redo.on_press(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |m, _, _| m.map.forth()));
        tools.push(off(redo, !mindmap.map.undo.can_redo()));
        tools.push(divider(t));
    }
    let key = format!("topic-more-{}", id.number());
    let more = tool(t, &key, "dots-three", "More", None, false);
    tools.push(more.on_press(move |w: &mut Window, tx: &mut Tx| menus::open_below(id, &key, w, tx)));
    along_the_edge(Some(bar(t, "Topics", tools)), zoom_bar(id, &mindmap.base.port, t))
}

impl Mindmap {
    /// The selected topic in words.
    pub(super) fn spoken(&self) -> String {
        let Placed { topic, depth, hidden, .. } = self.here();
        let inside = match (hidden, topic.children.len()) {
            (0, 0) => String::new(),
            (0, count) => format!("{count} inside"),
            (hidden, _) => format!("{} folded away", plural(hidden as u32, "topic")),
        };
        let text = if topic.text.is_empty() { "No text" } else { &topic.text };
        [text, &format!("step {}", depth + 1), &inside]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What a mind map looks like in a note that shows it.
pub fn preview(content: &Value, w: &Window) -> El {
    super::picture::preview(content, &w.theme)
}
