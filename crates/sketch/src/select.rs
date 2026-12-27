//! What is selected, and what is at a place of the canvas: parts of `App.tsx`,
//! `groups.ts` and `selection.ts` of Excalidraw 0.18 (MIT).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::element::{Element, Name};
use crate::frames;
use crate::handle::Held;
use crate::hit::REACH;
use crate::line::LineEdit;
use crate::math::{Bounds, Point};
use crate::state::Sketch;
use crate::svg;

/// How large the letters of the names above frames are on screen.
pub const TITLE: f32 = 13.0;

/// What else counts at a place.
#[derive(Clone, Copy, Debug, Default)]
pub struct Among {
    /// Texts in shapes and at arrows for themselves.
    pub labels: bool,
    pub locked: bool,
}

impl Sketch {
    /// The selected elements from below to above.
    pub(crate) fn chosen(&self) -> Vec<Rc<Element>> {
        self.scene.live().filter(|one| self.picked.contains(&one.id)).cloned().collect()
    }

    pub(crate) fn chosen_ids(&self) -> Vec<Name> {
        self.scene.live().filter(|one| self.picked.contains(&one.id)).map(|one| one.id.clone()).collect()
    }

    /// The only one that is selected.
    pub(crate) fn single(&self) -> Option<&Rc<Element>> {
        let mut all = self.scene.live().filter(|one| self.picked.contains(&one.id));
        all.next().filter(|_| all.next().is_none())
    }

    /// Selects these elements, and with each of them the group that it is in.
    pub(crate) fn pick(&mut self, ids: impl IntoIterator<Item = Name>) {
        let ids: HashSet<Name> = ids.into_iter().collect();
        self.picked = ids.into_iter().filter(|id| self.scene.get(id).is_some()).collect();
        self.pick_groups();
    }

    /// A group is selected as a whole, unless it is the one whose elements are chosen one by one.
    pub(crate) fn pick_groups(&mut self) {
        self.groups.clear();
        if self.picked.is_empty() {
            self.inner = None;
            self.line = None;
            return;
        }
        let outer = |one: &Element| {
            let own = self.inner.as_ref().and_then(|inner| one.groups.iter().position(|group| group == inner));
            one.groups[..own.unwrap_or(one.groups.len())].last().cloned()
        };
        let wanted: HashSet<Name> = self.chosen().iter().filter_map(|one| outer(one)).collect();
        let mut sizes: HashMap<&Name, usize> = HashMap::new();
        for one in self.scene.live() {
            if let Some(group) = one.groups.iter().find(|group| wanted.contains(*group)) {
                self.picked.insert(one.id.clone());
                *sizes.entry(group).or_default() += 1;
            }
        }
        // One element alone isn't a group.
        let whole = sizes.into_iter().filter(|(_, size)| *size > 1).map(|(group, _)| group.clone());
        self.groups = whole.collect();
        self.edit_single_line();
    }

    pub(crate) fn pick_nothing(&mut self) {
        self.picked.clear();
        self.groups.clear();
        self.inner = None;
        self.line = None;
    }

    /// Lines show their points when they are selected alone.
    pub(crate) fn edit_single_line(&mut self) {
        let id = self.single().filter(|one| one.is_linear()).map(|one| one.id.clone());
        match (&self.line, id) {
            (Some(line), Some(id)) if line.id == id => {}
            (_, id) => self.line = id.map(LineEdit::new),
        }
    }

    /// The selected group that an element is in.
    pub(crate) fn group_picked<'a>(&self, element: &'a Element) -> Option<&'a Name> {
        element
            .groups
            .iter()
            .filter(|group| self.inner.as_ref() != Some(group))
            .find(|group| self.groups.contains(*group))
    }

    /// Chooses one element in its group.
    pub(crate) fn open_group(&mut self, id: &Name) {
        let Some(element) = self.scene.get(id).cloned() else { return };
        self.picked = HashSet::from([id.clone()]);
        self.groups.clear();
        self.inner = element.groups.first().cloned();
        self.line = None;
        self.edit_single_line();
    }

    /// Whether the box around what is selected shows, with its handles.
    pub(crate) fn shows_box(&self, elements: &[Rc<Element>]) -> bool {
        if self.line.as_ref().is_some_and(|line| line.open) {
            return false;
        }
        match elements {
            [] => false,
            [one] if one.is_elbow() => false,
            [one] if one.is_linear() => one.points().is_some_and(|points| points.len() > 2),
            _ => true,
        }
    }

    /// What can be made larger or turned now.
    pub(crate) fn held(&self) -> Option<Held> {
        if self.readonly || self.writing.is_some() || self.multi.is_some() {
            return None;
        }
        let chosen = self.chosen();
        if !self.shows_box(&chosen) {
            return None;
        }
        match &chosen[..] {
            [one] => Held::one(&self.scene, one),
            _ if chosen.iter().all(|one| one.locked) => None,
            _ => {
                let turns = !chosen.iter().any(|one| one.is_frame());
                Some(Held::many(self.scene.common_bounds(&chosen)?, turns))
            }
        }
    }

    pub(crate) fn reach(&self) -> f64 {
        REACH / self.eye.zoom
    }

    fn is_on_title(&self, frame: &Element, p: Point) -> bool {
        let width = f64::from(title_width(svg::frame_title(frame)));
        frames::title_box(frame, width, f64::from(TITLE) * 1.45, self.eye.zoom).has(p)
    }

    fn is_hit(&self, element: &Rc<Element>, p: Point) -> bool {
        // What is selected can be taken anywhere in its box.
        if self.picked.contains(&element.id) && self.shows_box(std::slice::from_ref(element)) {
            let room = if element.is_image() { 0.0 } else { self.reach() };
            if self.scene.in_box(element, p, room) {
                return true;
            }
        }
        self.scene.on_label(element, p)
            || self.scene.is_at(element, p, self.reach())
            || (element.is_frame() && self.is_on_title(element, p))
    }

    /// Everything at a place, the lowest first.
    pub(crate) fn all_at(&self, p: Point, among: Among) -> Vec<Rc<Element>> {
        let counts = |one: &Element| (among.locked || !one.locked) && (among.labels || one.container().is_none());
        // What is cut off by a frame can't be hit.
        let seen = |one: &Element| self.scene.frame_of(one).is_none_or(|frame| frame.frame_box().has(p));
        let all = self.scene.live().filter(|one| counts(one) && self.is_hit(one, p) && seen(one));
        let (embeds, mut others): (Vec<_>, Vec<_>) = all.cloned().partition(|one| one.is_embed());
        others.extend(embeds);
        others
    }

    /// The element that is meant at a place.
    pub(crate) fn hit(&self, p: Point, among: Among) -> Option<Rc<Element>> {
        self.hit_preferring(p, among, false)
    }

    pub(crate) fn hit_preferring(&self, p: Point, among: Among, picked: bool) -> Option<Rc<Element>> {
        let mut all = self.all_at(p, among);
        if all.len() > 1 {
            if picked && let Some(one) = all.iter().rev().find(|one| self.picked.contains(&one.id)) {
                return Some(one.clone());
            }
            // The highest is only touched by its box, and something else by itself.
            let top = &all[all.len() - 1];
            let itself = self.scene.is_at(top, p, self.reach() / 2.0) || (top.is_frame() && self.is_on_title(top, p));
            if !itself {
                all.pop();
            }
        }
        all.pop()
    }

    /// The shape or arrow that a text would be written in at a place.
    pub(crate) fn container_at(&self, p: Point) -> Option<Rc<Element>> {
        let fits = |one: &&Rc<Element>| one.can_hold_text() && !one.locked;
        let chosen = self.chosen();
        if let [one] = &chosen[..] {
            return Some(one).filter(fits).cloned();
        }
        let at = |one: &&Rc<Element>| {
            (one.is_arrow() && self.scene.is_at(one, p, self.reach())) || {
                let Bounds { x1, y1, x2, y2 } = self.scene.coords(one);
                x1 < p.x && p.x < x2 && y1 < p.y && p.y < y2
            }
        };
        self.scene.live().rev().find(at).filter(fits).cloned()
    }

    /// Whether a place is in the box around several selected elements.
    pub(crate) fn in_common_box(&self, p: Point) -> bool {
        let chosen = self.chosen();
        chosen.len() > 1 && self.scene.common_bounds(&chosen).is_some_and(|around| around.grown(self.reach()).has(p))
    }
}

pub(crate) fn title_width(title: &str) -> f32 {
    use huangnotes_base::fonts::{NORMAL, ui};
    rune::text::measure(title, &[], ui(TITLE, NORMAL), None).0
}
