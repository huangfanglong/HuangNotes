//! Draws notes and their connections.

use std::cell::RefCell;
use std::collections::HashMap;

use huangnotes_base::fonts::{NORMAL, STRONG};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::{Cloth, Theme};
use huangnotes_base::types::EdgeKind;
use rune::shape::StrokeStyle;
use rune::tok::TextStyle;
use rune::{Align, Color, El, LineCap, Path, Shape, canvas, el, text};

use super::Connections;
use super::lettering::{Font, SMALL, TEXT, Written, dot_scale};
use super::spread::{Dot, Line};
use crate::board::names::board_icon;
use crate::board::part::lies;
use crate::board::ruler::{Type, ruler};
use crate::board::space::{Point, Rect, Size};

/// How a kind of line is drawn. They differ in their pattern first, so that nobody has to
/// tell greys apart.
pub struct Stroke {
    pub dash: [f32; 2],
    pub width: f32,
    pub opacity: f32,
    pub cap: LineCap,
}

pub const fn stroke(kind: EdgeKind) -> Stroke {
    match kind {
        EdgeKind::Relation => Stroke { dash: [0.0, 0.0], width: 1.5, opacity: 1.0, cap: LineCap::Butt },
        EdgeKind::Link => Stroke { dash: [5.0, 4.0], width: 1.25, opacity: 0.85, cap: LineCap::Butt },
        EdgeKind::Inside => Stroke { dash: [0.0, 5.0], width: 2.0, opacity: 0.6, cap: LineCap::Round },
    }
}

impl Stroke {
    /// Adds a curve to a drawing.
    pub fn draw(&self, shape: Shape, path: &Path, color: Color) -> Shape {
        let style = StrokeStyle::new().with_cap(self.cap).with_dash_array(self.dash);
        shape.stroke_path_styled(path, self.width, &style, color)
    }
}

pub fn line_ink(t: &Theme, kind: EdgeKind) -> Color {
    if kind == EdgeKind::Relation { t.ink_2 } else { t.ink_3 }
}

fn style(font: Font) -> TextStyle {
    let (size, weight) = match font {
        Font::Name => (TEXT, NORMAL),
        Font::Middle => (TEXT, STRONG),
        Font::Label => (SMALL, NORMAL),
    };
    Type::App.style(size as f32, weight)
}

/// Cuts texts, and remembers those it has cut.
#[derive(Default)]
pub struct Fitter(RefCell<HashMap<Asked, (String, f64)>>);

/// A text in a type, and how wide it may get, as the bits of that number.
type Asked = (Font, u64, String);

impl Fitter {
    pub fn fit(&self, font: Font, text: &str, most: f64) -> (String, f64) {
        let key = (font, most.to_bits(), text.to_owned());
        if let Some(known) = self.0.borrow().get(&key) {
            return known.clone();
        }
        let width = ruler(style(font));
        let mut letters: Vec<char> = text.chars().collect();
        let mut short = text.to_owned();
        while letters.len() > 1 && width(&short) > most {
            letters.truncate(letters.len() - (letters.len() / 12).max(1));
            short = format!("{}…", letters.iter().collect::<String>().trim_end());
        }
        let own = width(&short);
        self.0.borrow_mut().insert(key, (short.clone(), own));
        (short, own)
    }
}

/// Room around the drawing for rings and thick lines.
const AROUND: f64 = 16.0;

impl Connections {
    /// Everything on the board, for a view that begins at zero.
    pub(super) fn scene(&self, t: &Theme) -> El {
        let base = el().absolute(0.0, 0.0).size(1.0, 1.0).a11y_hidden().inert();
        let Some(field) = &self.field else { return base };
        let (dots, lettering, k) = (field.dots(), self.lettering(), self.base.port.view().k);
        let back = 1.0 - 0.78 * self.dim as f32;
        let over = self.lit.as_ref().map(|lit| &lit.note[..]);
        let touching = |line: &Line, note: Option<&str>| {
            note.is_some_and(|note| dots[line.source].note.id == note || dots[line.target].note.id == note)
        };
        let alpha = |line: &Line| {
            stroke(line.edge.kind).opacity * if over.is_some() && !touching(line, over) { back } else { 1.0 }
        };
        let near = |dot: &Dot| self.lit.as_ref().is_none_or(|lit| lit.near.contains(&dot.note.id));
        let shown = |dot: &Dot| if near(dot) { 1.0 } else { back };
        let place = |dot: &Dot| Point::new(dot.at.x * k, dot.at.y * k);
        let radius = |dot: &Dot| dot.radius * dot_scale(k);

        let circles = dots.iter().map(|dot| Rect::at(place(dot), Size::default()).grown(radius(dot)));
        let bounds = lettering.ways.iter().map(|(_, route)| route.bounds()).chain(circles);
        let bounds = Rect::around(bounds).unwrap_or_default().grown(AROUND);
        let by = Point::new(-bounds.x, -bounds.y);
        let mut shape = Shape::new();
        for (number, route) in &lettering.ways {
            let line = &field.lines[*number];
            let picked = touching(line, self.selected.as_deref());
            let ink = if picked { t.accent } else { line_ink(t, line.edge.kind) }.alpha(alpha(line));
            shape = stroke(line.edge.kind).draw(shape, &route.path(by), ink);
            if line.edge.kind == EdgeKind::Relation {
                shape = route.tip(shape, by, 8.0, ink);
            }
        }
        for dot in &dots {
            let selected = self.selected.as_ref() == Some(&dot.note.id);
            let ring = selected.then_some(if self.focused { t.accent } else { t.ink_3 });
            shape = circle(shape, t, dot, place(dot).plus(by), radius(dot), ring, shown(dot));
        }

        let icons = dots.iter().filter(|dot| radius(dot) >= 6.0).filter_map(|dot| {
            let side = radius(dot) * 1.2;
            let icon = glyph(board_icon(&dot.note)?, side as f32, t.ink_2).opacity(shown(dot));
            Some(lies(icon, Rect::around_middle(place(dot), Size::new(side, side))))
        });
        let names = lettering.names.iter().map(|name| {
            let dot = &dots[name.of];
            let id = Some(&dot.note.id[..]);
            let strong = dot.note.depth == 0 || id == over || id == self.selected.as_deref();
            let font = if dot.note.depth == 0 { Font::Middle } else { Font::Name };
            written(t, name, font, if strong { t.ink } else { t.ink_2 }).opacity(shown(dot))
        });
        let labels = lettering.labels.iter().map(|label| {
            let one = written(t, label, Font::Label, t.ink_2).opacity(alpha(&field.lines[label.of]));
            one.rotate(label.at.angle as f32)
        });
        base.child(lies(canvas(shape), bounds)).children(icons).children(names).children(labels)
    }
}

fn circle(shape: Shape, t: &Theme, dot: &Dot, at: Point, radius: f64, around: Option<Color>, alpha: f32) -> Shape {
    let round = |shape: Shape, r: f64, width: f32, color: Color| {
        let path = Path::arc(at.f32(), r as f32, 0.0, std::f32::consts::TAU).close();
        shape.stroke_path_styled(&path, width, &StrokeStyle::new(), color.alpha(alpha))
    };
    let middle = dot.note.depth == 0;
    let cloth = dot.note.color.as_deref().map(|cloth| Cloth::read(Some(cloth)).mark(t.dark));
    let ground = if middle { t.tint } else { t.well };
    let ink = cloth.unwrap_or(if middle { t.accent } else { t.ink_3 });
    let box_ = Rect::at(at, Size::default()).grown(radius).f32();
    let shape = shape.rounded_rect(box_, radius as f32, ground.alpha(alpha));
    let shape = round(shape, radius, if cloth.is_some() { 2.5 } else { 1.25 }, ink);
    match around {
        Some(color) => round(shape, radius + 4.0, 2.0, color),
        None => shape,
    }
}

/// A text on top of lines: the page shows around its letters.
fn written(t: &Theme, one: &Written, font: Font, color: Color) -> El {
    let style = style(font);
    let size = Size::new(one.width.ceil() + 2.0, f64::from(style.line_height));
    let words = text(one.text.clone()).font(style).color(color).nowrap().align(Align::Center);
    lies(words.text_stroke(2.0, t.page), Rect::around_middle(one.at.at, size))
}
