//! Draws the elements of a sketch, as `renderElement.ts` and `staticScene.ts` of
//! Excalidraw 0.18 (MIT) draw them. Everything is drawn at the size it has on screen, so
//! that it is sharp at every zoom.

use std::collections::HashSet;
use std::f64::consts::PI;
use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, ui};
use huangnotes_base::icons::glyph;
use rune::tok::OpticalSize;
use rune::{Color, El, FillRule, LineCap, Path, PixelsWrap, Shape, StrokeStyle, canvas, el, memo, text};

use crate::colour::{self, Rgba};
use crate::crop;
use crate::element::{Element, Image, Kind, Name, Text, TextAlign};
use crate::fonts;
use crate::frames;
use crate::math::{Bounds, Curve, Line, Point, pt};
use crate::pictures::{Pictures, State};
use crate::rough::{Drawing, Made, Op, Use};
use crate::scene::Scene;
use crate::select::TITLE;
use crate::svg;
use crate::text::PADDING;

/// Curves are drawn as short lines that miss them by no more pixels than this.
const MISS: f64 = 0.12;
/// The lines that fill a shape. There are many of them, and each is bent by chance anyway:
/// drawn as exactly as outlines they would be most of the work of a large sketch.
const MISS_INSIDE: f64 = 0.4;
/// Around what is filled, so that its edge is smooth.
const EDGE: f32 = 0.6;
/// Of frames, on screen.
pub const FRAME_RADIUS: f64 = 8.0;

/// Which part of a sketch shows, and how large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub scroll: Point,
    pub zoom: f64,
}

impl Default for Eye {
    fn default() -> Self {
        Self { scroll: pt(0.0, 0.0), zoom: 1.0 }
    }
}

impl Eye {
    /// From the sketch to the screen, counted from the corner of the canvas.
    pub fn to_screen(self, p: Point) -> Point {
        (p + self.scroll) * self.zoom
    }

    pub fn to_sketch(self, p: Point) -> Point {
        pt(p.x / self.zoom - self.scroll.x, p.y / self.zoom - self.scroll.y)
    }

    /// The part of the sketch that a canvas of this size shows.
    pub fn sight(self, width: f64, height: f64) -> Bounds {
        let (start, end) = (self.to_sketch(pt(0.0, 0.0)), self.to_sketch(pt(width, height)));
        Bounds::new(start.x, start.y, end.x, end.y)
    }

    /// Shows a sketch in the middle, small enough to be seen as a whole.
    pub fn around(area: Bounds, width: f64, height: f64, most: f64) -> Self {
        if area.is_empty() || width <= 0.0 || height <= 0.0 {
            return Self::default();
        }
        let zoom = (width / area.width().max(1.0)).min(height / area.height().max(1.0)).min(most).max(0.01);
        let middle = area.center();
        Self { scroll: pt(width / zoom / 2.0 - middle.x, height / zoom / 2.0 - middle.y), zoom }
    }
}

/// What an element is drawn with besides itself.
pub struct Painter<'a> {
    pub scene: &'a Scene,
    pub pictures: &'a Pictures,
    pub eye: Eye,
    pub dark: bool,
    /// Those that the eraser has touched.
    pub erased: &'a HashSet<Name>,
    /// A text that is being written shows as a field instead.
    pub hidden: Option<&'a Name>,
    /// A picture of which a part is being cut off. All of it can be guessed at.
    pub cropping: Option<&'a Name>,
    /// Those that are being dragged, and the frame that they would belong to then.
    pub dragged: Option<(&'a HashSet<Name>, Option<&'a Name>)>,
    /// Nothing may be turned as a whole, so lines are turned point by point.
    pub level: bool,
    /// What tells these drawings from others of the same elements in the window.
    pub name: String,
}

/// One thing that is drawn: an element with the frame that cuts it off, or the name above
/// a frame.
pub struct Step {
    pub element: Rc<Element>,
    pub frame: Option<Rc<Element>>,
    pub name: bool,
}

impl<'a> Painter<'a> {
    pub fn new(scene: &'a Scene, pictures: &'a Pictures, eye: Eye, dark: bool, erased: &'a HashSet<Name>) -> Self {
        Self {
            scene,
            pictures,
            eye,
            dark,
            erased,
            hidden: None,
            cropping: None,
            dragged: None,
            level: false,
            name: "sketch".into(),
        }
    }
}

fn p32(p: Point) -> [f32; 2] {
    [p.x as f32, p.y as f32]
}

/// Steps along a curve, close enough to it.
fn along(curve: &Curve, miss: f64, out: &mut Vec<Point>) {
    let Curve(a, b, c, d) = *curve;
    let bend = |p: Point, q: Point, r: Point| (p - q * 2.0 + r).length();
    let most = bend(a, b, c).max(bend(b, c, d));
    let steps = (0.75 * most / miss).sqrt().ceil().clamp(1.0, 200.0) as u32;
    out.extend((1..=steps).map(|step| curve.at(f64::from(step) / f64::from(steps))));
}

/// The separate lines of a path, placed on screen.
fn runs(ops: &[Op], miss: f64, place: impl Fn(Point) -> Point) -> Vec<Vec<Point>> {
    let mut out: Vec<Vec<Point>> = Vec::new();
    for op in ops {
        match op.map(&place) {
            Op::Move(p) => out.push(vec![p]),
            Op::Line(p) => {
                if let Some(run) = out.last_mut() {
                    run.push(p);
                }
            }
            Op::Curve(a, b, p) => {
                if let Some(run) = out.last_mut()
                    && let Some(from) = run.last().copied()
                {
                    along(&Curve(from, a, b, p), miss, run);
                }
            }
        }
    }
    out.retain(|run| run.iter().all(|p| p.is_finite()));
    out
}

/// What is left of a line outside of a box, each piece with the length before it.
fn outside(run: &[Point], hole: &Bounds) -> Vec<(Vec<Point>, f64)> {
    let mut out: Vec<(Vec<Point>, f64)> = Vec::new();
    let mut length = 0.0;
    let mut open = false;
    let corners = hole.corners();
    for pair in run.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let line = Line(a, b);
        let mut cuts = vec![0.0, 1.0];
        for at in 0..4 {
            if let Some(p) = line.cross(&Line(corners[at], corners[(at + 1) % 4])) {
                cuts.push(if line.length() > 0.0 { a.to(p) / line.length() } else { 0.0 });
            }
        }
        cuts.sort_by(f64::total_cmp);
        for cut in cuts.windows(2) {
            let (from, to) = (a + (b - a) * cut[0], a + (b - a) * cut[1]);
            if hole.has(from.middle(to)) {
                open = false;
            } else if from != to || !open {
                match out.last_mut().filter(|_| open) {
                    Some((piece, _)) => piece.push(to),
                    None => out.push((vec![from, to], length + line.length() * cut[0])),
                }
                open = true;
            }
        }
        length += line.length();
    }
    out
}

/// Shapes with the opacity of their colour. What crosses itself isn't darker there.
struct Layers {
    all: Vec<(Shape, f32)>,
}

impl Layers {
    fn draw(&mut self, colour: Rgba, draw: impl FnOnce(Shape, Color) -> Shape) {
        let alpha = colour.alpha();
        if alpha <= 0.0 {
            return;
        }
        let shape = match self.all.last_mut() {
            Some((shape, 1.0)) if alpha == 1.0 => std::mem::take(shape),
            _ => {
                self.all.push((Shape::new(), alpha));
                Shape::new()
            }
        };
        if let Some((last, _)) = self.all.last_mut() {
            *last = draw(shape, colour.solid().color());
        }
    }
}

impl Painter<'_> {
    fn colour(&self, name: &str) -> Rgba {
        colour::shown(name, self.dark)
    }

    fn part(
        &self,
        layers: &mut Layers,
        drawing: &Drawing,
        at: usize,
        place: &impl Fn(Point) -> Point,
        hole: Option<&Bounds>,
    ) {
        let part = &drawing.parts[at];
        let o = &drawing.options;
        let zoom = self.eye.zoom;
        let (colour, width, dash) = match part.used {
            Use::Stroke => (o.stroke.as_deref(), o.stroke_width, o.dash),
            Use::Hatching => (o.fill.as_deref(), drawing.hatching_width(), None),
            Use::Area => (o.fill.as_deref(), 0.0, None),
        };
        let Some(colour) = colour.map(|colour| self.colour(colour)) else { return };
        let miss = if part.used == Use::Hatching { MISS_INSIDE } else { MISS };
        let runs = runs(&part.ops, miss, place);
        if part.used == Use::Area {
            let path = runs
                .iter()
                .fold(Path::new(), |path, run| path.polygon(run.iter().map(|p| p32(*p)).collect::<Vec<_>>()));
            let around = matches!(drawing.made, Made::Curve | Made::Polygon | Made::Path);
            let rule = if around { FillRule::EvenOdd } else { FillRule::NonZero };
            let edge = StrokeStyle::new();
            return layers.draw(colour, |shape, colour| {
                shape.fill_path_with(&path, rule, colour).stroke_path_styled(&path, EDGE, &edge, colour)
            });
        }
        let width = (width * zoom) as f32;
        let dash = dash.map(|dash| dash.map(|part| (part * zoom) as f32));
        layers.draw(colour, |mut shape, colour| {
            for run in &runs {
                let pieces = match hole {
                    Some(hole) => outside(run, hole),
                    None => vec![(run.clone(), 0.0)],
                };
                for (piece, before) in pieces {
                    let points: Vec<[f32; 2]> = piece.into_iter().map(p32).collect();
                    shape = match dash {
                        Some(dash) => {
                            let style = StrokeStyle::new().with_dash_array(dash).with_dash_offset(before as f32);
                            shape.stroke_styled(points, false, width, style, colour)
                        }
                        None => shape.stroke_with(points, false, width, LineCap::Round, colour),
                    };
                }
            }
            shape
        });
    }

    /// The box of the canvas that an element is drawn on, in the sketch and not turned.
    fn canvas_box(&self, element: &Rc<Element>, coords: Bounds) -> Bounds {
        let shape = self.scene.shape(element);
        let all = shape.drawings.iter().flat_map(|drawing| &drawing.parts).flat_map(|part| &part.ops);
        let ends = all.map(|op| op.end()).chain(shape.ink.iter().copied());
        let around = Bounds::of(ends.filter(|p| p.is_finite()).map(|p| p + element.at()));
        coords.join(around).grown(element.stroke_width + 2.0)
    }

    /// Everything of an element that is drawn with lines.
    fn figure(&self, element: &Rc<Element>, opacity: f64) -> El {
        let coords = self.scene.coords(element);
        let shape = self.scene.shape(element);
        let area = self.canvas_box(element, coords);
        let zoom = self.eye.zoom;
        let label = self.scene.label_of(element).filter(|_| element.is_arrow()).map(|label| self.scene.coords(label));
        // The text at an arrow stays upright, so the arrow is turned point by point around it.
        let by_points = label.is_some() || self.level;
        let turned = if by_points { element.angle } else { 0.0 };
        let center = coords.center();
        let place = |p: Point| ((p + element.at()).turned(center, turned) - area.start()) * zoom;
        let hole = label.map(|label| {
            let grown = label.grown(PADDING);
            let (start, end) = ((grown.start() - area.start()) * zoom, (grown.end() - area.start()) * zoom);
            Bounds::new(start.x, start.y, end.x, end.y)
        });
        let mut layers = Layers { all: Vec::new() };
        for drawing in &shape.drawings {
            for at in 0..drawing.parts.len() {
                self.part(&mut layers, drawing, at, &place, hole.as_ref());
            }
        }
        if shape.ink.len() > 2 {
            let ink: Vec<Point> = shape.ink.iter().copied().map(place).collect();
            // The edge of what is filled is a little rough. A thin line over it is smooth.
            let path = round_off(&ink);
            let edge = StrokeStyle::new();
            layers.draw(self.colour(&element.stroke), |shape, colour| {
                shape.fill_path(&path, colour).stroke_path_styled(&path, EDGE, &edge, colour)
            });
        }
        let (w, h) = (area.width() * zoom, area.height() * zoom);
        let one = |(shape, alpha): (Shape, f32)| {
            // Rune rounds corners to parts of a pixel otherwise. Slim triangles become lines by
            // that, and it fills the box around those.
            let mut one =
                canvas(shape).pixel_snap(false).absolute(0.0, 0.0).size(w as f32, h as f32).layer_opacity(alpha);
            if element.angle != 0.0 && !by_points {
                let at = center - area.start();
                one = one
                    .origin((at.x / area.width()) as f32, (at.y / area.height()) as f32)
                    .rotate(element.angle as f32);
            }
            one
        };
        let mut all: Vec<El> = layers.all.into_iter().map(one).collect();
        let whole = if all.len() == 1 { all.remove(0) } else { el().size(w as f32, h as f32).children(all) };
        whole.layer_opacity(opacity as f32)
    }

    fn words(&self, element: &Element, words: &Text, opacity: f64) -> El {
        let zoom = self.eye.zoom;
        let lines = svg::lines_of(element, words);
        let colour = self.colour(&element.stroke);
        let style = fonts::style(&words.font, words.size * zoom, words.line_height);
        let style = rune::tok::TextStyle { optical_size: OpticalSize::Fixed(words.size as f32), ..style };
        let (w, h) = (element.width * zoom, element.height * zoom);
        let mut all = el().size(w as f32, h as f32);
        for (at, line) in words.text.split('\n').enumerate().filter(|(_, line)| !line.is_empty()) {
            let width = f64::from(rune::text::measure(line, &[], style, None).0);
            let own = rune::text::measure_line_metrics(line, style, None)
                .first()
                .map_or(0.0, |line| f64::from(line.baseline));
            let x = lines.x * zoom
                - match words.align {
                    TextAlign::Center => width / 2.0,
                    TextAlign::Right => width,
                    _ => 0.0,
                };
            let y = (lines.first + at as f64 * lines.step) * zoom - own;
            all = all.child(
                text(line.to_owned())
                    .font(style)
                    .color(colour.solid().color())
                    .absolute(x as f32, y as f32)
                    .layer_opacity(colour.alpha()),
            );
        }
        if element.angle != 0.0 {
            all = all.rotate(element.angle as f32);
        }
        all.layer_opacity(opacity as f32)
    }

    fn picture(&self, element: &Element, image: &Image, opacity: f64) -> El {
        let zoom = self.eye.zoom;
        let (w, h) = (element.width * zoom, element.height * zoom);
        let radius = element.corner_radius(element.width.min(element.height)) * zoom;
        let mut one = el().size(w as f32, h as f32).radius(radius as f32);
        match self.pictures.state(image.file.as_ref()) {
            State::Here(picture) => {
                let crop = match image.crop {
                    Some(crop) => {
                        let (kx, ky) = (w / crop.width, h / crop.height);
                        [-crop.x * kx, -crop.y * ky, crop.natural_width * kx, crop.natural_height * ky]
                    }
                    None => [0.0, 0.0, w, h],
                };
                one = one.pixels_wrap(picture.pixels(), crop.map(|side| side as f32), PixelsWrap::Extend);
                let drawn = image.file.as_ref().and_then(|file| self.pictures.0.get(file));
                if self.dark && drawn.is_some_and(|picture| picture.mime.contains("svg")) {
                    one = one.invert(0.93).hue_rotate(PI as f32);
                }
            }
            state => {
                // It isn't here yet, or can't be shown.
                let least = w.min(h);
                let size = (least * 0.4).min(100.0) as f32;
                let name = if matches!(state, State::Asked) { "image" } else { "file-text" };
                let grey = self.colour("#e7e7e7").color();
                one = one.fill(grey).center().child(glyph(name, size, self.colour("#888").color()));
            }
        }
        let (sx, sy) = image.scale;
        if (sx, sy) != (1.0, 1.0) {
            one = one.scale_xy(sx as f32, sy as f32);
        }
        if element.angle != 0.0 {
            one = one.rotate(element.angle as f32);
        }
        one.layer_opacity(opacity as f32)
    }

    fn frame(&self, frame: &Element) -> El {
        let zoom = self.eye.zoom;
        let line = frames::line_of(frame);
        let own = frames::has_line(frame);
        // The line that Excalidraw draws is as thick at every zoom, one that was chosen isn't.
        let width = (if own { line.width * zoom } else { line.width }) as f32;
        let (w, h) = ((frame.width * zoom) as f32, (frame.height * zoom) as f32);
        let half = width / 2.0;
        let colour = match &frame.kind {
            Kind::MagicFrame(_) => self.colour("#7affd7"),
            _ => self.colour(&line.colour),
        };
        el().absolute(-half, -half)
            .size(w + width, h + width)
            .radius(FRAME_RADIUS as f32 + half)
            .border(width, colour.color())
            .layer_opacity((frame.opacity / 100.0) as f32)
    }

    fn opacity(&self, element: &Element) -> f64 {
        let frame = element.frame.as_ref().and_then(|frame| self.scene.get(frame));
        let mut opacity = frame.map_or(100.0, |frame| frame.opacity) * element.opacity / 10000.0;
        if self.erased.contains(&element.id) || frame.is_some_and(|frame| self.erased.contains(&frame.id)) {
            opacity *= 0.2;
        }
        opacity
    }

    /// One element where it is on screen, without its frame around it.
    pub fn element(&self, element: &Rc<Element>) -> El {
        let coords = self.scene.coords(element);
        let opacity = self.opacity(element);
        let start = match &element.kind {
            Kind::Text(_) | Kind::Image(_) | Kind::Frame(_) | Kind::MagicFrame(_) => coords.start(),
            _ => self.canvas_box(element, coords).start(),
        };
        let at = self.eye.to_screen(start);
        let label = self.scene.label_of(element).filter(|_| element.is_arrow());
        let label = label.map(|label| (label.width.to_bits(), label.height.to_bits()));
        let looks = (
            (&element.id, element.version, element.nonce, label),
            (self.eye.zoom.to_bits(), opacity.to_bits(), self.dark),
            (&self.scene.paper, rune::text::font_epoch(), self.look_of_picture(element)),
        );
        let drawn = memo(format!("{}-{}", self.name, element.id), looks, || match &element.kind {
            Kind::Text(words) => self.words(element, words, opacity),
            Kind::Image(image) => self.picture(element, image, opacity),
            Kind::Frame(_) | Kind::MagicFrame(_) => el().child(self.frame(element)),
            _ => self.figure(element, opacity),
        });
        el().key(&*element.id).absolute(at.x as f32, at.y as f32).child(drawn)
    }

    fn look_of_picture(&self, element: &Element) -> u8 {
        element.image().map_or(0, |image| match self.pictures.state(image.file.as_ref()) {
            State::Asked => 1,
            State::Missing => 2,
            State::Here(_) => 3,
        })
    }

    /// The name above a frame, as large at every zoom.
    fn title(&self, frame: &Element) -> El {
        let at = self.eye.to_screen(frame.at());
        let colour = colour::shown(if self.dark { "#7a7a7a" } else { "#999999" }, false).color();
        let words = text(svg::frame_title(frame).to_owned()).font(ui(TITLE, NORMAL)).color(colour).truncate();
        let width = (frame.width * self.eye.zoom) as f32;
        let base = el().key(format!("{}-name", frame.id)).absolute(at.x as f32, at.y as f32 - TITLE * 1.45 - 3.0);
        base.w(width).child(words)
    }

    /// Those that can be seen, from the lowest to the highest.
    pub fn all(&self, sight: Bounds) -> Vec<El> {
        self.steps(sight).iter().map(|step| self.draw(step)).collect()
    }

    pub fn draw(&self, step: &Step) -> El {
        match &step.frame {
            _ if step.name => self.title(&step.element),
            Some(frame) => self.cut_off(self.element(&step.element), frame).key(&*step.element.id),
            None => self.element(&step.element),
        }
    }

    /// The same without drawing it.
    pub fn steps(&self, sight: Bounds) -> Vec<Step> {
        let step = |element: Rc<Element>| Step { element, frame: None, name: false };
        let mut out = Vec::new();
        let (embeds, others): (Vec<_>, Vec<_>) = self.scene.live().partition(|one| one.is_embed());
        for element in others.into_iter().chain(embeds) {
            // Texts in shapes and at arrows come right after those.
            if self.scene.container_of(element).is_some() || element.kind == Kind::Unknown {
                continue;
            }
            let label = self.scene.label_of(element);
            let mut around = self.scene.bounds(element).grown(element.stroke_width + 10.0);
            if let Some(label) = label {
                around = around.join(self.scene.bounds(label));
            }
            if element.is_frame() {
                around.y1 -= 40.0 / self.eye.zoom;
            }
            if !around.meets(&sight) {
                continue;
            }
            for one in [Some(element), label].into_iter().flatten() {
                if self.hidden == Some(&one.id) {
                    continue;
                }
                if self.cropping == Some(&one.id) {
                    let whole = Element { opacity: one.opacity * 0.3, ..crop::whole(one) };
                    out.push(step(Rc::new(Element { id: format!("{}-whole", one.id).into(), ..whole })));
                }
                let frame = self.frame_around(one).filter(|frame| self.scene.is_cut(one, frame)).cloned();
                out.push(Step { frame, ..step(one.clone()) });
            }
            if element.is_frame() {
                out.push(Step { name: true, ..step(element.clone()) });
            }
        }
        out
    }

    /// The frame that cuts an element off. For what is dragged that is the one below it.
    fn frame_around(&self, element: &Element) -> Option<&Rc<Element>> {
        let own = self.scene.container_of(element).map_or(element, |holder| holder);
        let frame = own.frame.as_ref();
        match self.dragged.filter(|(picked, _)| picked.contains(&own.id)) {
            Some((picked, target)) if !frame.is_some_and(|frame| picked.contains(frame)) => self.scene.get(target?),
            _ => self.scene.get(frame?),
        }
    }

    /// Only what is inside of a frame shows.
    fn cut_off(&self, drawn: El, frame: &Element) -> El {
        let at = self.eye.to_screen(frame.at());
        let (w, h) = ((frame.width * self.eye.zoom) as f32, (frame.height * self.eye.zoom) as f32);
        let inside = el().absolute(-at.x as f32, -at.y as f32).child(drawn);
        el().absolute(at.x as f32, at.y as f32).size(w, h).clip_rounded(FRAME_RADIUS as f32).child(inside)
    }
}

/// An outline that is round from the middle of each side to that of the next.
fn round_off(ink: &[Point]) -> Path {
    let (Some(first), Some(last)) = (ink.first(), ink.last()) else { return Path::new() };
    let mut path = Path::new().move_to(p32(first.middle(*ink.get(1).unwrap_or(first))));
    for at in 1..=ink.len() {
        let (corner, next) = (ink[at % ink.len()], ink[(at + 1) % ink.len()]);
        // It begins and ends in a corner.
        path = if at == ink.len() - 1 {
            path.quad_to(p32(corner), p32(last.middle(*first))).line_to(p32(*first))
        } else {
            path.quad_to(p32(corner), p32(corner.middle(next)))
        };
    }
    path.close()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_interrupted_by_a_box() {
        let run = [pt(0.0, 0.0), pt(50.0, 0.0), pt(100.0, 0.0)];
        let pieces = outside(&run, &Bounds::new(20.0, -5.0, 60.0, 5.0));
        assert_eq!(pieces, [(vec![pt(0.0, 0.0), pt(20.0, 0.0)], 0.0), (vec![pt(60.0, 0.0), pt(100.0, 0.0)], 60.0)]);
        assert_eq!(outside(&run, &Bounds::new(0.0, 5.0, 60.0, 9.0)).len(), 1);
        assert!(outside(&run, &Bounds::new(-10.0, -5.0, 160.0, 5.0)).is_empty());
    }

    #[test]
    fn short_lines_stay_close_to_a_curve() {
        let curve = Curve(pt(0.0, 0.0), pt(30.0, 4.0), pt(60.0, -3.0), pt(120.0, 2.0));
        let drawn = |miss: f64| {
            let mut out = vec![curve.0];
            along(&curve, miss, &mut out);
            out
        };
        for miss in [MISS, MISS_INSIDE] {
            let line = drawn(miss);
            let far =
                |p: Point| line.windows(2).map(|pair| Line(pair[0], pair[1]).distance(p)).fold(f64::MAX, f64::min);
            assert!((0..=100).all(|step| far(curve.at(f64::from(step) / 100.0)) <= miss));
        }
        assert!(drawn(MISS_INSIDE).len() * 3 <= drawn(MISS).len() * 2);
    }

    #[test]
    fn the_eye_goes_there_and_back() {
        let eye = Eye { scroll: pt(10.0, -20.0), zoom: 2.5 };
        assert_eq!(eye.to_sketch(eye.to_screen(pt(7.0, 9.0))), pt(7.0, 9.0));
        let eye = Eye::around(Bounds::new(0.0, 0.0, 200.0, 100.0), 100.0, 100.0, 1.0);
        assert_eq!((eye.zoom, eye.to_screen(pt(100.0, 50.0))), (0.5, pt(50.0, 50.0)));
    }
}
