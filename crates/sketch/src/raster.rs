//! A sketch as pixels, without a window and without a graphics card. Rune's painter for
//! that can't turn or mirror anything, so words and pictures which are turned are painted
//! level first, each on a sheet of its own, and then laid down as they are to be.

use std::collections::HashSet;
use std::rc::Rc;

use rune::render::cpu_boot::{CpuPainter, Scene as Drawn, Target, attach_text};
use rune::{Color, El, Env, Runtime, el};

use crate::colour;
use crate::element::Element;
use crate::export::{Export, Part};
use crate::math::{Bounds, Point, pt};
use crate::paint::{Eye, FRAME_RADIUS, Painter, Step};
use crate::pictures::Pictures;

/// Pixels to a side that a picture can have.
const LARGEST: f64 = 8000.0;
/// What is turned is painted this much larger, so that it stays sharp.
const FINER: f64 = 2.0;
/// Where each pixel of what is turned is looked at.
const LOOKS: [(f64, f64); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

/// Pixels whose colours are weakened by how much can be seen through them.
struct Sheet {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

/// What is painted level.
struct Page {
    part: Part,
    eye: Eye,
    dark: bool,
    size: (f64, f64),
    ground: Color,
    /// Which of the steps, counted from the lowest one. Or a single element instead.
    steps: std::ops::Range<usize>,
    single: Option<Rc<Element>>,
}

impl Page {
    fn view(&self) -> El {
        let nothing = HashSet::new();
        let mut painter = Painter::new(&self.part.scene, &self.part.pictures, self.eye, self.dark, &nothing);
        painter.level = true;
        let base = el().size(self.size.0 as f32, self.size.1 as f32).clip_soft(0.0).fill(self.ground);
        match &self.single {
            Some(one) => base.child(painter.element(one)),
            None => base.children(painter.steps(EVERYWHERE)[self.steps.clone()].iter().map(|step| painter.draw(step))),
        }
    }

    fn paint(self, scale: f64) -> Result<Sheet, String> {
        let (width, height) = self.size;
        let size = ((width * scale).ceil() as u32, (height * scale).ceil() as u32);
        let env = Env::new(true, scale as f32);
        let mut rt = Runtime::new(self, |page: &Self, _| page.view(), (width as f32, height as f32), env);
        attach_text(&mut rt.text.atlas);
        // Letters and pictures are there from the second on.
        for _ in 0..3 {
            rt.frame(0.0);
        }
        let mut painter = CpuPainter::new(4);
        painter.fill_masks(&mut rt.text.atlas);
        let mut bytes = vec![0u8; size.0 as usize * size.1 as usize * 4];
        let nodes = rt.spatial_nodes().to_vec();
        let scene = Drawn::new(&rt.instances, &rt.text.atlas, &rt.images, size, [0.0; 4]);
        let scene = scene.spatial_nodes(&nodes).lcd(false);
        painter.paint(&scene, &mut Target::new(&mut bytes, size.0, size.1)).map_err(|reason| format!("{reason:?}"))?;
        let part = |byte: u8| f32::from(byte) / 255.0;
        let pixels = bytes.as_chunks::<4>().0.iter().map(|[b, g, r, a]| [part(*r), part(*g), part(*b), part(*a)]);
        Ok(Sheet { width: size.0 as usize, height: size.1 as usize, pixels: pixels.collect() })
    }
}

const EVERYWHERE: Bounds = Bounds { x1: f64::MIN, y1: f64::MIN, x2: f64::MAX, y2: f64::MAX };

fn over(below: &mut [f32; 4], above: [f32; 4]) {
    for side in 0..4 {
        below[side] = above[side] + below[side] * (1.0 - above[3]);
    }
}

impl Sheet {
    fn lay(&mut self, other: &Self) {
        self.pixels.iter_mut().zip(&other.pixels).for_each(|(below, above)| over(below, *above));
    }

    fn pixel(&self, x: isize, y: isize) -> [f32; 4] {
        let inside = x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height;
        if inside { self.pixels[y as usize * self.width + x as usize] } else { [0.0; 4] }
    }

    /// The colour at a place, out of the four pixels around it.
    fn at(&self, p: Point) -> [f32; 4] {
        let (x, y) = (p.x - 0.5, p.y - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (right, down) = ((x - left) as f32, (y - top) as f32);
        let mut out = [0.0; 4];
        for (dx, dy, part) in [
            (0, 0, (1.0 - right) * (1.0 - down)),
            (1, 0, right * (1.0 - down)),
            (0, 1, (1.0 - right) * down),
            (1, 1, right * down),
        ] {
            let pixel = self.pixel(left as isize + dx, top as isize + dy);
            (0..4).for_each(|side| out[side] += pixel[side] * part);
        }
        out
    }

    fn png(&self) -> Result<Vec<u8>, String> {
        let byte = |part: f32| (part * 255.0).round().clamp(0.0, 255.0) as u8;
        let plain = |[r, g, b, a]: &[f32; 4]| {
            let part = |part: f32| if *a > 0.0 { byte(part / a) } else { 0 };
            [part(*r), part(*g), part(*b), byte(*a)]
        };
        let bytes: Vec<u8> = self.pixels.iter().flat_map(plain).collect();
        let (width, height) = (self.width as u32, self.height as u32);
        rune::encode_png_rgba8(width, height, &bytes).map_err(|error| error.to_string())
    }
}

/// Whether an element can't be painted as it is.
fn is_turned(step: &Step) -> bool {
    let one = &step.element;
    let mirrored = one.image().is_some_and(|image| image.scale != (1.0, 1.0));
    !step.name && (one.is_text() || one.is_image()) && (one.angle != 0.0 || mirrored)
}

/// Whether a place is inside of a frame, whose corners are round.
fn in_frame(frame: &Element, p: Point) -> bool {
    let around = frame.frame_box();
    let past = |at: f64, from: f64, to: f64| (from + FRAME_RADIUS - at).max(at - to + FRAME_RADIUS).max(0.0);
    around.has(p) && past(p.x, around.x1, around.x2).hypot(past(p.y, around.y1, around.y2)) <= FRAME_RADIUS
}

struct Picture<'a> {
    part: &'a Part,
    how: &'a Export,
    /// Of the sketch, in this picture.
    area: Bounds,
    scale: f64,
}

impl Picture<'_> {
    fn page(&self, area: Bounds) -> Page {
        Page {
            part: self.part.copy(),
            eye: Eye { scroll: -area.start(), zoom: 1.0 },
            dark: self.how.dark,
            size: (area.width().max(1.0), area.height().max(1.0)),
            ground: Color::TRANSPARENT,
            steps: 0..0,
            single: None,
        }
    }

    /// Lays a turned element down.
    fn stamp(&self, sheet: &mut Sheet, step: &Step) -> Result<(), String> {
        let one = &step.element;
        let coords = self.part.scene.coords(one);
        let (center, angle) = (coords.center(), one.angle);
        // Letters can reach out of the box around a text.
        let room = one.text().map_or(1.0, |text| text.size);
        let own = coords.grown(room);
        let corners = own.corners().map(|corner| corner.turned(center, angle));
        let around = Bounds::of(corners).grown(1.0 / self.scale);
        if !around.meets(&self.area) {
            return Ok(());
        }
        let mut level = Element { angle: 0.0, ..(**one).clone() };
        let mut mirror = pt(1.0, 1.0);
        if let Some(image) = level.image_mut() {
            mirror = pt(image.scale.0.signum(), image.scale.1.signum());
            image.scale = (1.0, 1.0);
        }
        let finer = (self.scale * FINER).min(LARGEST / own.width().max(own.height()).max(1.0));
        let painted = Page { single: Some(Rc::new(level)), ..self.page(own) }.paint(finer)?;
        // From a place in this picture to one on the painted sheet. It is the same step from
        // every pixel to the next.
        let place = |p: Point| {
            let from = (self.area.start() + p * (1.0 / self.scale)).turned(center, -angle) - center;
            (center + pt(from.x * mirror.x, from.y * mirror.y) - own.start()) * finer
        };
        let start = place(pt(0.0, 0.0));
        let (right, down) = (place(pt(1.0, 0.0)) - start, place(pt(0.0, 1.0)) - start);
        let pixel = |at: f64, from: f64| ((at - from) * self.scale).floor().max(0.0) as usize;
        let columns = pixel(around.x1, self.area.x1)..(pixel(around.x2, self.area.x1) + 1).min(sheet.width);
        let rows = pixel(around.y1, self.area.y1)..(pixel(around.y2, self.area.y1) + 1).min(sheet.height);
        let (width, height) = (painted.width as f64, painted.height as f64);
        for y in rows {
            for x in columns.clone() {
                let first = start + right * x as f64 + down * y as f64;
                let middle = first + (right + down) * 0.5;
                if middle.x < -finer || middle.y < -finer || middle.x > width + finer || middle.y > height + finer {
                    continue;
                }
                let mut sum = [0.0; 4];
                for (dx, dy) in LOOKS {
                    let inside = |frame: &Rc<Element>| {
                        in_frame(frame, self.area.start() + pt(x as f64 + dx, y as f64 + dy) * (1.0 / self.scale))
                    };
                    if step.frame.as_ref().is_none_or(inside) {
                        let colour = painted.at(first + right * dx + down * dy);
                        (0..4).for_each(|side| sum[side] += colour[side]);
                    }
                }
                over(&mut sheet.pixels[y * sheet.width + x], sum.map(|side| side / LOOKS.len() as f32));
            }
        }
        Ok(())
    }
}

/// Paints a part of a sketch into a PNG file.
pub fn paint(part: &Part, how: &Export) -> Result<Vec<u8>, String> {
    let area = part.area();
    let scale = how.scale.min(LARGEST / area.width().max(area.height()).max(1.0));
    let picture = Picture { part, how, area, scale };
    let nothing = HashSet::new();
    let nowhere = Pictures::default();
    let steps = Painter::new(&part.scene, &nowhere, Eye::default(), how.dark, &nothing).steps(EVERYWHERE);
    let ground = part.ground(how).map_or(Color::TRANSPARENT, |ground| colour::shown(&ground, how.dark).color());
    let turned: Vec<usize> = (0..steps.len()).filter(|at| is_turned(&steps[*at])).collect();
    // Everything between two that are turned is painted at once.
    let until = |at: Option<&usize>| at.copied().unwrap_or(steps.len());
    let mut sheet = Page { steps: 0..until(turned.first()), ground, ..picture.page(area) }.paint(scale)?;
    for (n, at) in turned.iter().enumerate() {
        picture.stamp(&mut sheet, &steps[*at])?;
        let next = at + 1..until(turned.get(n + 1));
        if !next.is_empty() {
            sheet.lay(&Page { steps: next, ..picture.page(area) }.paint(scale)?);
        }
    }
    sheet.png()
}
