//! Cards, free texts and the words of relations as they are drawn.

use huangnotes_base::icons::glyph;
use huangnotes_base::theme::{Cloth, Theme};
use huangnotes_base::ui::{R1, R2, shadows};
use huangnotes_base::{Id, Window, pictures};
use rune::{Align, Color, Cursor, El, PixelsWrap, Tx, el, row, text};

use super::RelationMap;
use super::cards::{LABEL, PICTURE, TEXT, TITLE, label_style, text_style, title_style};
use super::items::{Card, Items, Line, Words};
use super::keys::on_focus;
use super::pointer::{About, HANDLE, takes_presses};
use crate::board::part::lies;
use crate::board::space::Rect;

fn card_key(id: &str) -> String {
    format!("card-{id}")
}

pub fn text_key(id: &str) -> String {
    format!("text-{id}")
}

fn relation_key(id: &str) -> String {
    format!("relation-{id}")
}

/// What the element with this key is about.
pub fn about_key(map: &RelationMap, key: Option<&str>) -> About {
    let key = key.unwrap_or_default();
    let relation = key.strip_prefix("relation-").map(|id| map.map.current(id));
    let relation = relation.and_then(|id| map.items().relation(&id).cloned());
    let item = key.strip_prefix("card-").or_else(|| key.strip_prefix("text-")).map(str::to_owned);
    About { item, handle: false, relation }
}

/// Something on the map that the keyboard can go to.
fn stop(base: El, id: Id<RelationMap>, key: String) -> El {
    let own = key.clone();
    takes_presses(base, id).key(key).focusable(true).hover_group().on_focus_change(
        move |w: &mut Window, on, tx: &mut Tx| {
            if on {
                on_focus(id, w, &own, tx);
            }
        },
    )
}

pub fn card(w: &Window, map: &RelationMap, id: Id<RelationMap>, card: &Card, at: Rect) -> El {
    let t = &w.theme;
    let picked = map.map.picked.contains(&card.id);
    let target = map.pointer.reach.as_ref().is_some_and(|reach| reach.over.as_ref() == Some(&card.id));
    let (width, height) = (at.width as f32, at.height as f32);
    let base = lies(el(), at).radius(R2).border(1.0, t.line_strong).hover_border(t.ink_3);
    let base = stop(base, id, card_key(&card.id)).role("group").role_description("card").label(card.label.clone());
    let base = base.fill(if target { t.tint } else { t.page }).focus_ring(2.0, 2.0, t.accent);
    let mut base = if card.gone { base.border_dash(3.0, 3.0) } else { base };
    if target {
        base = base.outline(2.0, 0.0, t.accent);
    } else if picked {
        base = base.outline(2.0, 2.0, t.accent);
    }
    if picked && map.pointer.lift().is_some() {
        base = shadows(t, base).paint_order(1);
    }
    let mut top = 0.0;
    if let Some(hash) = &card.cover {
        let picture = cover(w, hash, width, PICTURE as f32).fill(t.well).corners([R2, R2, 0.0, 0.0]);
        base = base.child(picture.absolute(0.0, 0.0).paint_order(-1).a11y_hidden());
        top = PICTURE as f32;
    }
    let ink = if card.gone { t.ink_3 } else { t.ink };
    let words = text(card.set.lines.join("\n")).font(title_style()).color(ink).nowrap().a11y_hidden();
    let title = row().absolute(TITLE.width as f32, top + TITLE.height as f32).gap(7.0);
    let title = title.children(card.icon.as_ref().map(|name| glyph(name, 16.0, t.ink_2).mt(1.0)));
    base = base.child(title.child(words));
    // The note's own colour. The frame of the card stays that of the world.
    if let Some(cloth) = card.note.as_ref().and_then(|note| note.color.as_deref()) {
        let mark = Cloth::read(Some(cloth)).mark(t.dark);
        base = base.child(el().absolute(0.0, 0.0).size(width, height).radius(R2).border(2.0, mark).inert());
    }
    if card.note.is_some() && !map.readonly {
        let shown = picked || map.pointer.touched;
        base = base.child(
            takes_presses(handle(t, shown), id).absolute(width - HANDLE as f32 / 2.0, (height - HANDLE as f32) / 2.0),
        );
    }
    base
}

/// The picture of a note, or its place until it is here. It fills the box and is cut where
/// it doesn't fit.
fn cover(w: &Window, hash: &str, width: f32, height: f32) -> El {
    /// Wide enough for a card on a sharp screen.
    const WIDTH: u32 = 160;
    /// Faces are in the upper part of a portrait.
    const FACES: f32 = 0.28;
    let base = el().size(width, height);
    let Some(image) = pictures::picture(w, hash, WIDTH) else { return base };
    let Some([own_width, own_height]) = image.size().map(|size| size.map(|n| n.max(1) as f32)) else { return base };
    let k = (width / own_width).max(height / own_height);
    let (across, down) = (own_width * k, own_height * k);
    let place = [(width - across) / 2.0, (height - down) * FACES, across, down];
    base.pixels_wrap(image.pixels(), place, PixelsWrap::Extend)
}

/// From here a line is drawn to another card.
fn handle(t: &Theme, shown: bool) -> El {
    let sign = el().size(22.0, 22.0).center().radius(11.0).fill(t.page).border(1.0, t.line_strong);
    let sign = sign.group_border(t.accent).child(glyph("arrow-right", 12.0, t.ink_2).group_color(t.accent));
    let base = el().role("button").label("Relate it to another card").help("Drag to another card to relate them");
    let base = base.size(HANDLE as f32, HANDLE as f32).center().cursor(Cursor::Crosshair);
    let base = if shown { base } else { base.group_opacity(0.0, 1.0) };
    base.hover_group().child(sign)
}

/// A free text while nobody writes it.
pub fn words(t: &Theme, map: &RelationMap, id: Id<RelationMap>, one: &Words, at: Rect) -> El {
    let base = lies(el(), at).radius(R2).hover_fill(t.panel).focus_ring(2.0, 1.0, t.accent);
    let base = stop(base, id, text_key(&one.id)).role("group").role_description("text").label(one.text.clone());
    let base = if map.map.picked.contains(&one.id) { base.outline(2.0, 1.0, t.accent) } else { base };
    let words = text(one.set.lines.join("\n")).font(text_style()).color(t.ink_2).nowrap().a11y_hidden();
    base.child(words.absolute(TEXT.width as f32, TEXT.height as f32))
}

/// The words of a relation. Without any it is still there for the keyboard.
pub fn relation(t: &Theme, map: &RelationMap, id: Id<RelationMap>, items: &Items, line: &Line) -> El {
    let edge = line.edge;
    let picked = map.map.relation == edge.id;
    let says = if edge.label.is_empty() { "related to" } else { &edge.label };
    let sentence = format!("{} {says} {}", items.name(&edge.from), items.name(&edge.to));
    let base = stop(lies(el(), line.label).radius(R1), id, relation_key(&map.map.origin(line.id())))
        .role("button")
        .label(sentence);
    if edge.label.is_empty() {
        return base;
    }
    let words = text(edge.label.clone()).font(label_style()).align(Align::Center).truncate();
    let (ink, over): (Color, Color) = if picked { (t.accent, t.accent) } else { (t.ink_2, t.ink) };
    base.fill(t.page).px(LABEL.x as f32).child(words.w_full().color(ink).group_color(over).a11y_hidden())
}
