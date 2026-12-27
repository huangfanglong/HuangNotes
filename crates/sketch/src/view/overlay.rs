//! What lies over the elements: the lines around what is selected, handles and points, and
//! what would happen if the pointer was let go. From `interactiveScene.ts` and
//! `renderSnaps.ts` of Excalidraw 0.18 (MIT), in the colours of this app.

use std::collections::HashSet;
use std::rc::Rc;

use huangnotes_base::Window;
use huangnotes_base::theme::Theme;
use rune::{Color, El, LineCap, Shape, StrokeStyle, canvas};

use super::canvas::TRAIL;
use crate::bind::{GLOW, GLOW_GAP};
use crate::element::{Element, Kind};
use crate::handle::{Handle, ROOM, SIZE};
use crate::line::POINT;
use crate::math::{Bounds, Point, pt};
use crate::snap::Shows;
use crate::state::Sketch;
use crate::tool::Tool;

struct Pen<'a> {
    sketch: &'a Sketch,
    t: &'a Theme,
    shape: Shape,
}

fn p32(p: Point) -> [f32; 2] {
    [p.x as f32, p.y as f32]
}

impl Pen<'_> {
    fn draw(&mut self, draw: impl FnOnce(Shape) -> Shape) {
        self.shape = draw(std::mem::take(&mut self.shape));
    }

    fn on_screen(&self, p: Point) -> [f32; 2] {
        p32(self.sketch.eye.to_screen(p))
    }

    fn zoom(&self) -> f64 {
        self.sketch.eye.zoom
    }

    /// A line around a box that may be turned, with some room on screen.
    fn around(&mut self, around: &Bounds, angle: f64, room: f64, width: f32, colour: Color, dash: Option<[f32; 2]>) {
        let center = around.center();
        let corners =
            around.grown(room / self.zoom()).corners().map(|corner| self.on_screen(corner.turned(center, angle)));
        self.draw(|shape| match dash {
            Some(dash) => shape.stroke_styled(corners, true, width, StrokeStyle::new().with_dash_array(dash), colour),
            // Light has round corners, thin lines have sharp ones.
            None => shape.stroke_with(
                corners,
                true,
                width,
                if width > 3.0 { LineCap::Round } else { LineCap::Butt },
                colour,
            ),
        });
    }

    fn dot(&mut self, at: Point, radius: f32, ground: Color, edge: Option<Color>) {
        let [x, y] = self.on_screen(at);
        self.draw(|shape| {
            let circle = |shape: Shape, r: f32, colour| shape.rounded_rect([x - r, y - r, r * 2.0, r * 2.0], r, colour);
            match edge {
                Some(edge) => circle(circle(shape, radius + 0.5, edge), radius - 0.5, ground),
                None => circle(shape, radius, ground),
            }
        });
    }

    /// Light around a shape that an arrow would hold on to.
    fn glow(&mut self, element: &Rc<Element>) {
        let zoom = self.zoom();
        let width = GLOW * zoom.max(1.0);
        let room = width / 2.0 + GLOW_GAP * zoom.max(1.0);
        let colour = self.t.accent.alpha(0.16);
        let around = element.frame_box();
        let center = around.center();
        match element.kind {
            Kind::Ellipse | Kind::Diamond => {
                let grown = around.grown(room / zoom);
                let (a, b) = (grown.width() / 2.0, grown.height() / 2.0);
                let (count, more) = if element.kind == Kind::Ellipse { (64, 1.0) } else { (4, 1.12) };
                let at = |step: i32| {
                    let turn = f64::from(step) / f64::from(count) * std::f64::consts::TAU;
                    center + pt(turn.cos() * a * more, turn.sin() * b * more)
                };
                let points: Vec<[f32; 2]> =
                    (0..count).map(|step| self.on_screen(at(step).turned(center, element.angle))).collect();
                self.draw(|shape| shape.stroke_with(points, true, width as f32, LineCap::Round, colour));
            }
            _ => self.around(&around, element.angle, room, width as f32, colour, None),
        }
    }

    fn line_points(&mut self) {
        let Some(edit) = &self.sketch.line else { return };
        let Some(line) = self.sketch.edited_line().cloned() else { return };
        if !self.sketch.picked.contains(&line.id) && !edit.open {
            return;
        }
        let (t, elbow) = (self.t, line.is_elbow());
        let radius = if edit.open { POINT } else { POINT / 2.0 } as f32;
        let places = self.sketch.scene.points_of(&line);
        let last = places.len().saturating_sub(1);
        if let Some(over) = edit.over_middle.or_else(|| edit.over.and_then(|at| places.get(at)).copied()) {
            self.dot(over, POINT as f32, t.accent.alpha(0.3), None);
        }
        for (at, p) in places.iter().enumerate().filter(|(at, _)| !elbow || *at == 0 || *at == last) {
            let ground = if edit.chosen.contains(&at) && edit.open { t.accent } else { t.page };
            self.dot(*p, radius, ground, Some(t.accent));
        }
        let fixed: HashSet<usize> = line
            .linear()
            .and_then(|linear| linear.elbow.as_ref()?.fixed.as_ref())
            .into_iter()
            .flatten()
            .map(|segment| segment.index)
            .collect();
        for (at, p) in self.sketch.middles(&line) {
            if fixed.contains(&at) {
                self.dot(p, POINT as f32 / 2.0, t.page, Some(t.accent));
            } else {
                self.dot(p, POINT as f32 / 2.0, t.accent.alpha(0.4), None);
            }
        }
    }

    fn selection(&mut self) {
        let chosen = self.sketch.chosen();
        let shows_box = self.sketch.shows_box(&chosen);
        let t = self.t;
        if shows_box {
            for one in &chosen {
                if self.sketch.group_picked(one).is_some() || (chosen.len() > 1 && one.container().is_some()) {
                    continue;
                }
                let room = if one.is_image() { 0.0 } else { ROOM };
                let around = self.sketch.scene.coords_with_label(one);
                self.around(&around, one.angle, room, 1.0, t.accent, None);
            }
            let groups = self.sketch.groups.iter().chain(&self.sketch.inner);
            for group in groups.cloned().collect::<Vec<_>>() {
                let members = self.sketch.scene.group(&group);
                if let Some(around) = self.sketch.scene.common_bounds(&members) {
                    self.around(&around, 0.0, ROOM, 1.0, t.ink_3, Some([6.0, 4.0]));
                }
            }
            if chosen.len() > 1
                && let Some(around) = self.sketch.scene.common_bounds(&chosen)
            {
                self.around(&around, 0.0, ROOM, 1.0, t.accent, Some([2.0, 2.0]));
            }
        }
        if self.sketch.cropping.is_some() {
            self.crop_corners();
            return;
        }
        let Some(held) = self.sketch.held() else { return };
        for (handle, at) in held.handles(self.zoom()) {
            if handle == Handle::Turn {
                self.dot(at, SIZE as f32 / 2.0, t.page, Some(t.accent));
                continue;
            }
            let [x, y] = self.on_screen(at);
            let square =
                |shape: Shape, r: f32, colour| shape.rounded_rect([x - r, y - r, r * 2.0, r * 2.0], 2.0, colour);
            let half = SIZE as f32 / 2.0;
            self.draw(|shape| square(square(shape, half + 0.5, t.accent), half - 0.5, t.page));
        }
    }

    /// Strong corners on the part of a picture that stays.
    fn crop_corners(&mut self) {
        let Some(one) = self.sketch.cropping.as_ref().and_then(|id| self.sketch.scene.get(id)).cloned() else { return };
        const THICK: f64 = 3.0;
        let around = one.frame_box().grown(THICK / 2.0 / self.zoom());
        let center = around.center();
        let long = 20.0 / self.zoom();
        for corner in around.corners() {
            let toward = center - corner;
            let level = pt(toward.x.signum() * long.min(around.width() / 2.0), 0.0);
            let upright = pt(0.0, toward.y.signum() * long.min(around.height() / 2.0));
            let points =
                [corner + level, corner, corner + upright].map(|p| self.on_screen(p.turned(center, one.angle)));
            let colour = self.t.accent;
            self.draw(|shape| shape.stroke_with(points, false, THICK as f32, LineCap::Butt, colour));
        }
    }

    fn guides(&mut self) {
        let colour = self.t.accent;
        for guide in &self.sketch.guides {
            let points: Vec<[f32; 2]> = guide.points.iter().map(|p| self.on_screen(*p)).collect();
            let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else { continue };
            self.draw(|shape| shape.stroke_with([first, last], false, 1.0, LineCap::Butt, colour));
            for [x, y] in points {
                self.draw(|shape| match guide.shows {
                    // A cross at each corner, and a bar at the ends of a gap.
                    Shows::Points => shape
                        .stroke_with([[x - 3.0, y - 3.0], [x + 3.0, y + 3.0]], false, 1.0, LineCap::Butt, colour)
                        .stroke_with([[x - 3.0, y + 3.0], [x + 3.0, y - 3.0]], false, 1.0, LineCap::Butt, colour),
                    Shows::Gap if (first[1] - last[1]).abs() < 0.5 => {
                        shape.stroke_with([[x, y - 5.0], [x, y + 5.0]], false, 1.0, LineCap::Butt, colour)
                    }
                    Shows::Gap => shape.stroke_with([[x - 5.0, y], [x + 5.0, y]], false, 1.0, LineCap::Butt, colour),
                });
            }
        }
    }

    fn found(&mut self) {
        let Some(search) = &self.sketch.search else { return };
        for (at, found) in search.found.iter().enumerate() {
            let Some(one) = self.sketch.scene.get(&found.id).cloned() else { continue };
            let coords = self.sketch.scene.coords(&one);
            let colour = self.t.accent.alpha(if search.at == Some(at) { 0.42 } else { 0.18 });
            for marked in &found.boxes {
                let corners = marked.moved(coords.start()).corners();
                let points = corners.map(|corner| self.on_screen(corner.turned(coords.center(), one.angle)));
                self.draw(|shape| shape.fill(points, colour));
            }
        }
    }

    /// Where the laser pointer was a moment ago. The end of the trail is thinner.
    fn trail(&mut self, now: f64) {
        let laser = self.sketch.tool == Tool::Laser;
        let (colour, most) = if laser { (self.t.bad, 5.0) } else { (self.t.ink.alpha(0.16), 6.0) };
        let trail: Vec<(Point, f64)> = self.sketch.ui.trail.clone();
        for pair in trail.windows(2) {
            let fresh = 1.0 - ((now - pair[1].1) / TRAIL).clamp(0.0, 1.0);
            let (a, b) = (self.on_screen(pair[0].0), self.on_screen(pair[1].0));
            self.draw(|shape| shape.stroke_with([a, b], false, (most * fresh.sqrt()) as f32, LineCap::Round, colour));
        }
    }
}

pub fn view(sketch: &Sketch, w: &Window) -> El {
    let t = &w.theme;
    let mut pen = Pen { sketch, t, shape: Shape::new() };
    pen.found();
    if !sketch.readonly {
        for id in &sketch.suggested {
            if let Some(one) = sketch.scene.get(id).cloned() {
                pen.glow(&one);
            }
        }
        if let Some(frame) = sketch.target.as_ref().and_then(|id| sketch.scene.get(id)).cloned() {
            pen.around(&frame.frame_box(), 0.0, 0.0, 2.0, t.accent, None);
        }
        if sketch.multi.is_none() {
            pen.selection();
            pen.line_points();
        }
        pen.guides();
        if let Some(boxed) = sketch.gesture.as_ref().and_then(|gesture| gesture.boxed()) {
            let corners = boxed.corners().map(|corner| pen.on_screen(corner));
            pen.draw(|shape| shape.fill(corners, t.accent.alpha(0.07)));
            pen.around(&boxed, 0.0, 0.0, 1.0, t.accent, None);
        }
    }
    let newest = sketch.ui.trail.last().map_or(0.0, |(_, at)| *at);
    pen.trail(newest.max(sketch.ui.now));
    let (width, height) = sketch.room.unwrap_or_default();
    canvas(pen.shape).key("overlay").absolute(0.0, 0.0).size(width as f32, height as f32).inert()
}
