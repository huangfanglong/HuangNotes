//! A sketch as SVG, built as `staticSvgScene.ts` and `scene/export.ts` of Excalidraw 0.18
//! (MIT) build it. The older version of the app shows sketches in notes by the picture
//! that they store of themselves, so that picture has to be the same as there.

use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

use crate::element::{Colour, Element, Font, Kind, Name, Text, TextAlign, VerticalAlign};
use crate::fonts;
use crate::format::safe_link;
use crate::frames;
use crate::math::{Bounds, Point, pt};
use crate::rough::{Drawing, Made, Op, Use};
use crate::scene::Scene;
use crate::shape;
use crate::text;

/// What an SVG is to be like.
#[derive(Clone, Debug)]
pub struct Look {
    pub padding: f64,
    pub scale: f64,
    /// The colour behind it all, if it is to be seen.
    pub background: Option<Colour>,
    pub dark: bool,
    /// Rules that bring the fonts along.
    pub fonts: String,
    /// Pictures as addresses that hold them, by the name that elements have for them.
    pub pictures: HashMap<Name, String>,
    /// Only what lies in this frame, without its line.
    pub only: Option<Bounds>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            padding: 10.0,
            scale: 1.0,
            background: None,
            dark: false,
            fonts: String::new(),
            pictures: HashMap::new(),
            only: None,
        }
    }
}

/// A number as a browser writes it.
pub fn number(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    let size = n.abs();
    if size >= 1e21 {
        format!("{n:e}").replace('e', "e+")
    } else if size < 1e-6 {
        format!("{n:e}")
    } else {
        format!("{n}")
    }
}

/// With two decimals at most. Halves go away from zero.
fn short(n: f64) -> String {
    let half = (n * 8.0).fract() == 0.0 && (n * 4.0).fract() != 0.0;
    let rounded =
        if half { n.signum() * (n.abs() * 100.0).ceil() / 100.0 } else { format!("{n:.2}").parse().unwrap_or(0.0) };
    number(rounded)
}

/// Without what comes after the second decimal.
fn cut(n: f64) -> String {
    let all = number(n);
    match all.split_once('.') {
        Some(_) if all.contains('e') => "0".into(),
        Some((whole, part)) => format!("{whole}.{}", &part[..part.len().min(2)]),
        None => all,
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The steps of a path as SVG has them.
fn path_of(ops: &[Op]) -> String {
    let mut out = String::new();
    for op in ops {
        let _ = match op {
            Op::Move(p) => write!(out, "M{} {} ", short(p.x), short(p.y)),
            Op::Line(p) => write!(out, "L{} {} ", short(p.x), short(p.y)),
            Op::Curve(a, b, p) => write!(
                out,
                "C{} {}, {} {}, {} {} ",
                short(a.x),
                short(a.y),
                short(b.x),
                short(b.y),
                short(p.x),
                short(p.y)
            ),
        };
    }
    out.truncate(out.trim_end().len());
    out
}

/// The outline of a freehand stroke, round from corner to corner.
pub fn ink_path(ink: &[Point]) -> String {
    let (Some(first), Some(last)) = (ink.first(), ink.last()) else { return String::new() };
    let put = |p: Point| format!("{},{}", cut(p.x), cut(p.y));
    let mut out = format!("M {} Q", put(*first));
    for pair in ink.windows(2) {
        let _ = write!(out, " {} {}", put(pair[0]), put(pair[0].middle(pair[1])));
    }
    let _ = write!(out, " {} {} L {} Z", put(*last), put(last.middle(*first)), put(*first));
    out
}

/// Whether a text begins with a letter of a script that is written from the right.
pub fn is_from_right(text: &str) -> bool {
    let right = |c: char| matches!(c, '\u{591}'..='\u{7FF}' | '\u{FB1D}'..='\u{FDFD}' | '\u{FE70}'..='\u{FEFC}');
    let left = |c: char| {
        c.is_ascii_alphabetic()
            || matches!(c, '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2B8}' | '\u{300}'..='\u{590}'
                | '\u{800}'..='\u{1FFF}' | '\u{2C00}'..='\u{FB1C}' | '\u{FDFE}'..='\u{FE6F}' | '\u{FEFD}'..)
    };
    text.chars().find(|c| right(*c) || left(*c)).is_some_and(right)
}

/// How a line of a text is placed.
pub struct Lines {
    pub x: f64,
    pub first: f64,
    pub step: f64,
}

/// Where the lines of a text begin, end or have their middle, and what they stand on.
pub fn lines_of(element: &Element, text: &Text) -> Lines {
    let x = match text.align {
        TextAlign::Center => element.width / 2.0,
        TextAlign::Right => element.width,
        _ => 0.0,
    };
    let first = fonts::baseline(&text.font, text.size, text.line_height);
    Lines { x, first, step: text.size * text.line_height }
}

/// The name above a frame.
pub fn frame_title(frame: &Element) -> &str {
    match &frame.kind {
        Kind::Frame(name) | Kind::MagicFrame(name) if name.is_some() => name.as_deref().unwrap_or_default(),
        Kind::MagicFrame(_) => "AI Frame",
        _ => "Frame",
    }
}

fn small_text(words: &str, size: f64, at: Point, colour: &str) -> Element {
    let text = Text {
        text: words.into(),
        original: words.into(),
        size,
        font: Font::Own(2),
        align: TextAlign::Left,
        vertical: VerticalAlign::Top,
        container: None,
        auto_resize: true,
        line_height: 1.25,
    };
    let (width, height) = text::size_of(&text);
    let mut element = Element::new(Kind::Text(text), at);
    (element.width, element.height, element.stroke) = (width, height, colour.into());
    element
}

/// The name of a frame as a text above it, no wider than the frame.
fn title_text(frame: &Element, dark: bool) -> Element {
    let mut words = frame_title(frame).to_owned();
    let wide = |words: &str| text::line_width(words, &Font::Own(2), 14.0) > frame.width;
    let long = wide(&words);
    if long {
        let ends: Vec<usize> = words.char_indices().map(|(at, _)| at).collect();
        let fits = ends.iter().rev().map(|end| format!("{}...", &words[..*end])).find(|words| !wide(words));
        words = fits.unwrap_or(words);
    }
    let mut title = small_text(&words, 14.0, pt(frame.x, frame.y - 3.0), if dark { "#7a7a7a" } else { "#999999" });
    title.y -= title.height;
    if long {
        title.width = frame.width;
    }
    title
}

struct Page<'a> {
    scene: &'a Scene,
    look: &'a Look,
    out: String,
    /// From the sketch to the picture.
    offset: Point,
}

impl Page<'_> {
    fn open(&mut self, name: &str, attributes: &[(&str, String)]) {
        let _ = write!(self.out, "<{name}");
        for (name, value) in attributes {
            let _ = write!(self.out, " {name}=\"{}\"", escape(value));
        }
        self.out.push('>');
    }

    fn close(&mut self, name: &str) {
        let _ = write!(self.out, "</{name}>");
    }

    fn whole(&mut self, name: &str, attributes: &[(&str, String)]) {
        self.open(name, attributes);
        self.close(name);
    }

    /// One path for each part of a drawing.
    fn parts(&mut self, drawing: &Drawing) {
        let o = &drawing.options;
        for part in &drawing.parts {
            let fill = || o.fill.as_deref().unwrap_or_default().to_owned();
            let mut attributes = vec![("d", path_of(&part.ops))];
            match part.used {
                Use::Stroke => {
                    attributes.push(("stroke", o.stroke.as_deref().unwrap_or("none").to_owned()));
                    attributes.push(("stroke-width", number(o.stroke_width)));
                    attributes.push(("fill", "none".into()));
                    if let Some([dash, gap]) = o.dash {
                        attributes.push(("stroke-dasharray", format!("{} {}", number(dash), number(gap))));
                    }
                }
                Use::Area => {
                    attributes.push(("stroke", "none".into()));
                    attributes.push(("stroke-width", "0".into()));
                    attributes.push(("fill", fill()));
                    if matches!(drawing.made, Made::Curve | Made::Polygon) {
                        attributes.push(("fill-rule", "evenodd".into()));
                    }
                }
                Use::Hatching => {
                    attributes.push(("stroke", fill()));
                    attributes.push(("stroke-width", number(drawing.hatching_width())));
                    attributes.push(("fill", "none".into()));
                }
            }
            self.whole("path", &attributes);
        }
    }

    fn element(&mut self, element: &Rc<Element>, coords: Bounds, frame: Option<&Rc<Element>>) {
        let place = element.at() + self.offset;
        let shape = self.scene.shape(element);
        let mut place = place;
        let mut middle =
            pt(coords.width() / 2.0 - (element.x - coords.x1), coords.height() / 2.0 - (element.y - coords.y1));
        // The text at an arrow is stored where it was once, and shown where the arrow is now.
        if let Some(arrow) = self.scene.container_of(element).filter(|holder| holder.is_arrow()) {
            let around = self.scene.coords(arrow);
            let start = coords.start();
            middle = pt(around.width() / 2.0 - (start.x - around.x1), around.height() / 2.0 - (start.y - around.y1));
            place = place + start - element.at();
        }
        let turned = |p: Point, m: Point| {
            let degrees = 180.0 * element.angle / std::f64::consts::PI;
            let [x, y, degrees, cx, cy] = [p.x, p.y, degrees, m.x, m.y].map(number);
            format!("translate({x} {y}) rotate({degrees} {cx} {cy})")
        };
        let transform = ("transform", turned(place, middle));
        let opacity = frame.map_or(100.0, |frame| frame.opacity) * element.opacity / 10000.0;
        let faint = |list: &mut Vec<(&str, String)>| {
            if opacity != 1.0 {
                list.push(("stroke-opacity", number(opacity)));
                list.push(("fill-opacity", number(opacity)));
            }
        };
        if let Some(link) = &element.link {
            self.open("a", &[("href", safe_link(link).to_string())]);
        }
        if let Some(frame) = frame {
            self.open("g", &[("clip-path", format!("url(#{})", frame.id))]);
        }
        match &element.kind {
            Kind::Rectangle | Kind::Diamond | Kind::Ellipse | Kind::Embeddable | Kind::Iframe => {
                let mut attributes = Vec::new();
                faint(&mut attributes);
                attributes.extend([("stroke-linecap", "round".into()), transform]);
                self.open("g", &attributes);
                shape.drawings.iter().for_each(|drawing| self.parts(drawing));
                self.close("g");
            }
            Kind::Line(linear) | Kind::Arrow(linear) => {
                let label = self.scene.label_of(element).map(|label| (label.clone(), self.scene.coords(label)));
                let mask = format!("mask-{}", element.id);
                let mut attributes = Vec::new();
                if label.is_some() {
                    attributes.push(("mask", format!("url(#{mask})")));
                }
                attributes.push(("stroke-linecap", "round".into()));
                self.open("g", &attributes);
                let around = shape::is_loop(&linear.points, 1.0) && &*element.background != "transparent";
                for drawing in &shape.drawings {
                    let mut attributes = Vec::new();
                    faint(&mut attributes);
                    attributes.push(transform.clone());
                    if around && !element.is_arrow() {
                        attributes.push(("fill-rule", "evenodd".into()));
                    }
                    self.open("g", &attributes);
                    self.parts(drawing);
                    self.close("g");
                }
                self.close("g");
                self.mask(element, place, &mask, label.map(|(_, coords)| coords));
            }
            Kind::Freedraw(_) => {
                let mut attributes = Vec::new();
                faint(&mut attributes);
                attributes.extend([transform, ("stroke", "none".into())]);
                self.open("g", &attributes);
                shape.drawings.iter().for_each(|drawing| self.parts(drawing));
                self.whole("path", &[("fill", element.stroke.to_string()), ("d", ink_path(&shape.ink))]);
                self.close("g");
            }
            Kind::Text(text) => {
                let mut attributes = Vec::new();
                faint(&mut attributes);
                attributes.push(transform);
                self.open("g", &attributes);
                self.words(element, text);
                self.close("g");
            }
            Kind::Image(_) => self.picture(element, place, middle, opacity),
            Kind::Frame(_) | Kind::MagicFrame(_) => {
                let line = frames::line_of(element);
                self.whole(
                    "rect",
                    &[
                        transform,
                        ("width", format!("{}px", number(element.width))),
                        ("height", format!("{}px", number(element.height))),
                        ("rx", "8".into()),
                        ("ry", "8".into()),
                        ("fill", "none".into()),
                        ("stroke", line.colour.to_string()),
                        ("stroke-width", number(line.width)),
                    ],
                );
            }
            Kind::Unknown => {}
        }
        if frame.is_some() {
            self.close("g");
        }
        if element.link.is_some() {
            self.close("a");
        }
    }

    /// Where a text interrupts its arrow.
    fn mask(&mut self, element: &Element, place: Point, id: &str, label: Option<Bounds>) {
        let Some(label) = label else { return self.whole("mask", &[]) };
        self.open("mask", &[("id", id.to_owned())]);
        self.whole(
            "rect",
            &[
                ("x", "0".into()),
                ("y", "0".into()),
                ("fill", "#fff".into()),
                ("width", number(element.width + 100.0 + place.x)),
                ("height", number(element.height + 100.0 + place.y)),
            ],
        );
        self.whole(
            "rect",
            &[
                ("x", number(place.x + label.x1 - element.x)),
                ("y", number(place.y + label.y1 - element.y)),
                ("fill", "#000".into()),
                ("width", number(label.width())),
                ("height", number(label.height())),
                ("opacity", "1".into()),
            ],
        );
        self.close("mask");
    }

    fn words(&mut self, element: &Element, text: &Text) {
        let lines = lines_of(element, text);
        let from_right = is_from_right(&text.text);
        let anchor = match text.align {
            TextAlign::Center => "middle",
            TextAlign::Right => "end",
            _ if from_right => "end",
            _ => "start",
        };
        for (at, line) in text.text.replace("\r\n", "\n").replace('\r', "\n").split('\n').enumerate() {
            self.open(
                "text",
                &[
                    ("x", number(lines.x)),
                    ("y", number(at as f64 * lines.step + lines.first)),
                    ("font-family", fonts::css(&text.font)),
                    ("font-size", format!("{}px", number(text.size))),
                    ("fill", element.stroke.to_string()),
                    ("text-anchor", anchor.into()),
                    ("style", "white-space: pre;".into()),
                    ("direction", if from_right { "rtl" } else { "ltr" }.into()),
                    ("dominant-baseline", "alphabetic".into()),
                ],
            );
            self.out.push_str(&escape(line));
            self.close("text");
        }
    }

    fn picture(&mut self, element: &Element, place: Point, middle: Point, opacity: f64) {
        let Some(image) = element.image() else { return };
        let Some(address) = image.file.as_ref().and_then(|file| self.look.pictures.get(file)).cloned() else { return };
        let (w, h) = (element.width, element.height);
        let radius = element.corner_radius(w.min(h));
        let clip = format!("image-clipPath-{}", element.id);
        let rect = [("width", number(w)), ("height", number(h)), ("rx", number(radius)), ("ry", number(radius))];
        self.open("clipPath", &[("id", clip.clone())]);
        self.whole("rect", &rect);
        self.close("clipPath");
        let [x, y, cx, cy] = [place.x, place.y, middle.x, middle.y].map(number);
        let degrees = number(180.0 * element.angle / std::f64::consts::PI);
        let mut transform = format!("translate({x} {y}) rotate({degrees} {cx} {cy})");
        if image.scale != (1.0, 1.0) {
            let (sx, sy) = (number(image.scale.0), number(image.scale.1));
            let _ = write!(
                transform,
                " translate({cx} {cy}) scale({sx} {sy}) translate({} {})",
                number(-middle.x),
                number(-middle.y)
            );
        }
        let mut attributes =
            vec![("transform", transform), ("clip-path", format!("url(#{clip})")), ("opacity", number(opacity))];
        if self.look.dark && !address.starts_with("data:image/svg") {
            attributes.push(("filter", "invert(100%) hue-rotate(180deg) saturate(1.25)".into()));
        }
        self.open("g", &attributes);
        // The whole picture, moved so that the part that shows comes to where it belongs.
        let (kx, ky, left, top, whole_w, whole_h) = match image.crop {
            Some(crop) => (w / crop.width, h / crop.height, crop.x, crop.y, crop.natural_width, crop.natural_height),
            None => (1.0, 1.0, 0.0, 0.0, w, h),
        };
        self.whole(
            "image",
            &[
                ("x", number(-left * kx)),
                ("y", number(-top * ky)),
                ("width", number(whole_w * kx)),
                ("height", number(whole_h * ky)),
                ("preserveAspectRatio", "none".into()),
                ("href", address),
            ],
        );
        self.close("g");
    }
}

/// The area that a picture of these elements shows. What is in a frame can't reach out of it.
pub fn area(scene: &Scene, elements: &[Rc<Element>]) -> Bounds {
    let in_frame = |one: &Element| {
        one.frame.as_ref().is_some_and(|frame| elements.iter().any(|other| other.id == *frame && other.is_frame()))
    };
    let mut all = scene.common_bounds(elements.iter().filter(|one| !in_frame(one))).unwrap_or(Bounds::NONE);
    for frame in elements.iter().filter(|one| one.is_frame()) {
        // Its name is above it.
        all = all.join(Bounds::new(frame.x, frame.y - 20.5, frame.x + frame.width, frame.y));
    }
    if all.is_empty() { Bounds::new(0.0, 0.0, 0.0, 0.0) } else { all }
}

/// Draws elements, which are those of the scene or some of them.
pub fn draw(scene: &Scene, elements: &[Rc<Element>], look: &Look) -> String {
    let (around, padding) = match look.only {
        Some(only) => (only, 0.0),
        None => (area(scene, elements), look.padding),
    };
    let (width, height) = (around.width() + padding * 2.0, around.height() + padding * 2.0);
    let offset = pt(-around.x1 + padding, -around.y1 + padding);
    let mut page = Page { scene, look, out: String::new(), offset };
    let mut attributes = vec![
        ("version", "1.1".to_owned()),
        ("xmlns", "http://www.w3.org/2000/svg".into()),
        ("viewBox", format!("0 0 {} {}", number(width), number(height))),
        ("width", number(width * look.scale)),
        ("height", number(height * look.scale)),
    ];
    if look.dark {
        attributes.push(("filter", "invert(93%) hue-rotate(180deg)".into()));
    }
    page.open("svg", &attributes);
    page.out.push_str("<!-- svg-source:excalidraw --><metadata></metadata>");
    page.open("defs", &[]);
    for frame in elements.iter().filter(|one| one.is_frame()) {
        page.open("clipPath", &[("id", frame.id.to_string())]);
        let [x, y, angle, cx, cy] =
            [frame.x + offset.x, frame.y + offset.y, frame.angle, frame.width / 2.0, frame.height / 2.0].map(number);
        page.whole(
            "rect",
            &[
                ("transform", format!("translate({x} {y}) rotate({angle} {cx} {cy})")),
                ("width", number(frame.width)),
                ("height", number(frame.height)),
                ("rx", "8".into()),
                ("ry", "8".into()),
            ],
        );
        page.close("clipPath");
    }
    let _ = write!(page.out, "<style class=\"style-fonts\">\n      {}</style>", look.fonts);
    page.close("defs");
    if let Some(background) = &look.background {
        let size = [("width", number(width)), ("height", number(height)), ("fill", background.to_string())];
        page.open("rect", &[("x", "0".into()), ("y", "0".into())]);
        page.out.pop();
        for (name, value) in size {
            let _ = write!(page.out, " {name}=\"{}\"", escape(&value));
        }
        page.out.push('>');
        page.close("rect");
    }
    let (embeds, others): (Vec<_>, Vec<_>) = elements.iter().partition(|one| one.is_embed());
    for element in others.into_iter().chain(embeds) {
        let held = scene.container_of(element).is_some_and(|holder| elements.iter().any(|one| one.id == holder.id));
        if element.deleted || held {
            continue;
        }
        if element.is_frame() {
            let title = Rc::new(title_text(element, look.dark));
            page.element(&title, title.frame_box(), None);
        }
        for one in [Some(element), scene.label_of(element)].into_iter().flatten() {
            let frame = one.frame.as_ref().and_then(|frame| elements.iter().find(|other| other.id == *frame));
            page.element(one, scene.coords(one), frame);
        }
    }
    page.close("svg");
    page.out
}
