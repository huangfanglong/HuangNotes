//! What is in a frame and what isn't, as `frame.ts` and `selection.ts` of Excalidraw 0.18
//! (MIT) decide it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::element::{Element, Kind, Name};
use crate::math::{Bounds, Line, Point, pt};
use crate::scene::Scene;

type All = Vec<Rc<Element>>;

/// The lines of an element that can cross those of a frame.
fn lines(scene: &Scene, element: &Element) -> Vec<Line> {
    if element.points().is_some() {
        return scene.points_of(element).windows(2).map(|pair| Line(pair[0], pair[1])).collect();
    }
    let around = scene.coords(element);
    let center = around.center();
    let [nw, ne, se, sw] = around.corners().map(|corner| corner.turned(center, element.angle));
    let side = |x: f64, y: f64| pt(x, y).turned(center, element.angle);
    let (n, s) = (side(center.x, around.y1), side(center.x, around.y2));
    let (w, e) = (side(around.x1, center.y), side(around.x2, center.y));
    match element.kind {
        Kind::Diamond | Kind::Ellipse => vec![Line(n, w), Line(n, e), Line(s, w), Line(s, e)],
        _ => vec![
            Line(nw, ne),
            Line(sw, se),
            Line(nw, sw),
            Line(ne, se),
            Line(nw, e),
            Line(sw, e),
            Line(ne, w),
            Line(se, w),
        ],
    }
}

impl Scene {
    pub fn frame_of(&self, element: &Element) -> Option<&Rc<Element>> {
        self.get(element.frame.as_ref()?).filter(|frame| frame.is_frame())
    }

    pub fn children_of(&self, frame: &str) -> All {
        self.live().filter(|one| one.frame.as_deref() == Some(frame)).cloned().collect()
    }

    pub fn group(&self, id: &str) -> All {
        self.live().filter(|one| one.is_in_group(id)).cloned().collect()
    }

    /// The highest frame at a place.
    pub fn frame_at(&self, p: Point) -> Option<Name> {
        let at = |one: &&Rc<Element>| one.is_frame() && one.frame_box().has(p);
        self.live().rev().find(at).map(|frame| frame.id.clone())
    }

    /// Whether elements don't reach out of a frame.
    pub fn are_inside(&self, elements: &[Rc<Element>], frame: &Element) -> bool {
        self.common_bounds(elements).is_some_and(|around| frame.frame_box().holds(&around))
    }

    pub fn crosses_frame(&self, element: &Element, frame: &Element) -> bool {
        let own = lines(self, element);
        lines(self, frame).iter().any(|side| own.iter().any(|line| side.touches(line)))
    }

    /// Whether a frame lies on an element, like on a background.
    fn is_behind(&self, element: &Element, frame: &Element) -> bool {
        !frame.locked && self.coords(element).holds(&frame.frame_box())
    }

    pub fn overlaps_frame(&self, element: &Rc<Element>, frame: &Element) -> bool {
        self.are_inside(std::slice::from_ref(element), frame)
            || self.crosses_frame(element, frame)
            || self.is_behind(element, frame)
    }

    /// Whether what is outside of the frame has to be cut off. An element that doesn't touch
    /// its frame at all is seen, so that it isn't lost.
    pub fn is_cut(&self, element: &Rc<Element>, frame: &Element) -> bool {
        let seen = self.bounds(element).grown(element.stroke_width);
        !frame.frame_box().holds(&seen)
            && (self.crosses_frame(element, frame)
                || self.is_behind(element, frame)
                || (!element.groups.is_empty() && element.frame.as_ref() == Some(&frame.id)))
    }

    /// Everything that is in an area as a whole. What is in a frame counts as far as it can
    /// be seen there.
    pub fn within(&self, area: &Bounds, with_children: bool) -> All {
        let seen = |one: &Rc<Element>| {
            let around = self.bounds(one);
            match self.frame_of(one) {
                Some(frame) => {
                    let frame = frame.frame_box();
                    Bounds {
                        x1: around.x1.max(frame.x1),
                        y1: around.y1.max(frame.y1),
                        x2: around.x2.min(frame.x2),
                        y2: around.y2.min(frame.y2),
                    }
                }
                None => around,
            }
        };
        let held = |one: &&Rc<Element>| !one.locked && one.container().is_none() && area.holds(&seen(one));
        let mut all: All = self.live().filter(held).cloned().collect();
        if !with_children {
            let frames: HashSet<Name> = all.iter().filter(|one| one.is_frame()).map(|one| one.id.clone()).collect();
            all.retain(|one| one.frame.as_ref().is_none_or(|frame| !frames.contains(frame)));
        }
        all.retain(|one| self.frame_of(one).is_none_or(|frame| self.overlaps_frame(one, frame)));
        all
    }

    /// Without groups that have a frame in them. `all` is where that is looked for.
    fn without_framed_groups(elements: All, all: &[Rc<Element>]) -> All {
        let framed: HashSet<&Name> = all.iter().filter(|one| one.is_frame()).flat_map(|one| &one.groups).collect();
        elements.into_iter().filter(|one| one.groups.last().is_none_or(|group| !framed.contains(group))).collect()
    }

    fn wholly_in(&self, frame: &Element) -> All {
        let within = self.within(&frame.frame_box(), true);
        let mut all = Self::without_framed_groups(within.clone(), &within);
        all.retain(|one| match &one.frame {
            Some(own) => *own == frame.id,
            None => !one.is_frame(),
        });
        all
    }

    /// What belongs to a frame that was just drawn.
    pub fn in_new_frame(&self, frame: &Element) -> Vec<Name> {
        let live: All = self.live().cloned().collect();
        let all = Self::without_framed_groups(self.wholly_in(frame), &live);
        let mut known: HashMap<Name, bool> = HashMap::new();
        let mut out = Vec::new();
        for one in &all {
            let mut whole = true;
            if !one.groups.is_empty() {
                whole = !one.groups.iter().any(|group| known.get(group) == Some(&false)) && {
                    let group: All = one.groups.iter().flat_map(|group| self.group(group)).collect();
                    self.are_inside(&group, frame)
                };
                known.extend(one.groups.iter().map(|group| (group.clone(), whole)));
            }
            if whole {
                out.push(one.id.clone());
            }
        }
        out
    }

    /// What belongs to a frame that got another size.
    pub fn in_resized_frame(&self, frame: &Element) -> Vec<Name> {
        let before = self.children_of(&frame.id);
        let mut whole = self.wholly_in(frame);
        for one in &before {
            if self.is_behind(one, frame) && !whole.iter().any(|other| other.id == one.id) {
                whole.push(one.clone());
            }
        }
        let is_whole = |one: &Element| whole.iter().any(|other| other.id == one.id);
        // Groups stay as a whole as long as any of them is still in the frame.
        let mut kept: HashSet<Name> = whole.iter().flat_map(|one| one.groups.iter().cloned()).collect();
        let partly: All = before.iter().filter(|one| !is_whole(one)).cloned().collect();
        let mut gone: HashSet<Name> = HashSet::new();
        for one in &partly {
            if self.crosses_frame(one, frame) {
                kept.extend(one.groups.iter().cloned());
            } else if one.groups.is_empty() {
                gone.insert(one.id.clone());
            }
        }
        for one in partly.iter().filter(|one| !one.groups.is_empty()) {
            if !one.groups.iter().any(|group| kept.contains(group)) {
                gone.insert(one.id.clone());
            }
        }
        let mut out: Vec<Name> =
            before.iter().filter(|one| !gone.contains(&one.id)).map(|one| one.id.clone()).collect();
        let mut add = |id: &Name| {
            if !out.contains(id) {
                out.push(id.clone());
            }
        };
        for one in whole.iter().filter(|one| one.groups.is_empty()) {
            add(&one.id);
        }
        let groups: HashSet<Name> = whole.iter().filter_map(|one| one.groups.last().cloned()).collect();
        for group in groups {
            let members = self.group(&group);
            if members.len() > 1 && self.are_inside(&members, frame) {
                members.iter().for_each(|one| add(&one.id));
            }
        }
        out.retain(|id| self.get(id).is_some_and(|one| one.container().is_none()));
        out
    }

    /// Puts elements and their texts into a frame. What is in another one that is chosen as
    /// well stays there.
    pub fn put_in_frame(&mut self, ids: &[Name], frame: &str, chosen: &HashSet<Name>) {
        let live: All = self.live().cloned().collect();
        let all: All = ids.iter().filter_map(|id| self.get(id)).cloned().collect();
        let others: HashSet<Name> =
            all.iter().filter(|one| one.is_frame() && &*one.id != frame).map(|one| one.id.clone()).collect();
        for one in Self::without_framed_groups(all, &live) {
            let own = one.frame.as_ref();
            let stays =
                own.is_some_and(|own| others.contains(own) || (chosen.contains(&one.id) && chosen.contains(own)));
            if one.is_frame() || stays {
                continue;
            }
            let label = self.label_of(&one).map(|label| label.id.clone());
            for id in [Some(one.id.clone()), label].into_iter().flatten() {
                self.change(&id, |one| one.frame = Some(frame.into()));
            }
        }
    }

    pub fn take_from_frame(&mut self, ids: &[Name]) {
        for id in ids {
            let Some(one) = self.get(id).filter(|one| one.frame.is_some()).cloned() else { continue };
            let label = self.label_of(&one).map(|label| label.id.clone());
            for id in [Some(one.id.clone()), label].into_iter().flatten() {
                self.change(&id, |one| one.frame = None);
            }
        }
    }

    /// Those of some elements that a frame takes in when they are dropped there: as a
    /// whole group, if they are in one.
    pub fn eligible(&self, ids: &[Name], frame: &Element) -> Vec<Name> {
        let all: All = ids.iter().filter_map(|id| self.get(id)).cloned().collect();
        let all = Self::without_framed_groups(all.clone(), &all);
        let others: HashSet<Name> =
            all.iter().filter(|one| one.is_frame() && one.id != frame.id).map(|one| one.id.clone()).collect();
        let mut done = HashSet::new();
        let mut out = Vec::new();
        for one in &all {
            if one.is_frame() || one.frame.as_ref().is_some_and(|own| others.contains(own)) {
                continue;
            }
            match one.groups.last() {
                None if self.overlaps_frame(one, frame) => out.push(one.id.clone()),
                Some(group) if done.insert(group.clone()) => {
                    let group: All = all.iter().filter(|one| one.is_in_group(group)).cloned().collect();
                    if group.iter().any(|one| self.overlaps_frame(one, frame)) {
                        out.extend(group.iter().map(|one| one.id.clone()));
                    }
                }
                _ => {}
            }
        }
        out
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

    fn names(all: &[Rc<Element>]) -> Vec<&str> {
        all.iter().map(|one| &*one.id).collect()
    }

    #[test]
    fn a_frame_takes_what_is_wholly_in_it() {
        let shape = |id: &str, x: f64, more: Value| {
            let mut one = json!({ "id": id, "type": "rectangle", "x": x, "y": 10, "width": 40, "height": 40 });
            more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
            one
        };
        let all = scene(json!([
            shape("in", 10.0, json!({})),
            shape("half", 180.0, json!({})),
            shape("out", 400.0, json!({})),
            shape("g1", 60.0, json!({ "groupIds": ["g"] })),
            shape("g2", 300.0, json!({ "groupIds": ["g"] })),
            shape("locked", 110.0, json!({ "locked": true })),
            { "id": "f", "type": "frame", "x": 0, "y": 0, "width": 200, "height": 100, "name": null },
        ]));
        let frame = all.get("f").unwrap().clone();
        assert_eq!(all.in_new_frame(&frame), ["in".into()] as [Name; 1]);
        assert_eq!(names(&all.within(&frame.frame_box(), false)), ["in", "g1", "f"]);
        assert!(all.overlaps_frame(all.get("half").unwrap(), &frame));
        assert!(!all.overlaps_frame(all.get("out").unwrap(), &frame));
        assert!(all.is_cut(all.get("half").unwrap(), &frame) && !all.is_cut(all.get("in").unwrap(), &frame));
        assert_eq!(all.frame_at(pt(50.0, 50.0)).as_deref(), Some("f"));
    }

    #[test]
    fn a_smaller_frame_lets_go_of_what_is_outside() {
        let mut all = scene(json!([
            { "id": "a", "type": "rectangle", "x": 10, "y": 10, "width": 40, "height": 40, "frameId": "f" },
            { "id": "b", "type": "rectangle", "x": 200, "y": 10, "width": 40, "height": 40, "frameId": "f" },
            { "id": "c", "type": "rectangle", "x": 80, "y": 10, "width": 40, "height": 40, "frameId": "f" },
            { "id": "d", "type": "rectangle", "x": 10, "y": 55, "width": 10, "height": 10 },
            { "id": "f", "type": "frame", "x": 0, "y": 0, "width": 100, "height": 100, "name": null },
        ]));
        let frame = all.get("f").unwrap().clone();
        // The one on its edge stays, and what it covers now is taken in.
        assert_eq!(all.in_resized_frame(&frame), ["a", "c", "d"].map(Name::from));
        all.put_in_frame(&["d".into()], "f", &HashSet::new());
        assert_eq!(names(&all.children_of("f")), ["a", "b", "c", "d"]);
        all.take_from_frame(&["a".into()]);
        assert_eq!(all.children_of("f").len(), 3);
    }
}
