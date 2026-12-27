//! Links that elements have: a sign beside each, and a line above a selected one.

use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::ui::{On, R1, bare_field, floating, icon_button};
use huangnotes_base::{CallError, Id, Window};
use rune::{Cursor, El, Key, KeyEvent, TextEdit, Tx, el, row, text};

use super::bar::EDGE;
use super::{Does, Open, act, key, panel};
use crate::element::{Element, Name};
use crate::format::safe_link;
use crate::math::{Point, pt};
use crate::state::Sketch;

const WIDTH: f32 = 340.0;
/// Of the sign beside an element, on screen.
const SIGN: f64 = 18.0;

/// Before the name of an element, in a link to it. The version of HuangNotes with Tauri has this
/// address, and Excalidraw only follows links to elements that lead to where it is itself.
const HERE: &str = "http://tauri.localhost/?element=";

/// The name of the element or the group that a link leads to.
fn element_in(link: &str) -> Option<&str> {
    let (_, name) = link.split_once("?element=").or_else(|| link.split_once("&element="))?;
    name.split('&').next()
}

/// Goes where a link leads: to the web, or to another element of the sketch.
pub fn follow(id: Id<Sketch>, w: &mut Window, link: &str, tx: &mut Tx) {
    if let Some(name) = element_in(link).map(str::to_owned) {
        return act(id, w, tx, |sketch, _, _| sketch.go_to(&name));
    }
    let known = ["http:", "https:", "mailto:"].iter().any(|scheme| link.to_lowercase().starts_with(scheme));
    if known && let Err(error) = tx.open_url(link) {
        w.fail(&CallError::new("open", format!("The address couldn't be opened ({error}).")));
    }
}

/// An address as somebody types it has no beginning.
fn completed(words: &str) -> String {
    let words = words.trim();
    let scheme = words
        .split_once(':')
        .is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic()));
    let site = !words.contains(char::is_whitespace) && words.contains('.');
    match words {
        "" => String::new(),
        _ if scheme || words.starts_with(['/', '?', '#']) => safe_link(words).to_string(),
        _ if words.contains('@') && site => format!("mailto:{words}"),
        _ if site => format!("https://{words}"),
        _ => safe_link(words).to_string(),
    }
}

impl Sketch {
    pub(super) fn open_link(&mut self, id: Id<Self>, tx: &mut Tx) {
        let Some(one) = self.single() else { return };
        let mut edit = TextEdit::new(one.link.as_deref().unwrap_or_default());
        (edit.anchor, edit.focus) = (0, edit.text.len());
        self.ui.words = edit;
        self.ui.open = Some(Open::Link);
        tx.focus_when_shown(key(id, "link-address"), false);
    }

    /// What a link can lead to: the only element that is selected, or the only group.
    pub(super) fn aim_of_link(&self) -> Option<Name> {
        if let Some(one) = self.single() {
            return Some(one.id.clone());
        }
        let mut groups = self.groups.iter();
        let group = groups.next().filter(|_| groups.next().is_none())?;
        self.chosen().iter().all(|one| one.groups.contains(group)).then(|| group.clone())
    }

    /// Copies a link that leads here from another element of this sketch.
    pub(super) fn copy_link(&self, w: &mut Window, tx: &mut Tx) {
        if let Some(name) = self.aim_of_link() {
            tx.copy(format!("{HERE}{name}"));
            w.toast("Copied. It can be the link of another element of this sketch.");
        }
    }

    /// The elements that have this name, or belong to the group that has it.
    fn named(&self, name: &str) -> Vec<Name> {
        let is = |one: &&Rc<Element>| &*one.id == name || one.groups.iter().any(|group| &**group == name);
        self.scene.live().filter(is).map(|one| one.id.clone()).collect()
    }

    /// Shows an element or a group by its name.
    fn go_to(&mut self, name: &str) {
        let ids = self.named(name);
        if !ids.is_empty() {
            self.pick(ids);
            self.zoom_to_fit(true, 1.0);
        }
    }

    /// Where the line about a link lies: above the middle of the element, but not below the
    /// panel and the tools.
    fn link_place(&self, one: &Element) -> (f32, f32) {
        let coords = self.scene.coords(one);
        let top = self.eye.to_screen(pt(coords.center().x, coords.y1));
        let room = self.room.map_or(0.0, |(width, _)| width as f32);
        let least = if self.is_narrow() { EDGE } else { EDGE + panel::WIDTH + 8.0 };
        let left = (top.x as f32 - WIDTH / 2.0).min(room - WIDTH - EDGE).max(least);
        (left, (top.y as f32 - 78.0).max(self.top()))
    }

    fn link_sign(&self, one: &Element) -> Point {
        let coords = self.scene.coords(one);
        let corner = self.eye.to_screen(pt(coords.x2, coords.y1).turned(coords.center(), one.angle));
        corner + pt(4.0, -SIGN - 4.0)
    }
}

/// The address of the selected element, with buttons to change it.
pub fn shown(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    let one = sketch.single().filter(|_| !sketch.readonly && sketch.gesture.is_none() && sketch.ui.open.is_none())?;
    let link = one.link.clone()?;
    let t = &w.theme;
    let (x, y) = sketch.link_place(one);
    let address = completed(&link);
    let words = match element_in(&link).map(|name| sketch.named(name).len()) {
        Some(0) => "An element that isn’t here any more".into(),
        Some(_) => "Another element of this sketch".into(),
        None => link.to_string(),
    };
    let words = text(words).font(ui(T3, NORMAL)).color(t.accent).truncate().grow(1.0).shrink();
    let words =
        words.key(key(id, "link-open")).role("link").label(format!("Open {link}")).focusable(true).press_on_return();
    let words = words.cursor(Cursor::Pointer).on_press(move |w: &mut Window, tx: &mut Tx| follow(id, w, &address, tx));
    let change = icon_button(t, On::Page, "pencil-simple", "Change the link", 16.0, false).key(key(id, "link-change"));
    let remove = icon_button(t, On::Page, "trash", "Remove the link", 16.0, false).key(key(id, "link-remove"));
    let base =
        floating(t, row().key(key(id, "link"))).hit().absolute(x, y).w(WIDTH).h(38.0).pl(14.0).pr(4.0).items_center();
    Some(
        base.child(words)
            .child(change.does(id, move |sketch, _, tx| sketch.open_link(id, tx)))
            .child(remove.does(id, |sketch, _, _| sketch.set_link(None))),
    )
}

/// The same line while the address is written.
pub fn edit(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> El {
    let t = &w.theme;
    let Some(one) = sketch.single() else { return el() };
    let field = bare_field(t, &sketch.ui.words, "Address of a web page").key(key(id, "link-address")).label("Link");
    let done = move |w: &mut Window, keep: bool, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, tx| {
            let link = completed(&sketch.ui.words.text);
            sketch.close();
            if keep {
                sketch.set_link(Some(&link));
            }
            tx.focus(key(id, "canvas"), false);
        });
    };
    let field = field.on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.ui.words)).on_key_preview(
        move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            match event.key {
                Key::Enter => done(w, true, tx),
                Key::Escape => done(w, false, tx),
                _ => return false,
            }
            true
        },
    );
    let base = floating(t, row().key(key(id, "link-edit"))).w(WIDTH).h(38.0).px(14.0).items_center().child(field);
    let base = base.modal_tx(false, move |w: &mut Window, tx: &mut Tx| done(w, true, tx));
    let coords = sketch.scene.coords(one);
    let top = sketch.eye.to_screen(pt(coords.center().x, coords.y1));
    let [left, up] = rune::memo::layout(&key(id, "canvas")).map_or([0.0, 0.0], |[x, y, ..]| [x, y]);
    let place = [left + top.x as f32, up + top.y as f32 - 34.0, 0.0, 0.0];
    base.anchored_rect(place, rune::Side::Top, rune::Align::Center, 6.0)
}

/// A sign beside every element that has a link. In a sketch that can only be read, a press
/// on the element itself follows it as well.
pub fn marks(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Vec<El> {
    let t = &w.theme;
    let sight = sketch.sight().grown(20.0 / sketch.eye.zoom);
    let linked = |one: &&std::rc::Rc<Element>| {
        one.link.is_some() && !sketch.picked.contains(&one.id) && sketch.scene.bounds(one).meets(&sight)
    };
    let sign = |one: &std::rc::Rc<Element>| {
        let link = one.link.clone().unwrap_or_default();
        let at = sketch.link_sign(one);
        let address = completed(&link);
        let base =
            el().key(format!("link-{}", one.id)).role("link").label(format!("Open {link}")).help(link.to_string());
        let base = base
            .absolute(at.x as f32, at.y as f32)
            .size(SIGN as f32, SIGN as f32)
            .center()
            .radius(R1)
            .hover_fill(t.tint);
        base.cursor(Cursor::Pointer)
            .child(glyph("arrow-square-out", 15.0, t.accent))
            .on_press(move |w: &mut Window, tx: &mut Tx| follow(id, w, &address, tx))
    };
    sketch.scene.live().filter(linked).map(sign).collect()
}

impl Sketch {
    /// The link of what is pressed in a sketch that can only be read.
    pub(super) fn link_at(&self, p: Point) -> Option<String> {
        let one = self.scene.live().rev().find(|one| one.link.is_some() && self.scene.bounds(one).has(p))?;
        Some(completed(one.link.as_deref()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_completed() {
        for (typed, meant) in [
            ("example.com/a", "https://example.com/a"),
            ("https://example.com", "https://example.com"),
            ("quay@example.com", "mailto:quay@example.com"),
            (" ", ""),
            ("javascript:alert(1)", "about:blank"),
        ] {
            assert_eq!(completed(typed), meant);
        }
    }
}
