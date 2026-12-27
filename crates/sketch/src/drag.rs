//! Moving elements and drawing new ones, from `dragElements.ts` and `sizeHelpers.ts` of
//! Excalidraw 0.18 (MIT).

use std::collections::HashSet;
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use crate::element::{Element, Name};
use crate::math::{Point, pt, round};
use crate::resize::{STEP, Way};
use crate::scene::Scene;
use crate::text;

/// So far a new text is drawn before it gets a width of its own.
const WIDE: f64 = 36.0;

/// The nearest crossing of the grid.
pub fn on_grid(p: Point, grid: Option<f64>) -> Point {
    match grid {
        Some(size) if size > 0.0 => pt(round(p.x / size) * size, round(p.y / size) * size),
        _ => p,
    }
}

/// The place on the nearest of the directions that Shift allows, seen from another one.
pub fn in_steps(from: Point, to: Point) -> Point {
    let by = to - from;
    let angle = round((by.y / by.x).atan() / STEP) * STEP;
    if angle == 0.0 || angle.is_nan() {
        pt(by.x, 0.0)
    } else if (angle - FRAC_PI_2).abs() < 1e-12 || (angle + FRAC_PI_2).abs() < 1e-12 {
        pt(0.0, by.y)
    } else {
        // Straight down to the line in that direction.
        let along = pt(angle.cos(), angle.sin());
        along * by.dot(along)
    }
}

impl Scene {
    /// Moves elements from where they were in `origin`. `snap` is how much more they are
    /// moved to be in line with others.
    pub fn drag(&mut self, origin: &Self, ids: &[Name], by: Point, snap: Point, grid: Option<f64>) {
        let picked: Vec<Rc<Element>> = ids.iter().filter_map(|id| self.get(id)).cloned().collect();
        if let [one] = &picked[..]
            && one.is_elbow()
            && self.is_held(one)
        {
            return;
        }
        // An arrow with corners between two shapes only goes with both of them.
        let has = |id: &Name| picked.iter().any(|one| one.id == *id);
        let goes = |one: &Rc<Element>| match one.linear().filter(|_| one.is_elbow()) {
            Some(linear) => match (&linear.start, &linear.end) {
                (Some(start), Some(end)) => has(&start.to) && has(&end.to),
                _ => true,
            },
            None => true,
        };
        let mut moving: Vec<Name> = picked.iter().filter(|one| goes(one)).map(|one| one.id.clone()).collect();
        let frames: HashSet<Name> =
            picked.iter().filter(|one| one.is_frame() && goes(one)).map(|one| one.id.clone()).collect();
        for one in self.live().filter(|one| one.frame.as_ref().is_some_and(|frame| frames.contains(frame))) {
            if !moving.contains(&one.id) {
                moving.push(one.id.clone());
            }
        }
        let before: Vec<Rc<Element>> =
            moving.iter().filter_map(|id| origin.get(id).or_else(|| self.get(id))).cloned().collect();
        let Some(around) = origin.common_bounds(&before) else { return };
        let start = around.start();
        let aligned = on_grid(start + by, grid) - start;
        let by = pt(
            if snap.x == 0.0 { aligned.x } else { by.x + snap.x },
            if snap.y == 0.0 { aligned.y } else { by.y + snap.y },
        );
        let along: HashSet<Name> = moving.iter().cloned().collect();
        for id in &moving {
            self.put_beside(origin, id, by);
            let Some(element) = self.get(id).filter(|one| !one.is_arrow()).cloned() else { continue };
            if let Some(label) = self.label_of(&element).map(|label| label.id.clone()) {
                self.put_beside(origin, &label, by);
            }
            self.follow(id, &along, None);
        }
    }

    fn put_beside(&mut self, origin: &Self, id: &str, by: Point) {
        let Some(before) = origin.get(id).or_else(|| self.get(id)).map(|one| one.at()) else { return };
        self.change(id, |one| (one.x, one.y) = (before.x + by.x, before.y + by.y));
    }

    /// Draws a new element from one place to another. A picture keeps its `ratio`.
    pub fn draw_to(&mut self, id: &str, from: Point, to: Point, way: Way, ratio: Option<f64>, zoom: f64) {
        let Some(element) = self.get(id).cloned() else { return };
        let (mut width, mut height) = ((to.x - from.x).abs(), (to.y - from.y).abs());
        if way.ratio {
            if let Some(ratio) = ratio {
                height = width / ratio;
            } else {
                // The longer side is where the pointer is.
                (width, height) = (width.max(height), width.max(height));
            }
        }
        let mut at = pt(
            if to.x < from.x { from.x - width } else { from.x },
            if to.y < from.y { from.y - height } else { from.y },
        );
        if way.center {
            (width, height) = (width * 2.0, height * 2.0);
            at = from - pt(width / 2.0, height / 2.0);
        }
        let mut wide = false;
        if let Some(text) = element.text() {
            height = element.height;
            width = width.max(text::least_width(text));
            wide = (to.x - from.x).abs() > WIDE / zoom;
            at.y = from.y;
            if way.center {
                at.x = from.x - width / 2.0;
            }
        }
        if width == 0.0 || height == 0.0 {
            return;
        }
        self.change(id, |one| {
            (one.x, one.y, one.width, one.height) = (at.x, at.y, width, height);
            if let Some(text) = one.text_mut().filter(|_| wide) {
                text.auto_resize = false;
            }
        });
    }
}
