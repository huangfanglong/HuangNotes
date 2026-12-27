//! What a link leads to, shown while the pointer rests on it.

use std::time::Duration;

use huangnotes_base::fonts::{FIRM, NORMAL, STRONG, T1, T2, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::pictures;
use huangnotes_base::tasks::Timer;
use huangnotes_base::theme::Theme;
use huangnotes_base::types::Note;
use huangnotes_base::ui::{R1, R3, floating, keys};
use huangnotes_base::{CallError, Id, Window, api, with};
use rune::text::Affinity;
use rune::{Align, Cursor, Side, Tx, col, el, row, text};
use serde_json::{Value, json};

use super::bars::Bar;
use super::block::Rect;
use super::flow::Flow;
use super::text::Text;
use crate::commands::mark_range;
use crate::host::host;
use crate::model::MarkKind;

const ON: Duration = Duration::from_millis(420);
const OFF: Duration = Duration::from_millis(160);

#[derive(Default)]
pub(super) struct Peek {
    /// The link under the pointer, by where it begins.
    over: Option<usize>,
    timer: Timer,
    shown: Option<Shown>,
}

struct Shown {
    from: usize,
    to: usize,
    address: String,
    /// The note it leads to, and its first lines.
    note: Option<(Box<Note>, String)>,
}

/// The first lines of a text.
fn opening(doc: &Value) -> String {
    fn walk(node: &Value, out: &mut String) {
        if out.len() > 700 {
            return;
        }
        out.push_str(node["text"].as_str().unwrap_or_default());
        node["content"].as_array().into_iter().flatten().for_each(|child| walk(child, out));
        if node["type"] == "paragraph" {
            out.push(' ');
        }
    }
    let mut out = String::new();
    walk(doc, &mut out);
    out.trim().chars().take(240).collect()
}

/// The pointer is somewhere else now. Says whether it is over a link.
pub(super) fn follow(id: Id<Text>, part: &mut Text, x: f32, y: f32) -> bool {
    let link = {
        let flow = part.flow.borrow();
        let gutter = flow.frame().map_or(0.0, |frame| frame.gutter);
        let letter = flow.letter_at(x - gutter, y);
        letter.and_then(|letter| Some((letter.pos(), letter.mark(MarkKind::Link)?.attrs.text("href").to_owned())))
    };
    let Some((pos, address)) = link else {
        leave(id, part);
        return false;
    };
    let at = part.state.doc().resolve(pos + 1);
    let (from, to) = mark_range(&at, MarkKind::Link, Some(&json!({ "href": address }))).unwrap_or((pos, pos + 1));
    if part.peek.over == Some(from) {
        return true;
    }
    part.peek.over = Some(from);
    if part.peek.shown.as_ref().is_some_and(|shown| shown.from == from) {
        part.peek.timer.stop();
        return true;
    }
    part.peek.timer.set(ON, async move {
        let note = match address.strip_prefix("note:") {
            None => None,
            // A note that is gone has nothing to show.
            Some(note) => match api::call::<Note>("note.get", json!({ "id": note })).await {
                Ok(note) => {
                    let words = note.meta.text("synopsis").map(str::to_owned);
                    let words = words.or_else(|| note.content.as_ref().map(opening)).unwrap_or_default();
                    Some((Box::new(note), words))
                }
                Err(_) => return,
            },
        };
        with(move |w, _| {
            if let Some(part) = w.get_mut(id).filter(|part| part.peek.over == Some(from)) {
                part.peek.shown = Some(Shown { from, to, address, note });
            }
        })
        .await;
    });
    true
}

/// The pointer has left what was under it.
pub(super) fn leave(id: Id<Text>, part: &mut Text) {
    if part.peek.over.take().is_none() {
        return;
    }
    part.peek.timer.set(OFF, async move {
        with(move |w, _| {
            if let Some(part) = w.get_mut(id) {
                part.peek.shown = None;
            }
        })
        .await;
    });
}

pub(super) fn hide(part: &mut Text) {
    part.peek = Peek::default();
}

/// Goes where a link leads.
pub(super) fn go(w: &mut Window, address: &str, beside: bool, tx: &mut Tx) {
    if let Some(note) = address.strip_prefix("note:") {
        (host(w).open)(w, note, beside, tx);
    } else if crate::typing::is_link(address)
        && let Err(error) = tx.open_url(address)
    {
        w.fail(&CallError::new("open", format!("The address couldn’t be opened ({error}).")));
    }
}

pub(super) fn bar(id: Id<Text>, part: &Text, flow: &Flow, w: &Window, t: &Theme) -> Option<Bar> {
    let shown = part.peek.shown.as_ref()?;
    let size = part.state.doc().content().size();
    if shown.to > size {
        return None;
    }
    let (from, to) = (flow.caret(shown.from, Affinity::Downstream)?, flow.caret(shown.to, Affinity::Upstream)?);
    let at = if (from.y - to.y).abs() < 4.0 { Rect::new(from.x, from.y, to.x - from.x, from.h) } else { from };
    let base = row()
        .key("peek-go")
        .role("button")
        .cursor(Cursor::Pointer)
        .w_full()
        .hover_fill(t.panel)
        .preserve_focus_on_press(true);
    let content = match &shown.note {
        Some((note, words)) => {
            let title = if note.locked { "Protected note" } else { &note.title };
            let title = if title.is_empty() { "Untitled" } else { title };
            let mut lines = col().grow(1.0).shrink().gap(3.0);
            lines = lines.child(text(title.to_owned()).font(ui(T3, STRONG)).color(t.ink).wrap());
            if !words.is_empty() {
                lines = lines.child(text(words.clone()).font(ui(T2, NORMAL)).color(t.ink_2).wrap().max_lines(4));
            }
            let cover = note.meta.text("cover").map(|file| pictures::filling(w, file, 160).size(62.0, 78.0).radius(R1));
            base.label(title.to_owned()).px(14.0).py(12.0).gap(12.0).items_start().children(cover).child(lines).w(340.0)
        }
        None => base
            .label(shown.address.clone())
            .px(12.0)
            .py(8.0)
            .gap(8.0)
            .items_center()
            .max_w(460.0)
            .child(glyph("arrow-square-out", 15.0, t.ink_2))
            .child(text(shown.address.clone()).font(ui(T3, FIRM)).color(t.ink).truncate().shrink())
            .child(text(format!("{}+click", keys::write("Mod"))).font(ui(T1, NORMAL)).color(t.ink_3)),
    };
    let address = shown.address.clone();
    let content = content.on_press(move |w: &mut Window, tx: &mut Tx| {
        let mods = tx.mods();
        if let Some(part) = w.get_mut(id) {
            hide(part);
        }
        go(w, &address, mods.shift || mods.cmd || mods.ctrl, tx);
    });
    let sheet = floating(t, el().child(content)).clip_rounded(R3).on_hover_change(
        move |w: &mut Window, over: bool, _: &mut Tx| {
            let Some(part) = w.get_mut(id) else { return };
            if over {
                // The pointer may go from the link to what it shows.
                part.peek.over = part.peek.shown.as_ref().map(|shown| shown.from);
                part.peek.timer.stop();
            } else {
                leave(id, part);
            }
        },
    );
    Some(Bar { name: "peek", at, side: Side::Bottom, align: Align::Center, gap: 8.0, content: sheet })
}
