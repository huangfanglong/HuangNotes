//! The order of elements from below to above, and putting them in line: `zindex.ts`,
//! `align.ts`, `distribute.ts` and `actionFlip.ts` of Excalidraw 0.18 (MIT).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::element::{Element, Kind, Name};
use crate::math::{Point, pt};
use crate::scene::Scene;

/// Which part of elements is put in line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    Middle,
    End,
}

type All = Vec<Rc<Element>>;

/// The first and the last of the elements for which something is true.
fn range(all: &[Rc<Element>], is: impl Fn(&Element) -> bool) -> Option<(usize, usize)> {
    Some((all.iter().position(|one| is(one))?, all.iter().rposition(|one| is(one))?))
}

fn in_frame(element: &Element, frame: &str) -> bool {
    element.frame.as_deref() == Some(frame) || &*element.id == frame
}

/// Those that move, and what was deleted between them.
fn moving(all: &[Rc<Element>], ids: &HashSet<Name>) -> Vec<usize> {
    let (mut out, mut gone) = (Vec::new(), Vec::new());
    for (at, one) in all.iter().enumerate() {
        if ids.contains(&one.id) {
            out.append(&mut gone);
            out.push(at);
        } else if one.deleted && (at == gone.last().or(out.last()).map_or(usize::MAX, |last| last + 1)) {
            gone.push(at);
        } else {
            gone.clear();
        }
    }
    out
}

/// Together with the text that belongs to an element, or with its container.
fn with_label(all: &[Rc<Element>], at: usize, up: bool) -> usize {
    let one = &all[at];
    let other = one.container().or_else(|| one.label());
    let other = other.and_then(|id| all.iter().position(|one| one.id == *id));
    other.map_or(at, |other| if up { at.max(other) } else { at.min(other) })
}

/// Beyond what the element at `edge` goes with one step.
fn next_place(all: &[Rc<Element>], inner: Option<&Name>, edge: usize, up: bool, frame: Option<&Name>) -> Option<usize> {
    let fits = |one: &Rc<Element>| {
        !one.deleted
            && match (frame, inner) {
                (Some(frame), _) => one.frame.as_ref() == Some(frame),
                (None, Some(inner)) => one.groups.contains(inner),
                (None, None) => true,
            }
    };
    let next = if up {
        all.iter().skip(edge + 1).position(fits).map(|at| edge + 1 + at)
    } else {
        all[..edge].iter().rposition(fits)
    }?;
    let one = &all[next];
    if let Some(inner) = inner {
        if all[edge].groups == one.groups {
            return Some(with_label(all, next, up));
        } else if !one.groups.contains(inner) {
            return None;
        }
    }
    let pick = |(first, last): (usize, usize)| if up { last } else { first };
    if frame.is_none() && (one.frame.is_some() || one.is_frame()) {
        let id = one.frame.clone().unwrap_or_else(|| one.id.clone());
        return range(all, |one| in_frame(one, &id)).map(pick);
    }
    let group = match inner {
        Some(inner) => one.groups.iter().position(|group| group == inner)?.checked_sub(1).map(|at| &one.groups[at]),
        None => one.groups.last(),
    };
    match group {
        Some(group) => range(all, |one| one.is_in_group(group)).map(pick),
        None => Some(with_label(all, next, up)),
    }
}

/// Puts the elements at some places to one end of a part of all.
fn gathered(all: &[Rc<Element>], places: &[usize], (from, to): (usize, usize), up: bool) -> All {
    let is = |at: &usize| places.binary_search(at).is_ok();
    let moved = places.iter().map(|at| all[*at].clone());
    let others = (from..=to).filter(|at| !is(at)).map(|at| all[at].clone());
    let mut out: All = all[..from].to_vec();
    if up {
        out.extend(others.chain(moved));
    } else {
        out.extend(moved.chain(others));
    }
    out.extend_from_slice(&all[to + 1..]);
    out
}

impl Scene {
    /// The elements with these names, their texts, and everything that is in their frames.
    pub fn company(&self, ids: &HashSet<Name>) -> HashSet<Name> {
        let mut all: HashSet<Name> = self
            .live()
            .filter(|one| ids.contains(&one.id) || one.container().is_some_and(|holder| ids.contains(holder)))
            .map(|one| one.id.clone())
            .collect();
        let framed = |one: &&Rc<Element>| one.frame.as_ref().is_some_and(|frame| ids.contains(frame));
        all.extend(self.live().filter(framed).map(|one| one.id.clone()));
        all
    }

    /// One step up or down. `inner` is the group whose elements are chosen one by one.
    pub fn shift(&mut self, ids: &HashSet<Name>, inner: Option<&Name>, up: bool) {
        let ids = self.company(ids);
        let mut all = self.all().to_vec();
        let places = moving(&all, &ids);
        let frames: HashSet<Name> =
            places.iter().map(|at| &all[*at]).filter(|one| one.is_frame()).map(|one| one.id.clone()).collect();
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for at in &places {
            match runs.last_mut() {
                Some((_, last)) if *last + 1 == *at => *last = *at,
                _ => runs.push((*at, *at)),
            }
        }
        if up {
            runs.reverse();
        }
        for (first, last) in runs {
            let edge = if up { last } else { first };
            let whole =
                all[first..=last].iter().any(|one| one.frame.as_ref().is_some_and(|frame| frames.contains(frame)));
            let frame = all[edge].frame.clone().filter(|_| !whole);
            let Some(target) = next_place(&all, inner, edge, up, frame.as_ref()) else { continue };
            if up && target > last {
                all[first..=target].rotate_left(last + 1 - first);
            } else if !up && target < first {
                all[target..=last].rotate_right(last + 1 - first);
            }
        }
        let moved = places.iter().map(|at| self.all()[*at].id.clone()).collect();
        self.arrange(all, Some(&moved));
    }

    /// To the very top or bottom of all, of their frame or of the group that is open.
    pub fn shift_to_end(&mut self, ids: &HashSet<Name>, inner: Option<&Name>, up: bool) {
        let ids = self.company(ids);
        let all = self.all().to_vec();
        let whole: HashSet<&Name> =
            all.iter().filter(|one| one.is_frame() && ids.contains(&one.id)).map(|one| &one.id).collect();
        let mut regular = HashSet::new();
        let mut framed: Vec<(Name, HashSet<Name>)> = Vec::new();
        for one in all.iter().filter(|one| ids.contains(&one.id)) {
            match one.frame.as_ref().filter(|frame| !whole.contains(frame)) {
                Some(frame) => match framed.iter_mut().find(|(id, _)| id == frame) {
                    Some((_, children)) => {
                        children.insert(one.id.clone());
                    }
                    None => framed.push((frame.clone(), HashSet::from([one.id.clone()]))),
                },
                None => {
                    regular.insert(one.id.clone());
                }
            }
        }
        let mut next = all;
        let mut moved = HashSet::new();
        let rounds = framed.iter().map(|(frame, children)| (Some(frame), children)).chain([(None, &regular)]);
        for (frame, ids) in rounds {
            let places = moving(&next, ids);
            let (Some(first), Some(last)) = (places.first(), places.last()) else { continue };
            let bounds = match (frame, inner) {
                (Some(frame), _) => range(&next, |one| in_frame(one, frame)),
                (None, Some(inner)) => range(&next, |one| one.is_in_group(inner)),
                (None, None) => Some((0, next.len() - 1)),
            };
            let Some((start, end)) = bounds else { continue };
            let part = if up { (*first, end.max(*last)) } else { (start.min(*first), *last) };
            moved.extend(places.iter().map(|at| next[*at].id.clone()));
            next = gathered(&next, &places, part, up);
        }
        self.arrange(next, Some(&moved));
    }

    /// The elements in as many parts as can be moved apart from each other: groups with all
    /// that is in them, and texts with what they are written in.
    fn parts(&self, ids: &[Name]) -> Vec<All> {
        let mut parts: Vec<(Name, All)> = Vec::new();
        for one in ids.iter().filter_map(|id| self.get(id)) {
            let key = one.groups.last().unwrap_or(&one.id);
            let own = self.label_of(one).into_iter().chain([one]).cloned();
            match parts.iter_mut().find(|(name, _)| name == key) {
                Some((_, part)) => part.extend(own),
                None => parts.push((key.clone(), own.collect())),
            }
        }
        for (_, part) in &mut parts {
            let mut seen = HashSet::new();
            part.retain(|one| seen.insert(one.id.clone()));
        }
        parts.into_iter().map(|(_, part)| part).collect()
    }

    /// Moves elements, and the arrows that hold on to them follow.
    fn put_by(&mut self, part: &[Rc<Element>], by: Point) {
        let along: HashSet<Name> = part.iter().map(|one| one.id.clone()).collect();
        for one in part {
            self.change(&one.id, |one| (one.x, one.y) = (one.x + by.x, one.y + by.y));
        }
        for one in part {
            self.follow(&one.id, &along, None);
        }
    }

    pub fn align(&mut self, ids: &[Name], across: bool, side: Side) {
        let Some(all) = self.common_bounds(ids.iter().filter_map(|id| self.get(id))) else { return };
        for part in self.parts(ids) {
            let Some(own) = self.common_bounds(&part) else { continue };
            let by = match side {
                Side::Start => all.start() - own.start(),
                Side::Middle => all.center() - own.center(),
                Side::End => all.end() - own.end(),
            };
            self.put_by(&part, if across { pt(by.x, 0.0) } else { pt(0.0, by.y) });
        }
    }

    /// The same room between all of them, or between their middles if there is no room.
    pub fn distribute(&mut self, ids: &[Name], across: bool) {
        let axis = |p: Point| if across { p.x } else { p.y };
        let Some(all) = self.common_bounds(ids.iter().filter_map(|id| self.get(id))) else { return };
        let boxes = self.parts(ids).into_iter().filter_map(|part| Some((self.common_bounds(&part)?, part)));
        let mut parts: Vec<_> = boxes.collect();
        if parts.len() < 2 {
            return;
        }
        parts.sort_by(|a, b| axis(a.0.center()).total_cmp(&axis(b.0.center())));
        let gaps = (parts.len() - 1) as f64;
        let used: f64 = parts.iter().map(|(own, _)| axis(own.end() - own.start())).sum();
        let step = (axis(all.end() - all.start()) - used) / gaps;
        let shifts: Vec<f64> = if step < 0.0 {
            let first = parts.iter().position(|(own, _)| axis(own.start()) == axis(all.start())).unwrap_or(0);
            let last = parts.iter().position(|(own, _)| axis(own.end()) == axis(all.end())).unwrap_or(parts.len() - 1);
            let middle = |at: usize| axis(parts[at].0.center());
            let step = (middle(last) - middle(first)) / gaps;
            let mut place = middle(first);
            let mut shift = |at: usize| {
                if at == first || at == last {
                    return 0.0;
                }
                place += step;
                place - middle(at)
            };
            (0..parts.len()).map(&mut shift).collect()
        } else {
            let mut place = axis(all.start());
            let mut shift = |own: &crate::math::Bounds| {
                let by = place - axis(own.start());
                place += step + axis(own.end() - own.start());
                by
            };
            parts.iter().map(|(own, _)| shift(own)).collect()
        };
        for ((_, part), by) in parts.iter().zip(shifts) {
            self.put_by(part, if across { pt(by, 0.0) } else { pt(0.0, by) });
        }
    }

    /// Mirrors elements. Arrows that hold on to something change their direction instead.
    pub fn flip(&mut self, ids: &HashSet<Name>, across: bool, zoom: f64) {
        let ids = self.company(ids);
        let all: All = self.live().filter(|one| ids.contains(&one.id)).cloned().collect();
        if all.iter().all(|one| one.is_arrow() && self.is_held(one)) {
            for one in &all {
                self.change(&one.id, |one| {
                    if let Some(linear) = one.linear_mut() {
                        std::mem::swap(&mut linear.start_head, &mut linear.end_head);
                    }
                });
            }
            return;
        }
        let names: Vec<Name> = all.iter().map(|one| one.id.clone()).collect();
        let Some(before) = self.common_bounds(&all) else { return };
        self.mirror(&names, across);
        let lines: Vec<Name> = all.iter().filter(|one| one.is_linear()).map(|one| one.id.clone()).collect();
        self.hold_again(&lines, true, None, Some(zoom));
        // Arrows can reach further than before, which must not add up.
        let now = names.iter().filter_map(|id| self.get(id));
        let Some(after) = self.common_bounds(now) else { return };
        let by = before.center() - after.center();
        for id in &names {
            self.change(id, |one| (one.x, one.y) = (one.x + by.x, one.y + by.y));
        }
    }

    /// New names for groups, the same for the same one.
    pub fn new_groups(groups: &[Name], known: &mut HashMap<Name, Name>) -> Vec<Name> {
        groups.iter().map(|group| known.entry(group.clone()).or_insert_with(crate::chance::id).clone()).collect()
    }

    /// Whether these can be put in line. Frames can't.
    /// How many things are moved for themselves: groups, shapes with their text, and so on.
    pub fn units(&self, ids: &HashSet<Name>) -> usize {
        self.parts(&ids.iter().cloned().collect::<Vec<_>>()).len()
    }

    pub fn can_align(&self, ids: &HashSet<Name>) -> bool {
        ids.len() > 1
            && !ids
                .iter()
                .filter_map(|id| self.get(id))
                .any(|one| matches!(one.kind, Kind::Frame(_) | Kind::MagicFrame(_)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format;
    use serde_json::{Value, json};

    fn scene(elements: Value) -> Scene {
        Scene::new(format::read_all(Some(&elements)))
    }

    fn boxes(list: &[(&str, Value)]) -> Scene {
        let mut all = Vec::new();
        for (at, (id, more)) in list.iter().enumerate() {
            let mut one =
                json!({ "id": id, "type": "rectangle", "x": at * 100, "y": at * 10, "width": 50, "height": 40 });
            more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
            all.push(one);
        }
        scene(all.into())
    }

    fn order(scene: &Scene) -> String {
        scene.all().iter().map(|one| &*one.id).collect::<Vec<_>>().join(" ")
    }

    fn ids(list: &[&str]) -> HashSet<Name> {
        list.iter().map(|id| Name::from(*id)).collect()
    }

    #[test]
    fn elements_go_up_and_down() {
        let plain = || boxes(&[("a", json!({})), ("b", json!({})), ("c", json!({})), ("d", json!({}))]);
        let mut all = plain();
        all.shift(&ids(&["b"]), None, true);
        assert_eq!(order(&all), "a c b d");
        all.shift(&ids(&["b"]), None, true);
        all.shift(&ids(&["b"]), None, true);
        assert_eq!(order(&all), "a c d b");
        all.shift_to_end(&ids(&["d", "b"]), None, false);
        assert_eq!(order(&all), "d b a c");
        all.shift(&ids(&["a"]), None, false);
        assert_eq!(order(&all), "d a b c");
        all.shift_to_end(&ids(&["d", "b"]), None, true);
        assert_eq!(order(&all), "a c d b");
        // Their indices say the same, for the other devices.
        let indices: Vec<_> = all.all().iter().map(|one| one.index.clone()).collect();
        assert!(indices.is_sorted(), "{indices:?}");
    }

    #[test]
    fn groups_and_frames_are_passed_as_a_whole() {
        let mut all = boxes(&[
            ("a", json!({})),
            ("b", json!({ "groupIds": ["g"] })),
            ("c", json!({ "groupIds": ["g"] })),
            ("d", json!({})),
        ]);
        all.shift(&ids(&["a"]), None, true);
        assert_eq!(order(&all), "b c a d");
        // Within its group.
        all.shift(&ids(&["b"]), Some(&"g".into()), true);
        assert_eq!(order(&all), "c b a d");
        all.shift(&ids(&["b"]), Some(&"g".into()), true);
        assert_eq!(order(&all), "c b a d");
        let mut framed = boxes(&[
            ("a", json!({ "frameId": "f" })),
            ("b", json!({ "frameId": "f" })),
            ("f", json!({ "type": "frame", "name": null })),
            ("d", json!({})),
        ]);
        framed.shift(&ids(&["d"]), None, false);
        assert_eq!(order(&framed), "d a b f");
        framed.shift_to_end(&ids(&["a"]), None, true);
        assert_eq!(order(&framed), "d b f a");
    }

    #[test]
    fn elements_are_put_in_line() {
        let mut all = boxes(&[("a", json!({})), ("b", json!({ "height": 100 })), ("c", json!({ "x": 260 }))]);
        let names: Vec<Name> = ["a", "b", "c"].map(Name::from).to_vec();
        let xs = |all: &Scene| all.all().iter().map(|one| one.x).collect::<Vec<_>>();
        all.distribute(&names, true);
        assert_eq!(xs(&all), [0.0, 130.0, 260.0]);
        all.align(&names, true, Side::Start);
        assert_eq!(xs(&all), [0.0, 0.0, 0.0]);
        all.align(&names, false, Side::Middle);
        assert_eq!(all.all().iter().map(|one| one.middle().y).collect::<Vec<_>>(), [55.0, 55.0, 55.0]);
        // What lies on each other is spread by its middle.
        let mut close = boxes(&[("a", json!({ "x": 0 })), ("b", json!({ "x": 5 })), ("c", json!({ "x": 40 }))]);
        close.distribute(&names, true);
        assert_eq!(xs(&close), [0.0, 20.0, 40.0]);
    }

    #[test]
    fn elements_are_mirrored() {
        let mut all = scene(json!([
            { "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 50, "height": 40, "angle": 0.5 },
            { "id": "l", "type": "line", "x": 100, "y": 0, "points": [[0, 0], [50, 40]], "roughness": 0 },
        ]));
        let before = all.common_bounds(all.live()).unwrap();
        all.flip(&ids(&["a", "l"]), true, 1.0);
        let after = all.common_bounds(all.live()).unwrap();
        assert!(before.center().same(after.center()), "{before:?} {after:?}");
        let line = all.get("l").unwrap();
        assert!(line.x < 60.0 && line.points().unwrap()[1] == pt(-50.0, 40.0), "{line:?}");
        assert!((all.get("a").unwrap().angle - (std::f64::consts::TAU - 0.5)).abs() < 1e-9);
    }
}
