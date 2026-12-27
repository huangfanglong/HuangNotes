//! Writing texts on the canvas, in shapes and at arrows, as `textWysiwyg.tsx` and `App.tsx`
//! of Excalidraw 0.18 (MIT) do it. A field lies over the place of the text meanwhile.

use std::collections::HashSet;
use std::rc::Rc;

use rune::TextEdit;

use crate::element::{Bound, Element, Kind, Name, Text, TextAlign, VerticalAlign};
use crate::gesture::Keys;
use crate::math::{Point, pt};
use crate::select::Among;
use crate::state::Sketch;
use crate::text;
use crate::tool::Tool;

/// So close to the middle of a shape a text is written in it.
const NEAR_MIDDLE: f64 = 30.0;
/// The Tab key writes this many spaces.
const TAB: &str = "    ";

pub struct Writing {
    pub id: Name,
    pub edit: TextEdit,
    /// It was there before.
    pub existed: bool,
    /// The field still has to get the keyboard.
    pub fresh: bool,
}

/// Where a text begins with another size, when the side that its lines start from stays.
fn start_with_size(element: &Element, own: &Text, width: f64, height: f64) -> Point {
    let part = match own.align {
        TextAlign::Center => 0.5,
        TextAlign::Right => 1.0,
        _ => 0.0,
    };
    let down = if own.align == TextAlign::Center && own.vertical == VerticalAlign::Middle && own.auto_resize {
        0.5
    } else {
        0.0
    };
    let from_middle = |w: f64, h: f64| pt((part - 0.5) * w, (down - 0.5) * h).turned(pt(0.0, 0.0), element.angle);
    let kept = element.middle() + from_middle(element.width, element.height);
    kept - from_middle(width, height) - pt(width / 2.0, height / 2.0)
}

impl Sketch {
    /// The text tool was pressed at a place. Returns the new text, whose width can be drawn now.
    pub(crate) fn begin_text(&mut self, p: Point, keys: Keys) -> Option<Name> {
        let among = Among { labels: true, locked: false };
        let mut at = p;
        let mut container = self.container_at(p);
        if let Some(hit) = self.hit(p, among).filter(|hit| hit.label().is_some() && hit.can_hold_text()) {
            at = hit.middle();
            container = Some(hit);
        }
        if !self.stay {
            self.tool = Tool::Select;
        }
        self.start_text(at, !keys.alt, container, false)
    }

    /// A double click: writes at a place, or in what is there.
    pub(crate) fn write_at(&mut self, p: Point, keys: Keys) {
        let container = self.container_at(p);
        let mut at = p;
        if let Some(container) = &container {
            let meant = container.label().is_some()
                || container.has_background()
                || self.scene.is_at(container, p, self.reach());
            if meant {
                at = self.middle_of(container);
            }
        }
        self.start_text(at, !keys.alt, container, true);
    }

    /// Writes in the element that is selected, if that is possible.
    pub(crate) fn write_in_picked(&mut self) -> bool {
        let Some(one) = self.single().filter(|one| !one.locked).cloned() else { return false };
        if one.is_text() {
            self.write(&one.id, true);
        } else if one.can_hold_text() {
            self.start_text(self.middle_of(&one), true, Some(one), true);
        } else {
            return false;
        }
        true
    }

    fn middle_of(&self, container: &Element) -> Point {
        if container.is_arrow() { self.scene.label_middle(container) } else { container.middle() }
    }

    fn start_text(&mut self, p: Point, middle: bool, container: Option<Rc<Element>>, at_once: bool) -> Option<Name> {
        let center = container.as_ref().filter(|_| middle).map(|one| self.middle_of(one));
        let center = center.filter(|center| center.to(p) < NEAR_MIDDLE);
        let label = container.as_ref().and_then(|container| self.scene.label_of(container));
        let within = container.as_ref().filter(|_| center.is_some() && label.is_none()).cloned();
        let among = Among { labels: true, locked: false };
        let existing = match self.single() {
            Some(one) if one.is_text() => Some(one.clone()),
            Some(_) if container.is_some() => label.cloned(),
            _ => self.hit(p, among).filter(|one| one.is_text()),
        };
        if let Some(existing) = existing {
            self.write(&existing.id, true);
            return None;
        }
        let mut own = self.style.words("");
        own.container = within.as_ref().map(|container| container.id.clone());
        if center.is_some() {
            (own.align, own.vertical) = (TextAlign::Center, VerticalAlign::Middle);
        }
        let (width, height) = text::size("", &own.font, own.size, own.line_height);
        let mut place = center.unwrap_or(p);
        if let Some(container) = within.as_ref().filter(|container| !container.is_arrow()) {
            // It has to have room for one letter.
            let (w, h) = (text::least_container_width(&own), text::least_container_height(&own));
            self.scene.change(&container.id, |one| {
                (one.width, one.height) = (one.width.max(w), one.height.max(h));
            });
            place = self.scene.get(&container.id).map_or(place, |one| one.middle());
        }
        let by = match own.align {
            TextAlign::Center => width / 2.0,
            TextAlign::Right => width,
            _ => 0.0,
        };
        let down = if own.vertical == VerticalAlign::Middle { height / 2.0 } else { 0.0 };
        let mut one = self.style.draw(Kind::Text(own), place - pt(by, down));
        (one.width, one.height, one.roundness) = (width, height, None);
        one.frame = self.scene.frame_at(p);
        if let Some(container) = &container {
            (one.groups, one.angle) = (container.groups.clone(), container.angle);
        }
        let id = one.id.clone();
        let above = within.as_ref().and_then(|container| self.scene.place(&container.id)).map(|at| at + 1);
        self.scene.insert(above, vec![Rc::new(one)]);
        if let Some(container) = &within {
            self.scene.bind(&container.id, Bound { id: id.clone(), text: true });
        }
        if at_once || container.is_some() {
            self.write(&id, false);
            return None;
        }
        Some(id)
    }

    /// The width of a new text was drawn, or it was only a click.
    pub(crate) fn write_drawn(&mut self, id: &Name) {
        let Some(one) = self.scene.get(id).cloned() else { return };
        if one.text().is_some_and(|own| one.width < text::least_width(own)) {
            self.scene.change(id, |one| {
                if let Some(text) = one.text_mut() {
                    text.auto_resize = true;
                }
            });
        }
        self.write(id, false);
    }

    fn write(&mut self, id: &Name, existed: bool) {
        let Some(one) = self.scene.get(id).cloned() else { return };
        let Some(own) = one.text() else { return };
        if let Some(container) = self.scene.container_of(&one) {
            self.heights.entry(container.id.clone()).or_insert(container.height);
        }
        let mut edit = TextEdit::new(&*own.original);
        (edit.anchor, edit.focus) = (0, edit.text.len());
        self.writing = Some(Writing { id: id.clone(), edit, existed, fresh: true });
        self.pick_nothing();
        self.written();
    }

    /// The words in the field are other ones now.
    pub(crate) fn written(&mut self) {
        let Some(writing) = &mut self.writing else { return };
        let cleaned = text::clean(&writing.edit.text);
        if cleaned != writing.edit.text {
            let end = writing.edit.focus;
            writing.edit.amend_text(cleaned);
            let end = (end..=writing.edit.text.len()).find(|at| writing.edit.text.is_char_boundary(*at)).unwrap_or(0);
            (writing.edit.anchor, writing.edit.focus) = (end, end);
        }
        let (id, words) = (writing.id.clone(), writing.edit.text.clone());
        self.put_words(&id, &words);
    }

    fn put_words(&mut self, id: &Name, words: &str) {
        let Some(one) = self.scene.get(id).cloned() else { return };
        let Some(own) = one.text() else { return };
        let container = self.scene.container_of(&one).cloned();
        let most = match &container {
            Some(container) => Some(text::most_width(container, own)),
            None => (!own.auto_resize).then_some(one.width),
        };
        let wrapped = most.map_or_else(|| text::clean(words), |most| text::wrapped(words, &own.font, own.size, most));
        let (width, height) = text::size(&wrapped, &own.font, own.size, own.line_height);
        let width = if own.auto_resize { width } else { one.width };
        let mut place = start_with_size(&one, own, width, height);
        if let Some(container) = container.filter(|container| !container.is_arrow()) {
            // The shape grows with its text, and becomes as small again as it was.
            let before = self.heights.get(&container.id).copied().unwrap_or(container.height);
            let needed = text::container_side(height, &container);
            let most = text::most_height(&container, height);
            if height > most {
                self.scene.change(&container.id, |container| container.height = needed);
            } else if container.height > before && height < most {
                self.scene.change(&container.id, |container| container.height = needed.max(before));
            }
            if let Some(container) = self.scene.get(&container.id) {
                place = text::place_in(&self.scene, container, own, width, height);
            }
            self.scene.follow(&container.id, &HashSet::new(), None);
        }
        self.scene.change(id, |one| {
            (one.x, one.y, one.width, one.height) = (place.x, place.y, width, height);
            if let Some(text) = one.text_mut() {
                (text.text, text.original) = (wrapped.into(), words.into());
            }
        });
        self.scene.follow(id, &HashSet::new(), None);
    }

    /// The writing is over. A text without letters goes away.
    pub(crate) fn finish_writing(&mut self) {
        self.end_writing(false);
    }

    pub(crate) fn end_writing(&mut self, by_keyboard: bool) {
        let Some(writing) = self.writing.take() else { return };
        let id = writing.id;
        let empty = writing.edit.text.trim().is_empty();
        let container = self.scene.get(&id).and_then(|one| one.container().cloned());
        if empty {
            self.scene.change(&id, |one| one.deleted = true);
            self.scene.let_go(std::slice::from_ref(&id));
        } else {
            self.scene.redraw_text(&id);
            if by_keyboard {
                self.pick([container.clone().unwrap_or_else(|| id.clone())]);
            }
        }
        if let Some(container) = &container {
            self.scene.follow(container, &HashSet::new(), None);
        }
        if empty && !writing.existed {
            // Nothing has happened, apart from what made room for the text.
            if let Some((container, height)) = container.and_then(|id| Some((id.clone(), *self.heights.get(&id)?))) {
                self.scene.change(&container, |one| one.height = height);
            }
        }
        self.settle();
    }

    /// Moves the lines that are selected in the field to the right, or back.
    pub(crate) fn indent(&mut self, back: bool) {
        let Some(writing) = &mut self.writing else { return };
        let edit = &mut writing.edit;
        let (from, to) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
        let start = edit.text[..from].rfind('\n').map_or(0, |at| at + 1);
        let starts: Vec<usize> = std::iter::once(start)
            .chain(edit.text[start..to].match_indices('\n').map(|(at, _)| start + at + 1))
            .collect();
        let mut words = edit.text.clone();
        let (mut first, mut all) = (0_isize, 0_isize);
        for at in starts.iter().rev() {
            let by = if back {
                let spaces = words[*at..].bytes().take(TAB.len()).take_while(|byte| *byte == b' ').count();
                words.replace_range(*at..at + spaces, "");
                -(spaces as isize)
            } else {
                words.insert_str(*at, TAB);
                TAB.len() as isize
            };
            all += by;
            first = by;
        }
        let place = |at: usize, by: isize| (at as isize + by).max(start as isize) as usize;
        let (from, to) = (place(from, first), place(to, all));
        edit.amend_text(words);
        let forward = edit.anchor <= edit.focus;
        (edit.anchor, edit.focus) = if forward { (from, to) } else { (to, from) };
        self.written();
        self.typed();
    }
}
