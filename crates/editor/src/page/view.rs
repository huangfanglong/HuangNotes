//! The page of an open text, as an element.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{ABOVE, R2};
use huangnotes_base::{Id, Window};
use rune::{Cursor, Cx, Cycle, Drag, El, KeyEvent, LoopSpec, Tx, el, text};

use super::act;
use super::block::{Block, Rect};
use super::draw::{Draw, Layers, selected};
use super::flow::Flow;
use super::hand::Frame;
use super::shown::More;
use super::text::{Over, Text, Tone, set_rest};
use super::{bars, lists, margin, media, menu, paste, peek};
use crate::host::host;
use crate::model::Kind;
use crate::select::Selection;

/// The caret is there for half a second and gone for the other half.
const BLINK: Cycle = Cycle {
    period: 1.06,
    phase: 0.0,
    stops: &[(0.0, 1.0), (0.5, 1.0), (0.501, 0.0), (0.999, 0.0), (1.0, 1.0)],
    still: 1.0,
    fps: 4.0,
};

fn at(rect: Rect) -> El {
    el().absolute(rect.x, rect.y).size(rect.w, rect.h)
}

/// The part of the page that is drawn: what is in sight, and as much again on both sides.
fn drawn(text: &Text, window: f32) -> (f32, f32) {
    let top = -text.place.y;
    ((top - window * 0.8).max(0.0), top + window * 1.8)
}

/// What a page has to know of the window around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// The height of the window, and the part of it in which the page is scrolled.
    window: f32,
    sight: Rect,
    scale: f32,
    /// Whether the window is the one in use.
    in_front: bool,
}

impl Around {
    /// `within` is the key of what scrolls the page.
    pub fn of(cx: &mut Cx<Window>, within: &str) -> Self {
        let (wide, window) = cx.window_size();
        let sight = cx.layout(within).map(|[x, y, w, h]| Rect::new(x, y, w, h));
        let sight = sight.unwrap_or(Rect::new(0.0, 0.0, wide, window));
        Self { window, sight, scale: cx.env().scale, in_front: cx.window_focused() }
    }
}

/// The page, as wide as `page`. `within` is the key of what scrolls it.
pub fn view(id: Id<Text>, w: &Window, cx: &mut Cx<Window>, page: f32, within: &str) -> El {
    show(id, w, &Around::of(cx, within), page, within)
}

/// The same for a place where there is only the window, such as a row of a long list.
pub fn show(id: Id<Text>, w: &Window, around: &Around, page: f32, within: &str) -> El {
    let Some(part) = w.get(id) else { return el() };
    let t = &w.theme;
    if part.is_unknown() {
        let words = "This note holds something this version of HuangNotes doesn’t know. It is left as it is so that nothing gets lost. Update HuangNotes to open it.";
        let words = text(words).font(ui(T3, NORMAL)).color(t.ink_2).wrap().max_w(460.0);
        return el().key(part.key()).w(page).px(24.0).py(40.0).center().child(words);
    }
    let setting = &part.setting;
    let window = around.window;
    part.sight.set(around.sight);
    part.in_front.set(around.in_front);
    let scene = setting.in_book.then(|| Rc::from(setting.scene_break.as_str()));
    let language = setting.language.as_deref().map(Rc::from);
    let mut frame = Frame::new(&setting.look, page, window, around.scale, t.dark, scene, language);
    if let Some(own) = &setting.part {
        (frame.first_note, frame.hand.deeper) = (own.first_note, own.deeper);
    }
    let frame = Rc::new(frame);
    let height = host(w).height;
    let embed = |note: &str, width: f32| {
        let height = height(w, note, width - 2.0) + 2.0;
        part.embeds.borrow_mut().insert(note.to_owned(), (width, height));
        height
    };
    let changed = |note: &str, (wide, high): (f32, f32)| height(w, note, wide - 2.0) + 2.0 != high;
    let stale: Vec<String> =
        part.embeds.borrow().iter().filter(|(note, at)| changed(note, **at)).map(|(note, _)| note.clone()).collect();
    {
        let mut flow = part.flow.borrow_mut();
        if !stale.is_empty() {
            flow.forget(&|node| stale.iter().any(|note| note == node.attrs().text("note")));
        }
        flow.show(part.state.doc(), &frame, &embed);
    }
    let mut range = drawn(part, window);
    if let Some(pos) = part.aims.take() {
        // The page is about to be scrolled there, so it is drawn there.
        let mut flow = part.flow.borrow_mut();
        flow.set_until(pos, &embed);
        let place = flow.caret(pos, part.side).or_else(|| flow.node_at(pos).map(|(rect, _)| rect));
        if let Some(place) = place {
            range = ((place.y - window * 1.3).max(0.0), place.y + window * 1.3);
        }
    }
    part.drawn.set(range);
    part.flow.borrow_mut().set_between(range.0, range.1, &embed);
    let flow = part.flow.borrow();
    let height = if setting.part.is_some() {
        flow.height()
    } else if setting.followed {
        let em = setting.look.text_size();
        (flow.height() + 2.4 * em).max(5.0 * em)
    } else {
        flow.height() + if setting.typewriter { 0.6 } else { 0.4 } * window
    };
    // The bars would be in the way of what is dragged.
    let dragged = part.held.is_some() || part.lent.is_some();
    let mut above = if dragged { Vec::new() } else { bars::bars(id, part, &flow, t) };
    above.extend(margin::bar(id, part, &flow, t));
    above.extend(peek::bar(id, part, &flow, w, t));
    above.extend(lists::bar(id, part, &flow, t));
    part.floats.replace(above.iter().map(|bar| (bar.at, is_in_sight(part, bar.at))).collect());
    above.retain(|bar| is_in_sight(part, bar.at));

    let content = el()
        .absolute(frame.gutter, 0.0)
        .size(frame.width, height)
        .children(layers(id, part, &flow, &frame, w, range))
        .children(above.iter().map(|bar| bar.anchor(part)));
    let editable = !part.is_readonly();
    let key = part.key();
    let mut out = el()
        .key(key.clone())
        .role(if setting.part.is_some() { "document" } else { "textbox" })
        .label("Text")
        .w(page)
        .h(height)
        .cursor(match (part.border, part.over) {
            (Some(_), _) => Cursor::ResizeColumn,
            (_, Over::Button) => Cursor::Pointer,
            (_, Over::Figure(_)) => Cursor::Default,
            _ => Cursor::Text,
        })
        .focusable(true)
        .no_focus_ring()
        .instant_changes()
        .on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| act::on_key(id, w, event, tx))
        .on_drag(move |w: &mut Window, drag: &mut Drag, tx: &mut Tx| act::on_drag(id, w, drag, tx))
        .on_drawn_layout_tx(move |w: &mut Window, [x, y, wide, high], tx: &mut Tx| {
            on_moved(id, w, Rect::new(x, y, wide, high), tx);
        })
        .on_focus_change(move |w: &mut Window, on: bool, _: &mut Tx| act::on_focus(id, w, on))
        .on_pointer_move_local(move |w: &mut Window, event, tx: &mut Tx| act::on_hover(id, w, event.x, event.y, tx))
        .on_hover_change(move |w: &mut Window, over: bool, _: &mut Tx| {
            if !over {
                act::on_leave(id, w);
            }
        })
        .on_secondary_press_local(move |w: &mut Window, event, tx: &mut Tx| menu::on_secondary(id, w, event, tx))
        .child(content);
    if editable {
        out = out
            .on_drop_files(move |w: &mut Window, files: &[PathBuf], tx: &mut Tx| paste::on_drop_files(id, w, files, tx))
            .on_drop_text(move |w: &mut Window, words: &str, tx: &mut Tx| paste::on_drop_words(id, w, words, tx))
            .on_drop_move(move |w: &mut Window, event, tx: &mut Tx| {
                if let Some(part) = w.get_mut(id) {
                    part.held = Some((part.place.x + event.x, part.place.y + event.y));
                    part.drop = part.place_at(event.x, event.y);
                    part.drift(id, tx);
                }
            })
            .on_drop_hover(move |w: &mut Window, over: bool, _: &mut Tx| {
                if let Some(part) = w.get_mut(id).filter(|_| !over) {
                    (part.drop, part.held) = (None, None);
                }
            });
    }
    above.into_iter().fold(out, |out, bar| out.portal(ABOVE, bar.placed(part, within)))
}

/// Whether any of it can be seen where the page is now.
fn is_in_sight(part: &Text, at: Rect) -> bool {
    let sight = part.sight();
    let top = part.place.y + at.y;
    top + at.h > sight.y && top < sight.bottom() - 20.0
}

/// The page was scrolled. It is only drawn anew when something comes into sight that isn't
/// there yet.
fn on_moved(id: Id<Text>, w: &mut Window, place: Rect, tx: &mut Tx) {
    let Some(part) = w.get_mut(id) else { return };
    part.place = place;
    let (from, to) = part.drawn.get();
    let (top, high) = (part.sight().y - place.y, part.sight().h);
    let wanted = ((top - high * 0.25).max(0.0), (top + high * 1.25).min(part.height()));
    let shown = wanted.0 >= wanted.1 || (from <= wanted.0 && wanted.1 <= to);
    // What floats above the text goes along by itself, but it goes when the text has left.
    let part = &*part;
    let same = part.floats.borrow().iter().all(|(at, seen)| is_in_sight(part, *at) == *seen);
    if shown && same {
        tx.live_only();
    }
    set_rest(id, w);
}

/// Everything on the page, from the back to the front.
fn layers(id: Id<Text>, part: &Text, flow: &Flow, frame: &Frame, w: &Window, range: (f32, f32)) -> Vec<El> {
    let t = &w.theme;
    let (doc, selection) = (part.state.doc(), part.state.selection());
    let head = selection.head(doc);
    let now = flow.slot_at(head);
    let more = more(part, flow, range);
    let mut place = |block: &Block, pos: usize, rect: Rect| object(id, part, block, pos, rect, w);
    let task = |pos: usize, done: bool, rect: Rect| task(id, pos, done, rect, part.is_readonly(), t);
    let mut draw = Draw {
        t,
        frame,
        code: &part.code,
        layers: Layers::default(),
        place: &mut place,
        task: &task,
        more: &more,
        opacity: 1.0,
    };
    for shown in flow.parts(range.0, range.1) {
        let away = part.setting.dim && flow.slot_at(shown.pos) != now;
        draw.opacity = if away { 0.32 } else { 1.0 };
        draw.part(&shown);
    }
    let Layers { mut grounds, mut marks, words, mut tops } = draw.layers;
    grounds.splice(0..0, behind(part, flow, frame, t));
    // While something is looked for, only the finds are marked.
    if part.focused || part.finding.is_none() {
        marks.extend(selected(flow, selection, doc, range, t));
    }
    tops.extend(placeholder(part, flow, t));
    tops.extend(caption(part, flow, t));
    if part.focused || part.finding.is_some() {
        tops.extend(caret(part, flow, t).into_iter().flatten());
    }
    if let Selection::Cells { .. } = selection {
        for (from, _) in selection.ranges(doc) {
            if let Some((rect, _)) = flow.node_at(from - 1) {
                tops.push(at(rect).fill(t.accent.alpha(0.16)));
            }
        }
    }
    if let Some(cell) = part.border.and_then(|cell| flow.node_at(cell)).map(|(rect, _)| rect) {
        tops.push(at(Rect::new(cell.right() - 1.5, cell.y, 3.0, cell.h)).fill(t.accent));
    }
    if let Some(pos) = part.drop {
        tops.extend(drop_mark(flow, frame, pos, t));
    }
    grounds.append(&mut marks);
    grounds.extend(words);
    grounds.extend(tops);
    grounds
}

/// What is seen in the text besides its marks.
fn more(part: &Text, flow: &Flow, range: (f32, f32)) -> Vec<(Range<usize>, More)> {
    let mut all = menu::wrong(part, flow, range);
    if let Some(finding) = &part.finding {
        let hits = finding.hits.iter().enumerate();
        all.extend(hits.map(|(i, (from, to))| (*from..*to, if i == finding.at { More::Current } else { More::Found })));
    }
    all.extend(part.composing.map(|(from, to)| (from..to, More::Composed)));
    all.extend(part.tones.iter().map(|(range, whole, tone)| (range.clone(), More::Tone(*tone, !whole))));
    all
}

/// The ground of whole blocks: of what was added or removed, and of what is read aloud.
fn behind(part: &Text, flow: &Flow, frame: &Frame, t: &Theme) -> Vec<El> {
    let beside = frame.hand.size * 0.35;
    let ground = |pos: usize| {
        let (rect, _) = flow.node_at(pos)?;
        Some(at(Rect::new(rect.x - beside, rect.y, rect.w + 2.0 * beside, rect.h)).radius(R2))
    };
    let tones = part.tones.iter().filter(|(_, whole, _)| *whole).filter_map(|(range, _, tone)| {
        let colour = match tone {
            Tone::Quiet => return None,
            Tone::Added => t.good_tint,
            Tone::Removed => t.bad_tint,
        };
        Some(ground(range.start)?.fill(colour))
    });
    let said = part.said.and_then(ground).map(|ground| ground.key("said").fill(t.tint));
    tones.chain(said).collect()
}

/// A picture, or a note that is shown in the text.
fn object(id: Id<Text>, part: &Text, block: &Block, pos: usize, rect: Rect, w: &Window) -> Vec<El> {
    let t = &w.theme;
    let chosen = *part.state.selection() == Selection::Node(pos);
    if block.node.kind() == Kind::Figure {
        let around = Rect::new(rect.x - 5.0, rect.y - 5.0, rect.w + 10.0, rect.h + 10.0);
        let border = chosen.then(|| at(around).radius(3.0).border(2.0, t.accent));
        return std::iter::once(media::media(id, part, block, rect, w)).chain(border).collect();
    }
    let note = block.node.attrs().text("note");
    let inside = (host(w).show)(w, note, rect.w - 2.0);
    let line = if chosen { t.accent } else { t.line };
    let out = at(rect)
        .key(format!("note-{}", block.id))
        .clip_rounded(6.0)
        .border(if chosen { 2.0 } else { 1.0 }, line)
        .child(inside);
    vec![out]
}

fn task(id: Id<Text>, pos: usize, done: bool, rect: Rect, readonly: bool, t: &Theme) -> El {
    let mut out = at(rect)
        .key(format!("task-{pos}"))
        .role("checkbox")
        .label(if done { "Done" } else { "To do" })
        .radius(3.0)
        .center();
    out = if done {
        out.fill(t.solid).child(glyph("check", rect.w * 0.8, t.solid_ink))
    } else {
        out.border(1.0, t.ink_3).fill(t.page)
    };
    if readonly {
        out
    } else {
        out.cursor(Cursor::Pointer).on_press(move |w: &mut Window, tx: &mut Tx| act::check(id, w, pos, !done, tx))
    }
}

/// What an empty caption says while its picture is chosen, or under the pointer.
fn caption(part: &Text, flow: &Flow, t: &Theme) -> Option<El> {
    if part.is_readonly() {
        return None;
    }
    let doc = part.state.doc();
    let own = bars::figure_of(part).map(|(pos, _)| pos);
    let over = if let Over::Figure(pos) = part.over { Some(pos) } else { None };
    let pos = own.or(over)?;
    let empty = doc.node_at(pos).is_some_and(|node| node.kind() == Kind::Figure && node.is_empty());
    let found = flow.text_at(pos + 1).filter(|_| empty)?;
    let caret = flow.caret(pos + 1, rune::text::Affinity::Downstream)?;
    let line = text("Caption").font(found.words.hand.style()).color(t.ink_3);
    Some(el().absolute(found.x, caret.y).size(2.0 * (caret.x - found.x), caret.h).center().child(line))
}

/// What an empty line says while the caret is in it.
fn placeholder(part: &Text, flow: &Flow, t: &Theme) -> Option<El> {
    let doc = part.state.doc();
    if part.is_readonly() || part.composing.is_some() {
        return None;
    }
    let head = doc.resolve(part.state.selection().head(doc));
    if head.depth() != 1 || head.parent().kind() != Kind::Paragraph || !head.parent().is_empty() {
        return None;
    }
    let found = flow.text_at(head.pos)?;
    let style = found.words.hand.style();
    let line = text(part.setting.placeholder.clone()).font(style).color(t.ink_3).truncate().w(found.block.w);
    Some(line.absolute(found.x, found.y))
}

/// The caret, and the room around it that is in sight as well when the page follows it.
fn caret(part: &Text, flow: &Flow, t: &Theme) -> Option<[El; 2]> {
    let (doc, selection) = (part.state.doc(), part.state.selection());
    let line = match selection {
        Selection::Text { head, .. } => {
            let found = flow.text_at(*head)?;
            let caret = flow.caret(*head, part.side)?;
            // As high as the letters, not as the line.
            let high = (found.words.hand.size * 1.28).min(caret.h);
            Rect::new(caret.x - 0.75, caret.y + (caret.h - high) / 2.0, 1.5, high)
        }
        Selection::Gap(pos) => {
            let top = flow.node_at(*pos).map(|(rect, _)| (rect.x, rect.y - 8.0));
            let (x, y) = top.or_else(|| {
                let before = doc.resolve(*pos).node_before()?;
                flow.node_at(pos - before.size()).map(|(rect, _)| (rect.x, rect.bottom() + 6.0))
            })?;
            Rect::new(x, y, 22.0, 2.0)
        }
        _ => return None,
    };
    let mut out = at(line).key("caret").fill(t.accent).ime_cursor();
    // Where something is selected the caret isn't shown, but the page follows it.
    out = if selection.is_empty(doc) && part.focused && !part.is_readonly() {
        out.looping(LoopSpec::cycle(BLINK).essential(true))
    } else {
        out.opacity(0.0)
    };
    let room = Rect::new(line.x, line.y - 24.0, line.w, line.h + 64.0);
    Some([at(room).key("caret-room"), out])
}

/// Where something would go that is held over the page.
fn drop_mark(flow: &Flow, frame: &Frame, pos: usize, t: &Theme) -> Option<El> {
    let mark = match flow.caret(pos, rune::text::Affinity::Downstream) {
        Some(caret) => Rect::new(caret.x - 1.0, caret.y, 2.0, caret.h),
        None => {
            let y = flow.node_at(pos).map_or(flow.height(), |(rect, _)| rect.y - 4.0);
            Rect::new(0.0, y, frame.width, 2.0)
        }
    };
    Some(at(mark).fill(t.accent))
}
