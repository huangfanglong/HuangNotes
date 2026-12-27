//! A topic as it is drawn.

use huangnotes_base::fonts::{NORMAL, T1, numeral};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{R1, R2, shadows};
use huangnotes_base::words::plural;
use huangnotes_base::{Id, Window};
use rune::tok::TextStyle;
use rune::{Align, El, Tx, el, row, text};

use super::Mindmap;
use super::layout::Placed;
use super::looks::{Setting, look};
use super::model::Side;
use crate::board::names::{list_icon, name};
use crate::board::part::{act, lies};
use crate::board::space::Rect;

/// What is known about the note a topic points to: an icon, and what it says.
type Sign = (String, String);

/// How a topic is drawn besides its text and place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub selected: bool,
    /// The keyboard is with the map.
    pub active: bool,
    pub faded: bool,
}

const FADED: f32 = 0.32;

fn sign_of(mindmap: &Mindmap, note: &str) -> Sign {
    let known = &mindmap.base.known;
    match known.notes.get(note) {
        Some(note) => {
            let icon = list_icon(note.kind, note.icon.as_deref(), false);
            (icon.into(), format!("Open “{}” beside", name(note)))
        }
        None if known.ready => ("link-break".into(), "The linked note was deleted".into()),
        None => ("link-simple".into(), "Open the note beside".into()),
    }
}

/// The words of a topic, one line below the other.
fn words(t: &Theme, place: &Placed, set: &Setting, style: TextStyle) -> El {
    let unnamed = place.topic.text.is_empty();
    let style = if unnamed { TextStyle { weight: NORMAL, ..style } } else { style };
    let base = text(set.lines.join("\n")).font(style).color(if unnamed { t.ink_3 } else { t.ink });
    base.nowrap().grow(1.0).align(if place.depth == 0 { Align::Center } else { Align::Start }).a11y_hidden()
}

fn ground(t: &Theme, place: &Placed) -> Option<rune::Color> {
    match place.topic.color {
        Some(mark) => t.marks.get(usize::from(mark) - 1).copied(),
        None if place.depth == 0 => Some(t.page),
        None if place.depth == 1 => Some(t.well),
        None => None,
    }
}

fn frame(place: &Placed, at: Rect) -> El {
    lies(row().items_center().px(look(place.depth).x as f32).radius(R2), at)
}

/// A topic on its way with the pointer.
pub fn ghost(t: &Theme, mindmap: &Mindmap, place: &Placed, at: Rect) -> El {
    let set = mindmap.setting(&place.topic, place.depth);
    let base =
        frame(place, at).key("ghost").fill(ground(t, place).filter(|_| place.topic.color.is_some()).unwrap_or(t.page));
    shadows(t, base).inert().child(words(t, place, &set, mindmap.set.style(place.depth)))
}

pub fn topic(t: &Theme, mindmap: &Mindmap, id: Id<Mindmap>, place: &Placed, at: Rect, state: State) -> El {
    let State { selected, active, faded } = state;
    let (topic, set) = (&place.topic, mindmap.setting(&place.topic, place.depth));
    let mut base = frame(place, at).key(format!("topic-{}", topic.id)).role("treeitem").level(place.depth as u32 + 1);
    base = base.label(if topic.text.is_empty() { "No text".to_owned() } else { topic.text.clone() });
    base = base.a11y_selected(selected).hit().hover_group();
    if !topic.children.is_empty() {
        base = base.expanded(!topic.folded);
    }
    let marked = topic.color.is_some();
    if let Some(ground) = if selected && active && !marked { Some(t.tint) } else { ground(t, place) } {
        base = base.fill(ground);
    }
    // One frame is enough.
    if place.depth == 0 && !(selected && active) {
        base = base.border(1.5, t.ink_2);
    }
    if selected {
        base = base.outline(2.0, 1.0, if active { t.accent } else { t.line_strong });
    } else {
        let ring = el().key("ring").pin(Some(-1.0), Some(-1.0), Some(-1.0), Some(-1.0)).radius(R2 + 1.0);
        base = base.child(ring.border(1.0, t.line_strong).group_opacity(0.0, 1.0).inert());
    }
    if faded {
        base = base.opacity(FADED);
    }
    base = base.child(words(t, place, &set, mindmap.set.style(place.depth)));
    let (width, height) = (at.width as f32, at.height as f32);
    if let Some(note) = &topic.note {
        let x = width - look(place.depth).x as f32 - 19.0;
        base =
            base.child(sign_button(t, id, topic.id.clone(), sign_of(mindmap, note)).absolute(x, height / 2.0 - 11.0));
    }
    if let Some(side) = place.side
        && !topic.children.is_empty()
    {
        // A finger can't point at the topic first.
        let button = fold_button(t, id, place, selected || topic.folded || mindmap.pointer.touched);
        let top = Some(height / 2.0 - 13.0);
        base = base.child(match side {
            Side::Right => button.pin(Some(width), top, None, None),
            Side::Left => button.pin(None, top, Some(width), None),
        });
    }
    base
}

/// Leads to the note the topic points to.
fn sign_button(t: &Theme, id: Id<Mindmap>, topic: String, (icon, words): Sign) -> El {
    let base = el().key(format!("sign-{topic}")).role("button").label(words.clone()).help(words);
    base.size(22.0, 22.0)
        .center()
        .radius(R1)
        .hover_group()
        .child(glyph(&icon, 16.0, t.ink_2).group_color(t.accent))
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |mindmap, _, tx| {
                mindmap.map.select(&topic);
                mindmap.focus(tx);
                mindmap.follow();
            });
        })
}

/// The button is larger than its sign, and touches the topic so that the pointer can get
/// there without leaving it.
fn fold_button(t: &Theme, id: Id<Mindmap>, place: &Placed, shown: bool) -> El {
    let folded = place.topic.folded;
    let label = if folded { format!("Unfold {}", plural(place.hidden as u32, "topic")) } else { "Fold".into() };
    let count = text(place.hidden.to_string()).font(TextStyle { line_height: T1, ..numeral(T1, NORMAL) });
    let sign = if folded { count.color(t.ink_2) } else { glyph("minus", 10.0, t.ink_2) };
    let badge = el().min_w(18.0).h(18.0).px(4.0).center().radius(9.0).fill(t.page).border(1.0, t.line_strong);
    let badge = badge.group_border(t.accent).child(sign.group_color(t.accent).a11y_hidden());
    let base = el().key(format!("fold-{}", place.id())).role("button").label(label).min_w(26.0).h(26.0).center();
    let base = if shown { base } else { base.group_opacity(0.0, 1.0) };
    let topic = place.id().to_owned();
    base.hover_group().child(badge).on_press(move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |mindmap, _, tx| {
            mindmap.map.fold(&topic);
            if !mindmap.pointer.touched {
                mindmap.focus(tx);
            }
        });
    })
}
