//! Making elements larger or smaller and turning them, as `resizeElements.ts` of
//! Excalidraw 0.18 (MIT) does it: always from what they were when the handle was taken.

use std::collections::HashSet;
use std::f64::consts::PI;
use std::rc::Rc;

use crate::bind;
use crate::elbow::ElbowChange;
use crate::element::{Binding, Element, FixedSegment, Name};
use crate::handle::Handle;
use crate::math::{Bounds, Point, pt, sign, within_turn};
use crate::rough::Op;
use crate::scene::{Scene, curve_bounds};
use crate::shape;
use crate::text;

/// The steps in which things turn while Shift is held.
pub const STEP: f64 = PI / 12.0;
const LEAST_FONT: f64 = 1.0;

/// How the handle is dragged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// The sides keep their ratio.
    pub ratio: bool,
    /// The middle stays where it is.
    pub center: bool,
}

/// Points stretched to a size. With `keep` they begin where they began.
fn stretched(points: &[Point], width: f64, height: f64, keep: bool) -> Vec<Point> {
    let around = Bounds::of(points.iter().copied());
    let scale = |new: f64, old: f64| if old == 0.0 { 1.0 } else { new / old };
    let (kx, ky) = (scale(width, around.width()), scale(height, around.height()));
    let mut out: Vec<Point> = points.iter().map(|p| pt(p.x * kx, p.y * ky)).collect();
    if keep && out.len() != 2 {
        let by = around.start() - Bounds::of(out.iter().copied()).start();
        out.iter_mut().for_each(|p| *p += by);
    }
    out
}

/// The box that an element has with another size, before it is turned.
fn sized_box(element: &Element, width: f64, height: f64) -> Bounds {
    let Some(points) = element.points() else {
        return Bounds::new(element.x, element.y, element.x + width, element.y + height);
    };
    let points = stretched(points, width, height, true);
    let ops: Vec<Op> =
        if element.is_linear() { shape::line_drawing(element, &points).outline().to_vec() } else { Vec::new() };
    let around = curve_bounds(&ops, |p| p);
    let around = if around.is_empty() { Bounds::of(points) } else { around };
    around.moved(element.at())
}

/// Where an element begins after it got another size and the opposite side stayed.
fn new_start(at: Point, old: (f64, f64), new: (f64, f64), angle: f64, handle: Handle, way: Way) -> Point {
    let (sin, cos) = angle.sin_cos();
    let (dw, dh) = ((new.0 - old.0) / 2.0, (new.1 - old.1) / 2.0);
    if way.center {
        return at - pt(dw, dh);
    }
    // How far the middle moves along both sides, as seen from the side that stays.
    let (x, y) = if way.ratio && !handle.is_corner() {
        match handle {
            Handle::N => (0.0, -1.0),
            Handle::E => (1.0, 0.0),
            Handle::S => (0.0, 1.0),
            _ => (-1.0, 0.0),
        }
    } else {
        match handle {
            Handle::E | Handle::Se | Handle::S => (1.0, 1.0),
            Handle::N | Handle::Nw | Handle::W => (-1.0, -1.0),
            Handle::Ne => (1.0, -1.0),
            _ => (-1.0, 1.0),
        }
    };
    let (mx, my) = (x * dw, y * dh);
    at + pt(mx * cos - my * sin - dw, mx * sin + my * cos - dh)
}

impl Scene {
    /// Turns one element to where the pointer is.
    pub fn turn(&mut self, id: &str, p: Point, steps: bool) {
        let Some(element) = self.get(id).cloned() else { return };
        if element.is_elbow() || element.is_frame() {
            return;
        }
        let center = self.center(&element);
        let mut angle = 2.5 * PI + (p.y - center.y).atan2(p.x - center.x);
        if steps {
            angle += STEP / 2.0;
            angle -= angle % STEP;
        }
        self.set_angle(&element, within_turn(angle));
    }

    pub fn set_angle(&mut self, element: &Element, angle: f64) {
        self.change(&element.id, |one| one.angle = angle);
        if !element.is_arrow()
            && let Some(label) = self.label_of(element).map(|label| label.id.clone())
        {
            self.change(&label, |label| label.angle = angle);
        }
        self.follow(&element.id, &HashSet::new(), None);
    }

    /// Turns several elements around a place. `origin` is the sketch before that.
    pub fn turn_all(&mut self, origin: &Self, ids: &[Name], center: Point, p: Point, steps: bool) {
        let mut angle = 2.5 * PI + (p.y - center.y).atan2(p.x - center.x);
        if steps {
            angle += STEP / 2.0;
            angle -= angle % STEP;
        }
        let along: HashSet<Name> = ids.iter().cloned().collect();
        for id in ids {
            let Some(element) = self.get(id).filter(|one| !one.is_frame()).cloned() else { continue };
            let before = origin.get(id).map_or(element.angle, |one| one.angle);
            let middle = self.center(&element);
            let by = middle.turned(center, angle + before - element.angle) - middle;
            let turned = within_turn(angle + before);
            if element.is_elbow() {
                let ends = self.held_ends(&element);
                self.change_elbow(id, ElbowChange { points: Some(ends), ..ElbowChange::default() }, false);
            } else {
                self.change(id, |one| (one.x, one.y, one.angle) = (one.x + by.x, one.y + by.y, turned));
            }
            self.follow(id, &along, None);
            if !element.is_arrow()
                && let Some(label) = self.label_of(&element).map(|label| label.id.clone())
            {
                self.change(&label, |one| (one.x, one.y, one.angle) = (one.x + by.x, one.y + by.y, turned));
            }
        }
    }

    /// The first and the last point of an arrow with corners, where its shapes have them now.
    fn held_ends(&self, arrow: &Element) -> Vec<Point> {
        let Some(linear) = arrow.linear() else { return Vec::new() };
        let place = |binding: &Option<Binding>, own: Option<&Point>| {
            let held = binding.as_ref().and_then(|binding| {
                let shape = self.get(&binding.to)?;
                Some(bind::fixed_place(shape, binding.fixed?) - arrow.at())
            });
            held.or(own.copied()).unwrap_or(pt(0.0, 0.0))
        };
        vec![place(&linear.start, linear.points.first()), place(&linear.end, linear.points.last())]
    }

    /// Drags a handle of one element. `origin` is the sketch before that.
    pub fn resize(&mut self, origin: &Self, id: &str, handle: Handle, p: Point, way: Way) {
        let (Some(now), Some(before)) = (self.get(id).cloned(), origin.get(id).cloned()) else { return };
        if now.is_text() {
            self.resize_text(&before, &now, handle, p, way);
            self.follow(id, &HashSet::new(), None);
            return;
        }
        let around = sized_box(&before, before.width, before.height);
        let p = p.turned(around.center(), -before.angle);
        // What is on screen, which for lines isn't as large as their points.
        let shown = sized_box(&now, now.width, now.height);
        let part = |to: f64, whole: f64| if whole == 0.0 { 1.0 } else { to / whole };
        let mut kx = part(around.width(), shown.width());
        let mut ky = part(around.height(), shown.height());
        if handle.is_right() {
            kx = part(p.x - around.x1, shown.width());
        } else if handle.is_left() {
            kx = part(around.x2 - p.x, shown.width());
        }
        if handle.is_down() {
            ky = part(p.y - around.y1, shown.height());
        } else if handle.is_up() {
            ky = part(around.y2 - p.y, shown.height());
        }
        let (mut width, mut height) = (now.width * kx, now.height * ky);
        if way.center {
            (width, height) = (2.0 * width - before.width, 2.0 * height - before.height);
        }
        if way.ratio {
            let (w, h) = (width.abs() / before.width, height.abs() / before.height);
            if handle.is_corner() {
                let most = w.max(h);
                (width, height) = (before.width * most * sign(width), before.height * most * sign(height));
            } else {
                (width, height) = (width * h, height * w);
            }
        }
        self.resize_to(origin, id, (width, height), handle, way);
    }

    /// Gives one element another size. The side opposite of the handle stays.
    pub fn resize_to(&mut self, origin: &Self, id: &str, size: (f64, f64), handle: Handle, way: Way) {
        let (Some(now), Some(before)) = (self.get(id).cloned(), origin.get(id).cloned()) else { return };
        let (mut width, mut height) = size;
        let label = self.label_of(&now).cloned();
        let mut font = None;
        if let Some((label, text)) = label.as_ref().and_then(|label| Some((label, label.text()?))) {
            font = Some(origin.get(&label.id).and_then(|one| one.text()).map_or(text.size, |text| text.size));
            if way.ratio {
                let sized = Element { width, height, ..(*now).clone() };
                let most = text::most_width(&now, text);
                let next = text.size * (text::most_width(&sized, text) / most);
                if !next.is_finite() || next < LEAST_FONT {
                    return;
                }
                font = Some(next);
            } else {
                width = width.max(text::least_container_width(text));
                height = height.max(text::least_container_height(text));
            }
        }
        let mut points = before.points().map(|points| stretched(points, width, height, true));
        let from = if before.is_linear() { origin.bounds(&before).start() } else { before.at() };
        let mut at = new_start(from, (before.width, before.height), (width, height), before.angle, handle, way);
        if before.is_linear()
            && let Some(points) = &mut points
            && let Some(first) = points.first().copied()
        {
            at += before.at() - from + first;
            points.iter_mut().for_each(|p| *p = *p - first);
        }
        at += pt(width.min(0.0), height.min(0.0));
        if way.ratio && now.is_arrow() && now.width != 0.0 {
            let next = label.as_ref().and_then(|label| label.text()).map(|text| width / now.width * text.size);
            if next.is_some_and(|next| next < LEAST_FONT) {
                return;
            }
            font = next.or(font);
        }
        if width == 0.0 || height == 0.0 || !at.is_finite() || !width.is_finite() || !height.is_finite() {
            return;
        }
        self.change(id, |one| {
            if let Some(points) = points {
                one.set_points(points.into());
            }
            (one.x, one.y, one.width, one.height) = (at.x, at.y, width.abs(), height.abs());
            if let (Some(image), Some(before)) = (one.image_mut(), before.image()) {
                let side = |new: f64, old: f64| if new == 0.0 { old * old } else { sign(new) * old };
                image.scale = (side(width, before.scale.0), side(height, before.scale.1));
            }
        });
        self.follow(id, &HashSet::new(), Some((width, height)));
        if let (Some(label), Some(font)) = (label, font) {
            self.change(&label.id, |label| {
                if let Some(text) = label.text_mut() {
                    text.size = font;
                }
            });
            let sides = way.ratio || !matches!(handle, Handle::N | Handle::S);
            self.follow_container(id, sides, handle.is_up());
        }
    }

    /// The corners of a text make its letters larger, its sides break it anew.
    fn resize_text(&mut self, before: &Element, now: &Element, handle: Handle, p: Point, way: Way) {
        let Some(text) = now.text() else { return };
        let around = now.frame_box();
        let center = around.center();
        if handle.is_corner() || matches!(handle, Handle::N | Handle::S) {
            let p = p.turned(center, -now.angle);
            let mut scale = 0.0_f64;
            if handle.is_right() {
                scale = scale.max((p.x - around.x1) / around.width());
            } else if handle.is_left() {
                scale = scale.max((around.x2 - p.x) / around.width());
            }
            if handle.is_up() {
                scale = scale.max((around.y2 - p.y) / around.height());
            } else if handle.is_down() {
                scale = scale.max((p.y - around.y1) / around.height());
            }
            let size = text.size * scale;
            if !scale.is_finite() || size < LEAST_FONT {
                return;
            }
            let (width, height) = (now.width * scale, now.height * scale);
            let mut start = match handle {
                Handle::N | Handle::Nw => around.end() - pt(width, height),
                Handle::Ne => pt(around.x1, around.y2 - height),
                Handle::Sw => pt(around.x2 - width, around.y1),
                _ => around.start(),
            };
            if matches!(handle, Handle::N | Handle::S) {
                start.x = center.x - width / 2.0;
            }
            if way.center {
                start = center - pt(width / 2.0, height / 2.0);
            }
            let at = turned_start(start, (width, height), center, now.angle);
            self.change(&now.id, |one| {
                (one.x, one.y, one.width, one.height) = (at.x, at.y, width, height);
                if let Some(text) = one.text_mut() {
                    text.size = size;
                }
            });
            return;
        }
        let start = before.frame_box();
        let p = p.turned(start.center(), -before.angle);
        let width = if handle.is_right() { p.x - start.x1 } else { start.x2 - p.x };
        let width = width.max(text::least_width(text));
        let words = text::wrapped(&text.original, &text.font, text.size, width);
        let (_, height) = text::size(&words, &text.font, text.size, text.line_height);
        let from = if handle.is_right() { start.start() } else { pt(start.x2 - width, start.y1) };
        let at = turned_start(from, (width, height), start.center(), before.angle);
        self.change(&now.id, |one| {
            (one.x, one.y, one.width, one.height) = (at.x, at.y, width, height);
            if let Some(text) = one.text_mut() {
                (text.text, text.auto_resize) = (words.into(), false);
            }
        });
    }

    /// Drags a handle of several elements.
    pub fn resize_all(&mut self, origin: &Self, ids: &[Name], handle: Handle, p: Point, way: Way) {
        let before: Vec<Rc<Element>> = ids.iter().filter_map(|id| origin.get(id)).cloned().collect();
        let Some(around) = origin.common_bounds(&before) else { return };
        let anchor = anchor(&around, handle, way.center);
        let twice = if way.center { 2.0 } else { 1.0 };
        let part = |by: f64, whole: f64| if whole == 0.0 { 0.0 } else { by.abs() / whole };
        let mut size = (around.width(), around.height());
        if handle.is_left() || handle.is_right() {
            size.0 = (p.x - anchor.x).abs() * twice;
        }
        if handle.is_up() || handle.is_down() {
            size.1 = (p.y - anchor.y).abs() * twice;
        }
        if way.ratio {
            let scale = part(p.x - anchor.x, around.width()).max(part(p.y - anchor.y, around.height())) * twice;
            size = (around.width() * scale, around.height() * scale);
        }
        let flip_x = (handle.is_right() && p.x < anchor.x) || (handle.is_left() && p.x > anchor.x);
        let flip_y = (handle.is_down() && p.y < anchor.y) || (handle.is_up() && p.y > anchor.y);
        self.stretch(origin, &before, &around, size, handle, way, (flip_x, flip_y));
    }

    /// Mirrors elements in the box around them.
    pub fn mirror(&mut self, ids: &[Name], across: bool) {
        let origin = self.copy();
        let before: Vec<Rc<Element>> = ids.iter().filter_map(|id| origin.get(id)).cloned().collect();
        let Some(around) = origin.common_bounds(&before) else { return };
        let size = (around.width(), around.height());
        let way = Way { ratio: false, center: true };
        self.stretch(&origin, &before, &around, size, Handle::Nw, way, (across, !across));
    }

    #[allow(clippy::too_many_arguments)]
    fn stretch(
        &mut self,
        origin: &Self,
        before: &[Rc<Element>],
        around: &Bounds,
        size: (f64, f64),
        handle: Handle,
        way: Way,
        flip: (bool, bool),
    ) {
        let part = |new: f64, old: f64| if old == 0.0 { 0.0 } else { new.abs() / old };
        let (w, h) = (part(size.0, around.width()), part(size.1, around.height()));
        if size.0 == 0.0 && size.1 == 0.0 {
            return;
        }
        let mut kx = if handle.is_left() || handle.is_right() { w } else { 1.0 };
        let mut ky = if handle.is_up() || handle.is_down() { h } else { 1.0 };
        let scale = match handle {
            Handle::E | Handle::W => kx,
            Handle::N | Handle::S => ky,
            _ => w.max(h),
        };
        let latest = |one: &Rc<Element>| self.get(&one.id).cloned();
        // Letters can't be stretched, and neither can what is turned.
        let whole = |one: &Element| one.angle != 0.0 || one.is_text() || !one.groups.is_empty();
        let ratio = way.ratio || before.iter().filter_map(latest).any(|one| whole(&one));
        if ratio {
            (kx, ky) = (scale, scale);
        }
        if scale == 0.0 || !scale.is_finite() || kx == 0.0 || ky == 0.0 {
            return;
        }
        let anchor = anchor(around, handle, way.center);
        let (fx, fy) = (if flip.0 { -1.0 } else { 1.0 }, if flip.1 { -1.0 } else { 1.0 });
        let label_of = |one: &Element| origin.get(one.label()?).filter(|label| label.is_text());
        let too_small = |one: &Rc<Element>| {
            let own = one.text().filter(|text| text.container.is_none()).map(|text| text.size * kx);
            let label = label_of(one).and_then(|label| label.text()).filter(|_| ratio).map(|text| text.size * scale);
            own.into_iter().chain(label).any(|size| size < LEAST_FONT)
        };
        if before.iter().any(too_small) {
            return;
        }
        let along: HashSet<Name> = before.iter().map(|one| one.id.clone()).collect();
        for one in before.iter().filter(|one| one.container().is_none()) {
            let (width, height) = (one.width * kx, one.height * ky);
            let angle = within_turn(one.angle * fx * fy);
            let from = one.at() - anchor;
            // The points of a line are mirrored themselves.
            let shift = |flip: bool, side: f64| if flip && one.points().is_none() { side } else { 0.0 };
            let at = anchor + pt(fx * (from.x * kx + shift(flip.0, width)), fy * (from.y * ky + shift(flip.1, height)));
            let points = one.points().map(|points| stretched(points, width * fx, height * fy, false));
            if let (Some(linear), Some(points), true) = (one.linear(), &points, one.is_elbow()) {
                let turned = |binding: &Option<Binding>| {
                    binding.clone().map(|mut binding| {
                        if let Some(fixed) = &mut binding.fixed {
                            let side = |flip: bool, part: f64| if flip { 1.0 - part } else { part };
                            *fixed = pt(side(flip.0, fixed.x), side(flip.1, fixed.y));
                        }
                        Some(binding)
                    })
                };
                let fixed = linear.elbow.as_ref().and_then(|elbow| elbow.fixed.as_ref()).map(|fixed| {
                    let place = |index: usize| points.get(index).copied();
                    let moved = fixed.iter().filter_map(|segment| {
                        let index = segment.index;
                        Some(FixedSegment { index, start: place(index.checked_sub(1)?)?, end: place(index)? })
                    });
                    moved.collect::<Vec<_>>()
                });
                let change = ElbowChange {
                    at: Some(at),
                    points: Some(points.clone()),
                    fixed,
                    start: turned(&linear.start),
                    end: turned(&linear.end),
                };
                self.change_elbow(&one.id, change, true);
            } else {
                self.change(&one.id, |now| {
                    if let Some(points) = points {
                        now.set_points(points.into());
                    }
                    (now.x, now.y, now.width, now.height, now.angle) = (at.x, at.y, width, height, angle);
                    if let (Some(image), Some(before)) = (now.image_mut(), one.image()) {
                        image.scale = (before.scale.0 * fx, before.scale.1 * fy);
                    }
                    if let (Some(text), Some(before)) = (now.text_mut(), one.text()) {
                        text.size = before.size * kx;
                    }
                });
            }
            self.follow(&one.id, &along, Some((width, height)));
            if let Some((label, size)) = label_of(one).and_then(|label| Some((label, label.text()?.size))) {
                self.change(&label.id, |label| {
                    if !one.is_linear() {
                        label.angle = angle;
                    }
                    if let Some(text) = label.text_mut() {
                        text.size = if ratio { size * scale } else { size };
                    }
                });
                self.follow_container(&one.id, true, handle.is_up());
            }
        }
    }
}

/// What stays where it is while a handle is dragged.
fn anchor(around: &Bounds, handle: Handle, center: bool) -> Point {
    let middle = around.center();
    if center {
        return middle;
    }
    let x = if handle.is_right() {
        around.x1
    } else if handle.is_left() {
        around.x2
    } else {
        middle.x
    };
    let y = if handle.is_down() {
        around.y1
    } else if handle.is_up() {
        around.y2
    } else {
        middle.y
    };
    pt(x, y)
}

/// Where something of another size begins, so that it is in the same place when it is
/// turned around its new middle.
pub fn turned_start(start: Point, (width, height): (f64, f64), center: Point, angle: f64) -> Point {
    let middle = (start + pt(width / 2.0, height / 2.0)).turned(center, angle);
    start.turned(center, angle).turned(middle, -angle)
}
