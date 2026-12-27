//! A relation map on screen.

use huangnotes_base::fonts::{NORMAL, T3, T4, heading, ui};
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{ABOVE, R2, off};
use huangnotes_base::{Id, Window};
use rune::shape::StrokeStyle;
use rune::{
    Align, Color, Cursor, Cx, El, KeyEvent, LineCap, PayloadHover, PayloadHoverPhase, PointerEvent, Shape, Tx, canvas,
    col, el, row, text, text_input,
};

use super::cards::{TEXT, text_style};
use super::items::{Items, Line, between, towards};
use super::keys::on_key;
use super::plan::Axis;
use super::pointer::{on_move, takes_presses};
use super::{RelationMap, card, mount};
use crate::board::bars::{along_the_edge, bar, divider, tool, word_button, zoom_bar};
use crate::board::part::{act, lies, shell, surface};
use crate::board::picker::{self, Anchor};
use crate::board::routes::Route;
use crate::board::space::{Point, Rect};
use crate::host::Host;

const HELP: &str = "Relation map. Tab goes from card to card, arrow keys move them, Enter opens a note.";
/// How far the lines reach beyond their curves, with their arrows.
const AROUND: f64 = 12.0;

/// What has the keyboard when nothing on the map has it.
pub fn board_key(id: Id<RelationMap>) -> String {
    format!("map-board-{}", id.number())
}

pub fn field_key(id: Id<RelationMap>) -> String {
    format!("map-text-{}", id.number())
}

pub fn view(id: Id<RelationMap>, w: &Window, cx: &mut Cx<Window>) -> El {
    let (Some(map), t) = (w.get(id), &w.theme) else { return el() };
    map.base.port.motionless.set(cx.is_reduced_motion());
    let items = map.items();
    let base = shell(id, t)
        .key(format!("map-{}", id.number()))
        .on_mount(move |w: &mut Window, tx: &mut Tx| mount(id, w, tx))
        .on_unmount(move |w: &mut Window, tx: &mut Tx| finish_text(id, w, tx))
        .child(board(map, id, w, &items))
        .children(items.is_empty().then(|| message(t)))
        .child(bars(map, id, t, &items));
    match &map.picker {
        Some(open) => base.portal(ABOVE, picker::view(id, open, t, cx.window_size())),
        None => base,
    }
}

fn finish_text(id: Id<RelationMap>, w: &mut Window, tx: &mut Tx) {
    act(id, w, tx, |map, _, _| {
        map.map.finish_text();
    });
}

/// Takes the pointer and the keys for everything on the map.
fn board(map: &RelationMap, id: Id<RelationMap>, w: &Window, items: &Items) -> El {
    let (t, readonly) = (&w.theme, map.readonly);
    let base = el().key(board_key(id)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let label = if map.title.is_empty() { HELP.to_owned() } else { format!("{}. {HELP}", map.title) };
    let base = base.role("application").label(label).focusable(true).tab_index(-1).no_focus_ring();
    let base = match map.pointer.grabs() {
        true => base.cursor(Cursor::Grabbing),
        false if map.pointer.draws() => base.cursor(Cursor::Crosshair),
        false => base,
    };
    let base = if map.pointer.dropping { base.outline(2.0, -2.0, t.accent) } else { base };
    takes_presses(base, id)
        .on_pointer_move_local(move |w: &mut Window, at: PointerEvent, tx: &mut Tx| on_move(id, w, Some(at), tx))
        .on_hover_change(move |w: &mut Window, on, tx: &mut Tx| {
            if !on {
                on_move(id, w, None, tx);
            }
        })
        .on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, w, event, tx))
        .accepts_payload(move |w: &Window, payload| !readonly && !Host::notes_in(w, payload).is_empty())
        .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _: &mut Tx| {
            if let Some(map) = w.get_mut(id) {
                map.pointer.dropping = hover.phase() != PayloadHoverPhase::Leave;
            }
        })
        .on_payload_drop(move |w: &mut Window, payload, at: PointerEvent, tx: &mut Tx| {
            let notes = Host::notes_in(w, payload);
            act(id, w, tx, |map, _, tx| {
                map.pointer.dropping = false;
                let to = map.base.port.under(Point::new(at.x.into(), at.y.into()));
                map.add_notes(&notes, to, tx.clock());
            });
        })
        .child(on_board(map, id, w, items))
}

/// Everything that is moved and scaled with the board.
fn on_board(map: &RelationMap, id: Id<RelationMap>, w: &Window, items: &Items) -> El {
    let t = &w.theme;
    let lines = items.lines(|id, rect| map.now(id, rect));
    let cards = items.cards.iter().map(|one| card::card(w, map, id, one, map.now(&one.id, one.rect)));
    let texts = items.texts.iter().map(|one| {
        let at = map.now(&one.id, one.rect);
        if one.open { field(map, id, w, at) } else { card::words(t, map, id, one, at) }
    });
    surface(map.base.port.view())
        .children(relations(map, t, &lines))
        .children(cards)
        .children(texts)
        .children(lines.iter().map(|line| card::relation(t, map, id, items, line)))
        .children(above(map, t, items))
}

/// The field of a text that is being written.
fn field(map: &RelationMap, id: Id<RelationMap>, w: &Window, at: Rect) -> El {
    let t = &w.theme;
    lies(text_input(&map.field, text_style()), at)
        .key(field_key(id))
        .label("Text on the map")
        .no_focus_ring()
        .instant_changes()
        .px(TEXT.width as f32)
        .py(TEXT.height as f32)
        .wrap_anywhere()
        .radius(R2)
        .fill(t.page)
        .color(t.ink)
        .caret(t.accent, t.selection())
        .outline(2.0, 1.0, t.accent)
        .spellcheck(Host::of(w).spelling)
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.field))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |map, _, _| map.map.write(&map.field.text));
        })
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let mut taken = false;
            act(id, w, tx, |map, _, tx| taken = map.while_writing(event, tx));
            taken
        })
        .on_focus_change(move |w: &mut Window, on, tx: &mut Tx| {
            if !on {
                finish_text(id, w, tx);
            }
        })
}

/// The lines between the cards, below them, in one drawing.
fn relations(map: &RelationMap, t: &Theme, lines: &[Line]) -> Option<El> {
    let bounds = Rect::around(lines.iter().map(|line| line.route.bounds()))?.grown(AROUND);
    let from = Point::new(-bounds.x, -bounds.y);
    let mut shape = Shape::new();
    for line in lines {
        let picked = map.map.relation == line.edge.id;
        let over = map.pointer.over == line.edge.id;
        let (color, width) = match (picked, over) {
            (true, _) => (t.accent, 2.0),
            (_, true) => (t.ink, 1.5),
            _ => (t.ink_3, 1.5),
        };
        shape = drawn(line.route, shape, from, width, color);
    }
    Some(lies(canvas(shape), bounds).key("relations").a11y_hidden().inert())
}

fn drawn(route: Route, shape: Shape, by: Point, width: f32, color: Color) -> Shape {
    let style = StrokeStyle::new().with_cap(LineCap::Butt);
    route.tip(shape.stroke_path_styled(&route.path(by), width, &style, color), by, 9.0, color)
}

/// What shows only while something is dragged.
fn above(map: &RelationMap, t: &Theme, items: &Items) -> Vec<El> {
    let guides = map.pointer.guides.iter().map(|guide| {
        let (at, from, length) = (guide.at - 0.5, guide.from, guide.to - guide.from);
        let rect = match guide.axis {
            Axis::X => Rect::new(at, from, 1.0, length),
            Axis::Y => Rect::new(from, at, length, 1.0),
        };
        lies(el().fill(t.accent), rect).paint_order(2).inert()
    });
    let mut out: Vec<El> = guides.collect();
    if let Some(frame) = map.pointer.frame {
        let frame = lies(el().fill(t.accent.alpha(0.09)).border(1.0, t.accent), frame);
        out.push(frame.key("frame").paint_order(2).inert());
    }
    let route = map.pointer.reach.as_ref().and_then(|reach| {
        let place = |id: &str| items.card(id).map(|card| map.now(id, card.rect));
        let from = place(&reach.from)?;
        match reach.over.as_deref().and_then(place) {
            Some(to) => between(from, to, 0.0),
            None => towards(from, reach.to),
        }
    });
    if let Some(route) = route {
        let bounds = route.bounds().grown(AROUND);
        let shape = drawn(route, Shape::new(), Point::new(-bounds.x, -bounds.y), 2.0, t.accent);
        out.push(lies(canvas(shape), bounds).key("reach").paint_order(2).inert());
    }
    out
}

fn message(t: &Theme) -> El {
    let words = "Add notes with the button below, or drag them here from the tree. To relate two of them, drag \
                 from the edge of one card to the other.";
    let title = text("This map is empty").font(heading(T4)).color(t.ink).role("heading").level(2);
    let words = text(words).font(ui(T3, NORMAL)).color(t.ink_2).wrap().align(Align::Center);
    let lines = col().items_center().gap(8.0).w_full().max_w(400.0).child(title).child(words);
    // Somewhat above the middle.
    let above = el().h_frac(0.38);
    let base = col().key("message").pin(Some(24.0), Some(0.0), Some(24.0), Some(0.0)).items_center();
    base.child(above).child(row().w_full().justify_center().child(lines)).inert()
}

fn bars(map: &RelationMap, id: Id<RelationMap>, t: &Theme, items: &Items) -> El {
    let tools = (!map.readonly).then(|| {
        let add_key = format!("map-add-{}", id.number());
        let own = add_key.clone();
        let add = word_button(t, &add_key, Some("plus"), "Add notes");
        let add = add.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |map, _, tx| map.ask_notes(Anchor::Above(own.clone()), None, tx));
        });
        let text = tool(t, "map-text", "text-aa", "Add a text", None, false);
        let text = text.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |map, _, tx| {
                let at = map.base.port.centre();
                map.write(|map| map.add_text(at), tx);
            });
        });
        let frame = tool(t, "map-frame", "selection-all", "Select with a frame", Some("Shift"), map.pointer.framing);
        let frame = frame.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |map, _, _| map.pointer.framing = !map.pointer.framing);
        });
        let tidy = off(word_button(t, "map-tidy", None, "Tidy up"), items.cards.len() < 2);
        let tidy = tidy.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |map, _, tx| map.tidy_up(tx.clock()));
        });
        let step = |key: &str, icon: &str, label: &str, keys: &str, forth: bool, can: bool| {
            let button = off(tool(t, key, icon, label, Some(keys), false), !can);
            button.on_press(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |map, _, _| map.step(forth)))
        };
        let undo = step("map-undo", "arrow-u-up-left", "Undo", "Mod+Z", false, map.map.undo.can_undo());
        let redo = step("map-redo", "arrow-u-up-right", "Redo", "Mod+Y", true, map.map.undo.can_redo());
        bar(t, "Map", [add, text, frame, tidy, divider(t), undo, redo])
    });
    along_the_edge(tools, zoom_bar(id, &map.base.port, t))
}
