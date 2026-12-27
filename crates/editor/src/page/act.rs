//! What keys and the pointer do on the page.

use huangnotes_base::keyboard::Keyboard;
use huangnotes_base::outside::{Outside, Words};
use huangnotes_base::ui::keys::matches;
use huangnotes_base::{Id, Window};
use rune::text::Affinity;
use rune::{Drag, Ime, Key, KeyEvent, Phase, Tx};
use serde_json::{Value, json};

use super::flow::Under;
use super::margin::About;
use super::moving::{self, By};
use super::text::{Over, Pressed, Text};
use super::{finding, lists, margin, paste, peek};
use crate::clip::{self, drop_point};
use crate::commands::*;
use crate::edit::Edit;
use crate::keys::{self, Press};
use crate::model::{Kind, MarkKind};
use crate::select::{Selection, gap_fits};
use crate::{table, typing};

/// Works on the text with the window at hand.
pub(super) fn on<R>(id: Id<Text>, w: &mut Window, work: impl FnOnce(&mut Text, &mut Window) -> R) -> Option<R> {
    w.lend(id, work)
}

pub(super) fn on_focus(id: Id<Text>, w: &mut Window, on: bool) {
    let Some(text) = w.get_mut(id) else { return };
    text.focused = on;
    let key = text.key();
    if on {
        let keyboard = Keyboard::default()
            .paste(move |w, content, tx| paste::on_paste(id, w, content, false, tx))
            .compose(move |w, event, tx| on_compose(id, w, event, tx));
        w.take_keyboard(key, keyboard);
    } else {
        text.composing = None;
        text.list = None;
        w.leave_keyboard(&key);
    }
}

/// Puts what an input method writes into the text, and changes it until the word is done.
fn on_compose(id: Id<Text>, w: &mut Window, event: &Ime, tx: &mut Tx) -> bool {
    on(id, w, |text, _| {
        if text.is_readonly() {
            return false;
        }
        match event {
            Ime::Preedit(words, ..) => {
                if text.composing.is_none() {
                    if words.is_empty() {
                        return true;
                    }
                    text.composed += 1;
                }
                compose(text, id, words, tx);
                if words.is_empty() {
                    text.composing = None;
                }
                true
            }
            Ime::Commit(words) => {
                if text.composing.is_some() {
                    compose(text, id, words, tx);
                    text.composing = None;
                    // Markdown is seen once the word is there.
                    if let Some(applied) = typing::settle(&mut text.state) {
                        text.applied(id, tx, applied);
                    }
                } else {
                    write(text, id, words, tx);
                }
                true
            }
            Ime::Disabled => {
                text.composing = None;
                true
            }
            _ => true,
        }
    })
    .unwrap_or(false)
}

fn compose(text: &mut Text, id: Id<Text>, words: &str, tx: &mut Tx) {
    text.writing = true;
    let turn = text.composed;
    let before = text.composing;
    let mut range = None;
    text.run(id, tx, |e| {
        e.composing = Some(turn);
        let (from, to) = before.unwrap_or_else(|| e.selected());
        if before.is_none() && !e.doc.resolve(from).parent().kind().is_textblock() {
            e.write(words);
            let selection = e.selection();
            let end = selection.head(&e.doc);
            range = Some((end.saturating_sub(words.len()), end));
            return true;
        }
        if words.is_empty() {
            if from < to {
                e.delete(from, to);
            }
        } else {
            e.write_at(words, from, to);
            e.caret(from + words.len());
        }
        range = Some((from, from + words.len()));
        true
    });
    text.composing = range;
}

pub(super) fn write(text: &mut Text, id: Id<Text>, words: &str, tx: &mut Tx) {
    text.writing = true;
    text.state.set_now((tx.clock() * 1000.0) as u64);
    let print = text.setting.print;
    let applied = typing::write(&mut text.state, words, print);
    text.applied(id, tx, applied);
}

fn mark(text: &mut Text, id: Id<Text>, kind: MarkKind, tx: &mut Tx) -> bool {
    let attrs = if kind == MarkKind::Highlight { json!({ "color": "1" }) } else { Value::Null };
    text.run(id, tx, |e| toggle_mark(e.begin(), kind, &attrs))
}

type Command = fn(&mut Edit) -> bool;

/// Everything that has a shortcut of its own and changes the text.
const SHORTCUTS: &[(&str, Command)] = &[
    ("Mod+Shift+8", |e| toggle_list(e, Kind::BulletList)),
    ("Mod+Shift+7", |e| toggle_list(e, Kind::OrderedList)),
    ("Mod+Shift+9", |e| toggle_list(e, Kind::TaskList)),
    ("Mod+Shift+B", |e| toggle_wrap(e, Kind::Blockquote)),
    ("Mod+Shift+L", |e| set_align(e, "left")),
    ("Mod+Shift+E", |e| set_align(e, "center")),
    ("Mod+Shift+R", |e| set_align(e, "right")),
    ("Mod+Shift+J", |e| set_align(e, "justify")),
    ("Mod+Alt+0", |e| set_kind(e, Kind::Paragraph, &Value::Null)),
    ("Mod+Alt+1", |e| toggle_kind(e, Kind::Heading, &json!({ "level": 1 }))),
    ("Mod+Alt+2", |e| toggle_kind(e, Kind::Heading, &json!({ "level": 2 }))),
    ("Mod+Alt+3", |e| toggle_kind(e, Kind::Heading, &json!({ "level": 3 }))),
    ("Mod+Alt+4", |e| toggle_kind(e, Kind::Heading, &json!({ "level": 4 }))),
    ("Mod+Alt+C", |e| toggle_kind(e, Kind::CodeBlock, &Value::Null)),
];

const MARKS: &[(&str, MarkKind)] = &[
    ("Mod+B", MarkKind::Bold),
    ("Mod+I", MarkKind::Italic),
    ("Mod+U", MarkKind::Underline),
    ("Mod+E", MarkKind::Code),
    ("Mod+Shift+S", MarkKind::Strike),
    ("Mod+Shift+H", MarkKind::Highlight),
    ("Mod+.", MarkKind::Superscript),
    ("Mod+,", MarkKind::Subscript),
];

pub(super) fn on_key(id: Id<Text>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    on(id, w, |text, w| key(text, id, w, event, tx)).unwrap_or(false)
}

fn key(text: &mut Text, id: Id<Text>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let (mods, readonly) = (event.mods, text.is_readonly());
    let main = mods.cmd || mods.ctrl;
    peek::hide(text);
    text.lent = None;
    if lists::on_key(text, id, w, event, tx) {
        return true;
    }
    if event.key == Key::Escape && (text.finding.is_some() || text.margin.is_some()) {
        margin::close(text, id, false, tx);
        finding::close(text, tx);
        return true;
    }
    if matches(event, "Mod+F") {
        finding::open(text, None, tx);
        return true;
    }
    if matches(event, "Mod+A") {
        return text.run(id, tx, select_all);
    }
    if matches(event, "Mod+C") {
        return paste::copy(text, id, false, tx);
    }
    // Nothing is written on such a page, so the arrows scroll it.
    if readonly && !mods.shift {
        return false;
    }
    text.writing = true;
    if goes(text, id, event, tx) {
        return true;
    }
    if readonly {
        return false;
    }
    if matches(event, "Mod+X") {
        return paste::copy(text, id, true, tx);
    }
    if matches(event, "Mod+Shift+V") {
        paste::paste_now(id, true, tx);
        return true;
    }
    if matches(event, "Mod+Alt+M") {
        huangnotes_base::tasks::spawn(async move {
            huangnotes_base::with(move |w, tx| margin::add_comment(id, w, tx)).await
        });
        return true;
    }
    if matches(event, "Mod+Z") || matches(event, "Mod+Y") || matches(event, "Mod+Shift+Z") {
        text.undo(id, !matches(event, "Mod+Z"), tx);
        return true;
    }
    if let Some((_, kind)) = MARKS.iter().find(|(shortcut, _)| matches(event, shortcut)) {
        mark(text, id, *kind, tx);
        return true;
    }
    if let Some((_, command)) = SHORTCUTS.iter().find(|(shortcut, _)| matches(event, shortcut)) {
        text.run(id, tx, |e| command(e.begin()));
        return true;
    }
    let by = if main { By::Word } else { By::Letter };
    let press = match &event.key {
        Key::Enter if mods.shift || main => Some(Press::Break),
        Key::Enter => Some(Press::Enter),
        Key::Backspace => Some(Press::Backspace),
        Key::Delete => Some(Press::Delete),
        // In plain text the tabulator would leave the page. It does nothing instead.
        Key::Tab if !main && !mods.alt => {
            if !keys::takes_tab(&text.state) {
                return true;
            }
            Some(if mods.shift { Press::BackTab } else { Press::Tab })
        }
        _ => None,
    };
    if let Some(press) = press {
        text.state.set_now((tx.clock() * 1000.0) as u64);
        if let Some(applied) = keys::press(&mut text.state, press) {
            text.applied(id, tx, applied);
        } else if matches!(press, Press::Backspace | Press::Delete) {
            text.run(id, tx, |e| moving::delete(e, press == Press::Delete, by));
        }
        return true;
    }
    match &event.key {
        Key::Text(words) if !main => {
            write(text, id, words, tx);
            true
        }
        _ => false,
    }
}

/// Keys that move the caret.
fn goes(text: &mut Text, id: Id<Text>, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = event.mods;
    let (extend, main) = (mods.shift, mods.cmd || mods.ctrl);
    if mods.alt {
        return false;
    }
    let forward = matches!(event.key, Key::Right | Key::Down | Key::End | Key::PageDown);
    match event.key {
        Key::Left | Key::Right => {
            let by = if main { By::Word } else { By::Letter };
            // Out of a link or of code at the end of a line.
            if forward && !extend && !main && !text.is_readonly() {
                let out = |e: &mut Edit| leave_mark(e, MarkKind::Link) || leave_mark(e, MarkKind::Code);
                if text.state.selection().cursor().is_some() && text.run(id, tx, out) {
                    return true;
                }
            }
            let next = moving::sideways(text.state.doc(), text.state.selection(), forward, extend, by);
            if let Some(next) = next {
                go(text, id, next, Affinity::Downstream, None, tx);
            }
            true
        }
        Key::Up | Key::Down if !main => {
            let line = text.line();
            let mut edit = text.state.edit();
            let next = moving::vertically(&mut edit, &text.flow.borrow(), line, forward, extend);
            if let Some(next) = next {
                let applied = text.state.apply(edit);
                text.applied(id, tx, applied);
                (text.side, text.goal) = (next.side, Some(next.goal));
            }
            true
        }
        Key::Home | Key::End => {
            let doc = text.state.doc().clone();
            let (anchor, head) = text.state.selection().ends(&doc);
            let (pos, side) = if main {
                let edge = if forward { Selection::at_end(&doc) } else { Selection::at_start(&doc) };
                if !extend {
                    go(text, id, edge, Affinity::Downstream, None, tx);
                    return true;
                }
                (if forward { edge.to(&doc) } else { edge.from(&doc) }, Affinity::Downstream)
            } else {
                text.set_until(head);
                let flow = text.flow.borrow();
                let Some(found) = flow.text_at(head) else { return true };
                let spot = found.words.line_edge(found.spot(head, text.side), forward);
                (found.pos(spot), spot.side)
            };
            let next = if extend { Selection::between(&doc, anchor, pos) } else { Selection::caret(pos) };
            go(text, id, next, side, None, tx);
            true
        }
        Key::PageUp | Key::PageDown => {
            let line = text.line();
            let page = tx_page(text) * 0.85;
            let (sight, top) = (text.sight(), text.place.y);
            let (to, height) = {
                let flow = text.flow.borrow();
                let caret = flow.caret(line.pos, line.side).unwrap_or_default();
                let height = top + caret.y + caret.h / 2.0 - sight.y;
                let y = (caret.y + caret.h / 2.0 + if forward { page } else { -page })
                    .clamp(1.0, (flow.height() - 1.0).max(1.0));
                (flow.hit(line.goal, y), height.clamp(sight.h * 0.1, sight.h * 0.9))
            };
            if let Some(Under::Text { pos, side }) = to {
                let doc = text.state.doc().clone();
                let anchor = text.state.selection().ends(&doc).0;
                let next = if extend { Selection::between(&doc, anchor, pos) } else { Selection::caret(pos) };
                go(text, id, next, side, Some(line.goal), tx);
                // The page moves, and the caret stays where it is on the screen.
                tx.scroll_key_center_at(format!("{}/caret", text.key()), height);
            }
            true
        }
        _ => false,
    }
}

/// How much of the page is in sight.
fn tx_page(text: &Text) -> f32 {
    text.flow.borrow().frame().map_or(600.0, |frame| frame.tallest / 0.88)
}

/// Selects something and shows it.
pub(super) fn go(text: &mut Text, id: Id<Text>, next: Selection, side: Affinity, goal: Option<f32>, tx: &mut Tx) {
    let mut edit = text.state.edit();
    edit.select(next);
    let applied = text.state.apply(edit);
    text.applied(id, tx, applied);
    (text.side, text.goal) = (side, goal);
}

pub(super) fn check(id: Id<Text>, w: &mut Window, pos: usize, done: bool, tx: &mut Tx) {
    on(id, w, |text, _| {
        text.run(id, tx, |e| check_task(e.begin().stay(), pos, done));
    });
}

pub(super) fn on_hover(id: Id<Text>, w: &mut Window, x: f32, y: f32, tx: &mut Tx) {
    let Some(text) = w.get_mut(id) else { return };
    if text.pressed.is_some() {
        return tx.live_only();
    }
    let border = if text.is_readonly() { None } else { border_at(text, x, y) };
    peek::follow(id, text, x, y);
    let over = over(text, x, y);
    if text.border == border && text.over == over {
        tx.live_only();
    }
    (text.border, text.over) = (border, over);
}

/// What the pointer is over.
fn over(text: &Text, x: f32, y: f32) -> Over {
    let flow = text.flow.borrow();
    let x = x - flow.frame().map_or(0.0, |frame| frame.gutter);
    let readonly = text.is_readonly();
    if let Some(letter) = flow.letter_at(x, y) {
        let link = readonly && letter.mark(MarkKind::Link).is_some();
        if link || !readonly && (letter.footnote().is_some() || letter.mark(MarkKind::Comment).is_some()) {
            return Over::Button;
        }
    }
    let figure = match flow.hit(x, y) {
        Some(Under::Node(pos)) => Some(pos),
        Some(Under::Text { pos, .. }) => {
            let at = text.state.doc().resolve(pos);
            (at.parent().kind() == Kind::Figure).then(|| at.before(at.depth()))
        }
        None => None,
    };
    let inside = |pos: &usize| flow.node_at(*pos).is_some_and(|(rect, _)| rect.has(x, y));
    figure.filter(inside).map_or(Over::Text, Over::Figure)
}

pub(super) fn on_leave(id: Id<Text>, w: &mut Window) {
    if let Some(text) = w.get_mut(id) {
        peek::leave(id, text);
        text.border = None;
        text.over = Over::Text;
    }
}

/// The last cell of a column whose right border is here. The last column has none.
fn border_at(text: &Text, x: f32, y: f32) -> Option<usize> {
    const NEAR: f32 = 5.0;
    let flow = text.flow.borrow();
    let x = x - flow.frame()?.gutter;
    let doc = text.state.doc();
    let cell = |x: f32| match flow.hit(x, y)? {
        Under::Text { pos, .. } => table::cell_around(&doc.resolve(pos)),
        Under::Node(pos) => table::cell_around(&doc.resolve(pos)),
    };
    let own = cell(x)?;
    let (rect, _) = flow.node_at(own)?;
    if !rect.has(x, y) {
        return None;
    }
    let (grid, start) = table::Grid::around(doc, own);
    let last = |cell: usize| grid.find(cell - start).right == grid.width;
    if rect.right() - x <= NEAR {
        return (!last(own)).then_some(own);
    }
    if x - rect.x <= NEAR {
        return grid.next(own - start, true, false).map(|cell| start + cell);
    }
    None
}

pub(super) fn on_drag(id: Id<Text>, w: &mut Window, drag: &mut Drag, tx: &mut Tx) {
    let link = on(id, w, |text, w| match drag.phase {
        Phase::Down => {
            down(text, id, w, drag, tx);
            None
        }
        Phase::Move => {
            moves(text, id, w, drag, tx);
            None
        }
        Phase::Up => up(text, id, drag, tx),
    });
    // The text is in the window again, which may close it to show another one.
    if let Some(address) = link.flatten() {
        peek::go(w, &address, tx.mods().shift, tx);
    }
}

pub(super) fn hit(text: &Text, x: f32, y: f32) -> Option<Under> {
    let flow = text.flow.borrow();
    let gutter = flow.frame()?.gutter;
    flow.hit(x - gutter, y)
}

/// A place between two blocks at which a line can be begun, if the pointer is in the space
/// between them.
fn gap_at(text: &Text, y: f32) -> Option<usize> {
    let flow = text.flow.borrow();
    let doc = text.state.doc();
    let mut pos = 0;
    for node in doc.content().iter() {
        let (rect, _) = flow.node_at(pos)?;
        if y < rect.y {
            return gap_fits(&doc.resolve(pos)).then_some(pos);
        }
        if y < rect.bottom() {
            return None;
        }
        pos += node.size();
    }
    gap_fits(&doc.resolve(pos)).then_some(pos)
}

fn down(text: &mut Text, id: Id<Text>, _: &mut Window, drag: &mut Drag, tx: &mut Tx) {
    tx.focus(text.key(), false);
    (text.composing, text.lent) = (None, None);
    text.writing = false;
    peek::hide(text);
    margin::close(text, id, false, tx);
    if let Some(cell) = text.border.filter(|_| !text.is_readonly()) {
        let width = text.flow.borrow().node_at(cell).map_or(100.0, |(rect, _)| rect.w);
        text.pressed = Some(Pressed::Widening { cell, start: drag.x, width });
        text.widening = table::cells_of(text.state.doc(), cell);
        return;
    }
    let doc = text.state.doc().clone();
    let height = text.flow.borrow().height();
    if drag.y > height && drag.clicks == 1 {
        // Below the text the caret goes to its end.
        let end = Selection::at_end(&doc);
        return go(text, id, end, Affinity::Downstream, None, tx);
    }
    let Some(under) = hit(text, drag.x, drag.y) else { return };
    let mods = tx.mods();
    let (pos, side) = match under {
        Under::Node(pos) => {
            go(text, id, Selection::Node(pos), Affinity::Downstream, None, tx);
            if !text.is_readonly() {
                text.pressed = Some(Pressed::Holding { x: drag.x, y: drag.y, caret: None });
            }
            return;
        }
        Under::Text { pos, side } => (pos, side),
    };
    let at = doc.resolve(pos);
    let first = match drag.clicks {
        1 => {
            if let Some(gap) = gap_at(text, drag.y).filter(|_| !mods.shift) {
                return go(text, id, Selection::Gap(gap), Affinity::Downstream, None, tx);
            }
            if mods.shift {
                let anchor = text.state.selection().ends(&doc).0;
                let next = moving::between(&doc, (anchor, anchor), (pos, pos));
                go(text, id, next, side, None, tx);
                text.pressed = Some(Pressed::Selecting { first: (anchor, anchor), clicks: 1 });
                return;
            }
            let selected = text.state.selection();
            if matches!(selected, Selection::Text { .. } | Selection::All)
                && pos > selected.from(&doc)
                && pos < selected.to(&doc)
            {
                // What is selected may be taken somewhere else.
                text.pressed = Some(Pressed::Holding { x: drag.x, y: drag.y, caret: Some(pos) });
                return;
            }
            (pos, pos)
        }
        2 => moving::word_at(&at),
        _ => {
            if let Some(cell) = table::cell_around(&at) {
                return go(text, id, Selection::Cells { anchor: cell, head: cell }, Affinity::Downstream, None, tx);
            }
            (at.start(at.depth()), at.end(at.depth()))
        }
    };
    go(text, id, Selection::Text { anchor: first.0, head: first.1 }, side, None, tx);
    text.pressed = Some(Pressed::Selecting { first, clicks: drag.clicks });
}

fn moves(text: &mut Text, id: Id<Text>, w: &Window, drag: &mut Drag, tx: &mut Tx) {
    let doc = text.state.doc().clone();
    match text.pressed {
        Some(Pressed::Selecting { first, clicks }) => {
            let Some(Under::Text { pos, side }) = hit(text, drag.x, drag.y) else { return };
            let at = doc.resolve(pos);
            let now = match clicks {
                1 => (pos, pos),
                2 => moving::word_at(&at),
                _ => (at.start(at.depth()), at.end(at.depth())),
            };
            let next = moving::between(&doc, first, now);
            if next != *text.state.selection() {
                go(text, id, next, side, None, tx);
            }
            // Held near the edge, the page goes on by itself.
            tx.drag_repeat_after(std::time::Duration::from_millis(60));
        }
        Some(Pressed::Holding { x, y, .. }) if (drag.x - x).hypot(drag.y - y) > 4.0 => {
            text.pressed = Some(Pressed::Moving)
        }
        Some(Pressed::Moving) => {
            if leaves(text, w, drag, tx) || text.is_readonly() {
                return;
            }
            text.held = Some((text.place.x + drag.x, text.place.y + drag.y));
            text.drift(id, tx);
            text.drop = match hit(text, drag.x, drag.y) {
                Some(Under::Text { pos, .. } | Under::Node(pos)) => {
                    Some(drop_point(&doc, pos, &text.state.selection().content(&doc)))
                }
                None => None,
            };
        }
        Some(Pressed::Widening { cell, start, width }) => {
            let width = (width + drag.x - start).max(25.0).round();
            let mut edit = text.state.edit();
            edit.outside();
            if table::set_width(&mut edit, cell, f64::from(width)) {
                text.state.apply(edit);
                text.settle();
            }
        }
        _ => {}
    }
}

/// Hands what is selected to the system once the pointer has left the page with it. From then
/// on it is dragged like anything from another program, also over this window.
fn leaves(text: &mut Text, w: &Window, drag: &Drag, tx: &mut Tx) -> bool {
    if !w.has::<Outside>() {
        return false;
    }
    let outside = w.the::<Outside>();
    let on_page = text.sight().has(text.place.x + drag.x, text.place.y + drag.y);
    if on_page && !(outside.is_there)() {
        return false;
    }
    let Some(copied) = clip::copy(&text.state).filter(|copied| !copied.text.trim().is_empty()) else { return false };
    copied.keep(true);
    (text.pressed, text.drop, text.held) = (None, None, None);
    text.lent = Some(copied.name);
    tx.cancel_pointer();
    (outside.carry)(Words { text: copied.text, html: copied.html });
    true
}

/// A press that was no more than that, on something that does something. Gives the link to
/// follow.
fn pressed(text: &mut Text, x: f32, y: f32, tx: &mut Tx) -> Option<String> {
    let (footnote, address, comment) = {
        let flow = text.flow.borrow();
        let gutter = flow.frame().map_or(0.0, |frame| frame.gutter);
        let letter = flow.letter_at(x - gutter, y)?;
        let of = |kind: MarkKind, name: &str| letter.mark(kind).map(|mark| mark.attrs.text(name).to_owned());
        (letter.footnote(), of(MarkKind::Link, "href"), of(MarkKind::Comment, "id").map(|id| (id, letter.pos())))
    };
    let (mods, readonly) = (tx.mods(), text.is_readonly());
    if address.is_some() && (readonly || mods.cmd || mods.ctrl) {
        return address;
    }
    if readonly {
        return None;
    }
    if let Some(pos) = footnote {
        margin::open(text, About::Footnote, pos, tx);
    } else if let Some((comment, pos)) = comment.filter(|_| text.state.selection().is_empty(text.state.doc())) {
        margin::open(text, About::Comment(comment), pos, tx);
    }
    None
}

fn up(text: &mut Text, id: Id<Text>, drag: &mut Drag, tx: &mut Tx) -> Option<String> {
    let before = text.pressed.take();
    text.held = None;
    if drag.clicks == 1
        && !drag.cancelled
        && drag.dx.hypot(drag.dy) < 4.0
        && !tx.mods().shift
        && !matches!(before, Some(Pressed::Widening { .. }))
    {
        if let Some(Pressed::Holding { caret: Some(pos), .. }) = before {
            go(text, id, Selection::caret(pos), Affinity::Downstream, None, tx);
        }
        return pressed(text, drag.x, drag.y, tx);
    }
    match before {
        // It was only a press, so the caret goes there.
        Some(Pressed::Holding { caret: Some(pos), .. }) => {
            go(text, id, Selection::caret(pos), Affinity::Downstream, None, tx)
        }
        Some(Pressed::Moving) => {
            let to = text.drop.take();
            if let Some(to) = to.filter(|_| !drag.cancelled) {
                let copy = tx.mods().ctrl || tx.mods().alt;
                text.run(id, tx, |e| move_selected(e.begin(), to, copy));
            }
        }
        Some(Pressed::Widening { cell, .. }) => {
            // While it was dragged nothing was noted. Now it is, as one change of what was there
            // before.
            let width = text.flow.borrow().node_at(cell).map(|(rect, _)| f64::from(rect.w.round()));
            let before = std::mem::take(&mut text.widening);
            let mut edit = text.state.edit();
            edit.outside();
            for (pos, attrs) in before {
                if edit.doc.node_at(pos).is_some_and(|node| node.kind().is_cell() && node.attrs().value() != attrs) {
                    edit.set_attrs(pos, &attrs);
                }
            }
            text.state.apply(edit);
            if let Some(width) = width.filter(|_| !drag.cancelled && drag.dx != 0.0) {
                text.run(id, tx, |e| table::set_width(e.begin(), cell, width));
            } else {
                text.settle();
            }
            text.border = None;
        }
        _ => {}
    }
    None
}

/// Takes what is selected somewhere else.
pub(super) fn move_selected(e: &mut Edit, to: usize, copy: bool) -> bool {
    let selection = e.selection();
    let slice = selection.content(&e.doc);
    let (from, end) = (selection.from(&e.doc), selection.to(&e.doc));
    if to >= from && to <= end {
        return false;
    }
    let to = drop_point(&e.doc, to, &slice);
    let since = e.steps.len();
    if !copy {
        e.delete_selection();
    }
    let to = e.moved(to, true, since);
    clip::put(e, to, &slice, false)
}
