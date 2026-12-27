//! What is done with everything that is selected: deleting, copying, grouping and so on,
//! as the actions of Excalidraw 0.18 (MIT) do it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::arrange::Side;
use crate::elbow::ElbowChange;
use crate::element::{Bound, Element, Kind, Name, TextAlign, VerticalAlign};
use crate::math::{Bounds, Point, pt};
use crate::scene::Scene;
use crate::state::Sketch;
use crate::text;
use crate::tool::Tool;

/// How far a copy lies beside what it was made of.
const BESIDE: f64 = 10.0;

/// Copies of elements that belong together: they name each other and nothing else.
/// `inner` and the groups around it stay the same, and so do frames that aren't copied.
pub fn copies(all: &[Rc<Element>], inner: Option<&Name>, keep_frames: bool) -> Vec<Element> {
    let ids: HashMap<Name, Name> = all.iter().map(|one| (one.id.clone(), crate::chance::id())).collect();
    let mut groups = HashMap::new();
    let copy = |one: &Rc<Element>| {
        let mut copy = (**one).clone();
        copy.id = ids[&one.id].clone();
        (copy.seed, copy.index) = (crate::chance::integer(), None);
        let own =
            inner.and_then(|inner| one.groups.iter().position(|group| group == inner)).unwrap_or(one.groups.len());
        copy.groups = Scene::new_groups(&one.groups[..own], &mut groups);
        copy.groups.extend_from_slice(&one.groups[own..]);
        let other = |id: &Name| ids.get(id).cloned();
        copy.bound =
            one.bound.iter().filter_map(|bound| Some(Bound { id: other(&bound.id)?, text: bound.text })).collect();
        copy.frame = one.frame.as_ref().and_then(|frame| other(frame).or_else(|| keep_frames.then(|| frame.clone())));
        if let Some(text) = copy.text_mut() {
            text.container = text.container.as_ref().and_then(other);
        }
        if let Some(linear) = copy.linear_mut() {
            for binding in [&mut linear.start, &mut linear.end] {
                let to = binding.as_ref().and_then(|binding| other(&binding.to));
                *binding = binding.take().zip(to).map(|(binding, to)| crate::element::Binding { to, ..binding });
            }
        }
        crate::format::touch(&mut copy);
        copy
    };
    all.iter().map(copy).collect()
}

impl Sketch {
    /// The selected elements together with what goes along with them.
    pub(crate) fn chosen_company(&self) -> Vec<Rc<Element>> {
        let ids = self.scene.company(&self.picked);
        self.scene.live().filter(|one| ids.contains(&one.id)).cloned().collect()
    }

    fn remove(&mut self, ids: &[Name]) {
        for id in ids {
            self.scene.change(id, |one| one.deleted = true);
        }
        self.scene.let_go(ids);
    }

    pub(crate) fn delete_picked(&mut self) {
        if let Some(line) = self.line.clone().filter(|line| line.open) {
            self.delete_points(&line.id, &line.chosen);
            return;
        }
        let chosen = self.chosen();
        if chosen.is_empty() {
            return;
        }
        let frames: HashSet<Name> = chosen.iter().filter(|one| one.is_frame()).map(|one| one.id.clone()).collect();
        let in_frame = |one: &Element| one.frame.as_ref().is_some_and(|frame| frames.contains(frame));
        // What was in a deleted frame stays, and is selected so that it can be deleted as well.
        let freed: Vec<Name> = self.scene.live().filter(|one| in_frame(one)).map(|one| one.id.clone()).collect();
        let mut gone: Vec<Name> = chosen.iter().filter(|one| !in_frame(one)).map(|one| one.id.clone()).collect();
        let held =
            |one: &&Rc<Element>| one.container().is_some_and(|holder| gone.contains(holder)) && !gone.contains(&one.id);
        let labels: Vec<Name> = self.scene.live().filter(held).map(|one| one.id.clone()).collect();
        gone.extend(labels);
        self.remove(&gone);
        for id in &freed {
            self.scene.change(id, |one| one.frame = None);
        }
        let inner = self.inner.take();
        self.pick_nothing();
        if !freed.is_empty() {
            let whole = freed.into_iter().filter(|id| self.scene.get(id).is_some_and(|one| one.container().is_none()));
            let whole: Vec<Name> = whole.collect();
            self.pick(whole);
        } else if let Some(inner) = inner {
            // The next one of the group that is open.
            let left = self.scene.group(&inner);
            if let Some(next) = left.first() {
                self.inner = (left.len() > 1).then_some(inner);
                self.pick([next.id.clone()]);
            }
        }
        self.cropping = None;
        self.tool = Tool::Select;
        self.settle();
    }

    fn delete_points(&mut self, id: &Name, chosen: &[usize]) {
        let Some(line) = self.scene.get(id).cloned() else { return };
        let count = line.points().map_or(0, |points| points.len());
        if chosen.is_empty() || count == 0 {
            return;
        }
        if count - chosen.len().min(count) < 2 {
            self.remove(std::slice::from_ref(id));
            self.pick_nothing();
            return self.settle();
        }
        self.scene.delete_points(id, chosen);
        for (end, at) in [(crate::bind::End::Start, 0), (crate::bind::End::End, count - 1)] {
            if chosen.contains(&at) {
                let free = crate::bind::Hold::Nothing;
                let keep = crate::bind::Hold::Keep;
                let (start, end) = if end == crate::bind::End::Start { (free, keep) } else { (keep, free) };
                self.scene.hold(id, &start, &end);
            }
        }
        if let Some(edit) = &mut self.line {
            edit.chosen = vec![chosen[0].saturating_sub(1)];
        }
        self.settle();
    }

    /// Deletes what the eraser has touched.
    pub(crate) fn erase(&mut self) {
        let erased = std::mem::take(&mut self.erased);
        let gone = |one: &&Rc<Element>| {
            let has = |id: Option<&Name>| id.is_some_and(|id| erased.contains(id));
            erased.contains(&one.id) || has(one.frame.as_ref()) || has(one.container())
        };
        let gone: Vec<Name> = self.scene.live().filter(gone).map(|one| one.id.clone()).collect();
        self.remove(&gone);
    }

    pub(crate) fn duplicate(&mut self) {
        if let Some(line) = self.line.clone().filter(|line| line.open) {
            if !line.chosen.is_empty() {
                let new = self.scene.double_points(&line.id, &line.chosen);
                if let Some(edit) = &mut self.line {
                    edit.chosen = new;
                }
                self.settle();
            }
            return;
        }
        self.double_picked(pt(BESIDE, BESIDE), false);
        self.settle();
    }

    /// Copies what is selected, and selects the copies. They lie right above what they were
    /// made of, or above everything.
    pub(crate) fn double_picked(&mut self, by: Point, on_top: bool) {
        let all = self.chosen_company();
        if all.is_empty() {
            return;
        }
        let new: Vec<Rc<Element>> = copies(&all, self.inner.as_ref(), true)
            .into_iter()
            .map(|mut one| {
                (one.x, one.y) = (one.x + by.x, one.y + by.y);
                Rc::new(one)
            })
            .collect();
        // Groups, frames and texts with their shape stay together.
        let part = |one: &Element| {
            let frame = one.frame.as_ref().filter(|frame| self.picked.contains(*frame));
            let own = self.group_picked(one).or(frame).or_else(|| one.container());
            own.unwrap_or(&one.id).clone()
        };
        let whole = |one: &Element| {
            let copied_frame = one.frame.as_ref().is_some_and(|frame| new.iter().any(|other| other.id == *frame));
            one.container().is_none() && !copied_frame
        };
        let picked: Vec<Name> = new.iter().filter(|one| whole(one)).map(|one| one.id.clone()).collect();
        if on_top {
            self.scene.insert(None, new);
        } else {
            let parts: Vec<Name> = all.iter().map(|one| part(one)).collect();
            let mut order = self.scene.all().to_vec();
            let mut done = HashSet::new();
            for part in parts.iter().filter(|part| done.insert((*part).clone())) {
                let own: Vec<usize> = (0..all.len()).filter(|at| parts[*at] == *part).collect();
                let last = own.iter().filter_map(|at| order.iter().position(|one| one.id == all[*at].id)).max();
                let at = last.map_or(order.len(), |last| last + 1);
                order.splice(at..at, own.iter().map(|at| new[*at].clone()));
            }
            let moved = new.iter().map(|one| one.id.clone()).collect();
            self.scene.arrange(order, Some(&moved));
        }
        self.pick(picked);
    }

    /// Whether what is selected can become a group.
    pub(crate) fn can_group(&self) -> bool {
        let chosen = self.with_labels();
        let one_group =
            |all: &[Rc<Element>]| all[0].groups.iter().any(|group| all.iter().all(|one| one.is_in_group(group)));
        let framed = |all: &[Rc<Element>]| {
            all.iter().any(|one| one.frame.as_ref().is_some_and(|frame| self.picked.contains(frame)))
        };
        self.chosen().len() > 1 && !one_group(&chosen) && !framed(&chosen)
    }

    fn with_labels(&self) -> Vec<Rc<Element>> {
        let picked = |one: &&Rc<Element>| {
            self.picked.contains(&one.id) || one.container().is_some_and(|holder| self.picked.contains(holder))
        };
        self.scene.live().filter(picked).cloned().collect()
    }

    pub(crate) fn group(&mut self) {
        if !self.can_group() {
            return;
        }
        let members = self.with_labels();
        let frames: HashSet<&Option<Name>> = members.iter().map(|one| &one.frame).collect();
        let ids: HashSet<Name> = members.iter().map(|one| one.id.clone()).collect();
        if frames.len() > 1 {
            let all: Vec<Name> = ids.iter().cloned().collect();
            self.scene.take_from_frame(&all);
        }
        let new = crate::chance::id();
        for id in &ids {
            let inner = self.inner.clone();
            self.scene.change(id, |one| {
                let at = inner.and_then(|inner| one.groups.iter().position(|group| *group == inner));
                one.groups.insert(at.unwrap_or(one.groups.len()), new.clone());
            });
        }
        // They come together where the highest of them is.
        let all = self.scene.all();
        let last = all.iter().rposition(|one| ids.contains(&one.id)).unwrap_or(0);
        let (mut order, mut together) = (Vec::new(), Vec::new());
        for (at, one) in all.iter().enumerate() {
            if ids.contains(&one.id) {
                together.push(one.clone())
            } else {
                order.push(one.clone())
            }
            if at == last {
                order.append(&mut together);
            }
        }
        self.scene.arrange(order, Some(&ids));
        self.pick(ids);
        self.settle();
    }

    pub(crate) fn ungroup(&mut self) {
        if self.groups.is_empty() {
            return;
        }
        let groups = std::mem::take(&mut self.groups);
        let members: Vec<Rc<Element>> =
            self.scene.live().filter(|one| one.groups.iter().any(|group| groups.contains(group))).cloned().collect();
        for one in &members {
            self.scene.change(&one.id, |one| one.groups.retain(|group| !groups.contains(group)));
        }
        // Each for itself may be outside of the frame that they were in together.
        self.update_frames(None);
        let whole: Vec<Name> =
            self.chosen().iter().filter(|one| one.container().is_none()).map(|one| one.id.clone()).collect();
        self.pick(whole);
        self.settle();
    }

    pub(crate) fn lock(&mut self, locked: bool) {
        for one in self.with_labels() {
            self.scene.change(&one.id, |one| one.locked = locked);
        }
        self.settle();
    }

    /// Whether everything that is selected is locked.
    pub(crate) fn is_locked(&self) -> bool {
        let chosen = self.chosen();
        !chosen.is_empty() && chosen.iter().all(|one| one.locked)
    }

    pub(crate) fn unlock_all(&mut self) {
        let locked: Vec<Name> = self.scene.live().filter(|one| one.locked).map(|one| one.id.clone()).collect();
        for id in &locked {
            self.scene.change(id, |one| one.locked = false);
        }
        self.pick(locked);
        self.settle();
    }

    pub(crate) fn has_locked(&self) -> bool {
        self.scene.live().any(|one| one.locked)
    }

    pub(crate) fn pick_all(&mut self) {
        if let Some(line) = &mut self.line
            && line.open
        {
            let count = self.scene.get(&line.id).and_then(|line| line.points()).map_or(0, |points| points.len());
            line.chosen = (0..count).collect();
            return;
        }
        let whole = |one: &&Rc<Element>| !one.locked && one.container().is_none();
        let all: Vec<Rc<Element>> = self.scene.live().filter(whole).cloned().collect();
        let framed = |one: &Element| one.frame.as_ref().is_some_and(|frame| all.iter().any(|other| other.id == *frame));
        let ids: Vec<Name> = all.iter().filter(|one| !framed(one)).map(|one| one.id.clone()).collect();
        self.tool = Tool::Select;
        self.inner = None;
        self.pick(ids);
    }

    pub(crate) fn shift(&mut self, up: bool, all_the_way: bool) {
        let inner = self.inner.clone();
        if all_the_way {
            self.scene.shift_to_end(&self.picked, inner.as_ref(), up);
        } else {
            self.scene.shift(&self.picked, inner.as_ref(), up);
        }
        self.settle();
    }

    pub(crate) fn can_align(&self) -> bool {
        self.scene.can_align(&self.picked)
    }

    pub(crate) fn align(&mut self, across: bool, side: Side) {
        if self.can_align() {
            let ids = self.chosen_ids();
            self.scene.align(&ids, across, side);
            self.update_frames(None);
            self.settle();
        }
    }

    pub(crate) fn distribute(&mut self, across: bool) {
        if self.can_align() {
            let ids = self.chosen_ids();
            self.scene.distribute(&ids, across);
            self.update_frames(None);
            self.settle();
        }
    }

    pub(crate) fn flip(&mut self, across: bool) {
        if !self.picked.is_empty() {
            let picked = self.picked.clone();
            self.scene.flip(&picked, across, self.eye.zoom);
            self.update_frames(None);
            self.settle();
        }
    }

    /// Moves what is selected with the arrow keys.
    pub(crate) fn nudge(&mut self, by: Point) {
        let ids: Vec<Name> = self.chosen().iter().filter(|one| !one.locked).map(|one| one.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let origin = self.scene.copy();
        self.scene.drag(&origin, &ids, by, by * 0.0, None);
        let lines: Vec<Name> =
            self.chosen().iter().filter(|one| one.is_linear() && !one.is_elbow()).map(|one| one.id.clone()).collect();
        self.scene.hold_again(&lines, true, None, Some(self.eye.zoom));
        self.update_frames(None);
    }

    pub(crate) fn set_link(&mut self, link: Option<&str>) {
        let link: Option<Name> = link.map(str::trim).filter(|link| !link.is_empty()).map(crate::format::safe_link);
        for id in self.chosen_ids() {
            self.scene.change(&id, |one| one.link = link.clone());
        }
        self.settle();
    }

    /// Selected texts that could go into the selected shape.
    pub(crate) fn text_and_shape(&self) -> Option<(Name, Name)> {
        let chosen = self.chosen();
        let [a, b] = &chosen[..] else { return None };
        let (words, shape) = if a.is_text() { (a, b) } else { (b, a) };
        let fits = words.is_text()
            && words.container().is_none()
            && shape.can_hold_text()
            && self.scene.label_of(shape).is_none();
        fits.then(|| (words.id.clone(), shape.id.clone()))
    }

    pub(crate) fn bind_text(&mut self) {
        let Some((words, shape)) = self.text_and_shape() else { return };
        let height = self.scene.get(&shape).map_or(0.0, |one| one.height);
        self.heights.insert(shape.clone(), height);
        self.scene.change(&words, |one| {
            if let Some(text) = one.text_mut() {
                (text.container, text.auto_resize) = (Some(shape.clone()), true);
                (text.align, text.vertical) = (TextAlign::Center, VerticalAlign::Middle);
            }
        });
        self.scene.bind(&shape, Bound { id: words.clone(), text: true });
        self.scene.redraw_text(&words);
        // The text lies right above its shape.
        let mut order = self.scene.all().to_vec();
        if let Some(at) = order.iter().position(|one| one.id == words) {
            let text = order.remove(at);
            let shape = order.iter().position(|one| one.id == shape).map_or(order.len(), |at| at + 1);
            order.insert(shape, text);
            self.scene.arrange(order, Some(&HashSet::from([words.clone()])));
        }
        self.scene.follow(&shape, &HashSet::new(), None);
        self.pick([shape]);
        self.settle();
    }

    pub(crate) fn can_unbind_text(&self) -> bool {
        self.chosen().iter().any(|one| self.scene.label_of(one).is_some())
    }

    /// Takes texts out of their shapes.
    pub(crate) fn unbind_text(&mut self) {
        for shape in self.chosen() {
            let Some(label) = self.scene.label_of(&shape).cloned() else { continue };
            let Some(own) = label.text() else { continue };
            let (width, height) = text::size(&own.original, &own.font, own.size, own.line_height);
            let place = text::place_in(&self.scene, &shape, own, label.width, label.height);
            self.scene.change(&label.id, |one| {
                (one.x, one.y, one.width, one.height) = (place.x, place.y, width, height);
                if let Some(text) = one.text_mut() {
                    (text.container, text.text) = (None, text.original.clone());
                }
            });
            let before = self.heights.remove(&shape.id);
            self.scene.change(&shape.id, |one| {
                one.bound.retain(|bound| bound.id != label.id);
                one.height = before.unwrap_or(one.height);
            });
        }
        self.settle();
    }

    /// Whether only texts are selected.
    pub(crate) fn only_texts(&self) -> bool {
        let chosen = self.chosen();
        !chosen.is_empty() && chosen.iter().all(|one| one.is_text() && one.container().is_none())
    }

    /// Puts a rectangle around each of the selected texts.
    pub(crate) fn wrap_texts(&mut self) {
        let mut shapes = Vec::new();
        for words in self.chosen().into_iter().filter(|one| one.is_text() && one.container().is_none()) {
            let mut shape = self.style.draw(Kind::Rectangle, words.at() - pt(text::PADDING, text::PADDING));
            (shape.width, shape.height) =
                (words.width.ceil() + text::PADDING * 2.0, words.height.ceil() + text::PADDING * 2.0);
            (shape.angle, shape.opacity) = (words.angle, 100.0);
            (shape.groups, shape.frame) = (words.groups.clone(), words.frame.clone());
            shape.bound = words.bound.clone();
            shape.bound.push(Bound { id: words.id.clone(), text: true });
            let id = shape.id.clone();
            let at = self.scene.place(&words.id);
            self.scene.insert(at, vec![Rc::new(shape)]);
            // Arrows that lead to the text lead to the shape from now on.
            for bound in &words.bound {
                self.scene.change(&bound.id, |one| {
                    if let Some(linear) = one.linear_mut() {
                        for binding in [&mut linear.start, &mut linear.end].into_iter().flatten() {
                            if binding.to == words.id {
                                binding.to = id.clone();
                            }
                        }
                    }
                });
            }
            self.scene.change(&words.id, |one| {
                one.bound.clear();
                if let Some(text) = one.text_mut() {
                    (text.container, text.auto_resize) = (Some(id.clone()), true);
                    (text.align, text.vertical) = (TextAlign::Center, VerticalAlign::Middle);
                }
            });
            self.scene.redraw_text(&words.id);
            self.scene.follow(&id, &HashSet::new(), None);
            shapes.push(id);
        }
        self.pick(shapes);
        self.settle();
    }

    /// Texts that were given a width take as much as they need again.
    pub(crate) fn fit_texts(&mut self) {
        for one in self.chosen() {
            if one.text().is_some_and(|text| !text.auto_resize) {
                let words: Option<Name> = one.text().map(|text| text.original.clone());
                self.scene.change(&one.id, |one| {
                    if let (Some(text), Some(words)) = (one.text_mut(), words) {
                        (text.auto_resize, text.text) = (true, words);
                    }
                });
                self.scene.redraw_text(&one.id);
            }
        }
        self.settle();
    }

    pub(crate) fn has_narrow_text(&self) -> bool {
        self.chosen().iter().any(|one| one.text().is_some_and(|text| !text.auto_resize && text.container.is_none()))
    }

    /// Puts a frame around what is selected.
    pub(crate) fn wrap_in_frame(&mut self) {
        let chosen = self.chosen();
        if chosen.is_empty() || chosen.iter().any(|one| one.is_frame()) {
            return;
        }
        const ROOM: f64 = 16.0;
        let around = self.scene.common_bounds(&chosen).unwrap_or(Bounds::NONE).grown(ROOM);
        let mut frame = self.style.draw(Kind::Frame(None), around.start());
        (frame.width, frame.height, frame.roughness, frame.roundness) = (around.width(), around.height(), 0.0, None);
        (frame.stroke, frame.stroke_width) = (crate::frames::PLAIN_COLOUR.into(), crate::frames::PLAIN_WIDTH);
        (frame.background, frame.opacity) = (crate::element::TRANSPARENT.into(), 100.0);
        let id = self.scene.add(frame);
        // For a single element of a group that is open, or for all of it.
        let ids: Vec<Name> = chosen.iter().map(|one| one.id.clone()).collect();
        for one in &ids {
            let inner = self.inner.clone();
            self.scene.change(one, |one| {
                if let Some(at) = inner.and_then(|inner| one.groups.iter().position(|group| *group == inner)) {
                    one.groups.truncate(at);
                }
            });
        }
        self.scene.put_in_frame(&ids, &id, &HashSet::new());
        self.frames.wrapped(&mut self.scene, &id);
        self.inner = None;
        self.pick([id]);
        self.settle();
    }

    /// Selects everything that is in the selected frames.
    pub(crate) fn pick_in_frame(&mut self) {
        let frames: Vec<Rc<Element>> = self.chosen().into_iter().filter(|one| one.is_frame()).collect();
        let children = frames.iter().flat_map(|frame| self.scene.children_of(&frame.id));
        let ids: Vec<Name> = children.filter(|one| one.container().is_none()).map(|one| one.id.clone()).collect();
        self.pick(ids);
    }

    pub(crate) fn empty_frame(&mut self) {
        for frame in self.chosen().into_iter().filter(|one| one.is_frame()) {
            let ids: Vec<Name> = self.scene.children_of(&frame.id).iter().map(|one| one.id.clone()).collect();
            self.scene.take_from_frame(&ids);
        }
        self.settle();
    }

    pub(crate) fn rename_frame(&mut self, id: &Name, name: &str) {
        let name: Option<Name> = Some(name.trim()).filter(|name| !name.is_empty()).map(Name::from);
        self.scene.change(id, |one| {
            if let Kind::Frame(own) | Kind::MagicFrame(own) = &mut one.kind {
                *own = name;
            }
        });
        self.settle();
    }

    /// Takes everything away. It can be undone.
    pub(crate) fn clear(&mut self) {
        let all: Vec<Name> = self.scene.live().map(|one| one.id.clone()).collect();
        for id in all {
            self.scene.change(&id, |one| one.deleted = true);
        }
        self.pick_nothing();
        self.cropping = None;
        self.multi = None;
        self.settle();
    }

    /// Straight, round or with corners.
    pub(crate) fn set_arrow_kind(&mut self, id: &Name, elbow: bool, round: bool) {
        let Some(arrow) = self.scene.get(id).cloned() else { return };
        let Some(linear) = arrow.linear().filter(|_| arrow.is_arrow()) else { return };
        let ends = self.scene.points_of(&arrow);
        let (Some(first), Some(last)) = (ends.first().copied(), ends.last().copied()) else { return };
        let reshaped = elbow || linear.elbow.is_some();
        self.scene.change(id, |one| {
            one.roundness = if round { one.usual_roundness() } else { None };
            if elbow {
                (one.x, one.y, one.angle) = (first.x, first.y, 0.0);
            }
            if reshaped {
                one.set_points(vec![pt(0.0, 0.0), last - if elbow { first } else { one.at() }].into());
            }
            if let Some(linear) = one.linear_mut() {
                linear.elbow = elbow.then(Default::default);
            }
        });
        if elbow {
            self.line = self.line.take().map(|line| crate::line::LineEdit::new(line.id));
            let zoom = Some(self.eye.zoom);
            for (end, own, p) in
                [(crate::bind::End::Start, &linear.start, first), (crate::bind::End::End, &linear.end, last)]
            {
                let to = own.as_ref().map(|binding| binding.to.clone()).or_else(|| self.scene.holder_at(p, zoom, true));
                if let Some(to) = to {
                    self.scene.bind_end(id, &to, end);
                }
            }
            let last = last - first;
            let change = ElbowChange { points: Some(vec![pt(0.0, 0.0), last]), ..ElbowChange::default() };
            self.scene.change_elbow(id, change, false);
        } else if reshaped {
            self.scene.hold_again(std::slice::from_ref(id), true, Some(&[0, 1]), Some(self.eye.zoom));
        }
    }
}
