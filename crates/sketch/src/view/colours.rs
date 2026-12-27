//! Choosing colours: some of them in the panel, all of them in a sheet beside it.

use std::collections::HashMap;

use huangnotes_base::fonts::{NORMAL, T1, T2, ui as style};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{self, On, R1, R2, floating};
use huangnotes_base::{Id, Window};
use rune::{Align, El, Key, KeyEvent, Side, TextEdit, Tx, col, el, text};

use super::bar::aside;
use super::{Does, Open, act, key};
use crate::colour::{self, Rgba};
use crate::element::{Colour, Element, TRANSPARENT};
use crate::frames::FrameChange;
use crate::math::Point;
use crate::palette::{self, BACKGROUNDS, CANVAS, SHADES, STROKES};
use crate::pictures::State;
use crate::state::{Sketch, frame_line};
use crate::style::{Change, Common, has_background, has_stroke};
use crate::tool::Tool;

/// What gets the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For {
    Stroke,
    Background,
    Canvas,
}

impl For {
    fn name(self) -> &'static str {
        match self {
            Self::Stroke => "stroke",
            Self::Background => "background",
            Self::Canvas => "canvas",
        }
    }

    fn picks(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Stroke => &STROKES,
            Self::Background => &BACKGROUNDS,
            Self::Canvas => &CANVAS,
        }
    }

    /// The shade that a colour is chosen with first.
    fn shade(self) -> usize {
        if self == Self::Stroke { 4 } else { 1 }
    }
}

impl Sketch {
    /// The colour that is there now. Several elements can have different ones.
    fn colour_now(&self, what: For) -> Common<Colour> {
        match what {
            For::Canvas => Common::Same(self.background.clone()),
            For::Stroke if self.about_frames() => Common::Same(frame_line(self, &self.chosen()).colour),
            For::Stroke => self.common(
                |one| (has_stroke(one) || one.is_frame()).then(|| one.stroke.clone()),
                self.style.stroke.clone(),
            ),
            For::Background => {
                self.common(|one| has_background(one).then(|| one.background.clone()), self.style.background.clone())
            }
        }
    }

    pub(crate) fn set_colour(&mut self, what: For, colour: &str) {
        match what {
            For::Canvas => self.set_background(colour),
            For::Background => self.restyle(&Change::Background(colour.into())),
            For::Stroke if self.about_frames() => {
                self.change_frames(&FrameChange { colour: Some(colour.into()), ..FrameChange::default() });
                self.settle();
            }
            For::Stroke => self.restyle(&Change::Stroke(colour.into())),
        }
    }

    /// Whether there is anything that such a colour could be for.
    fn takes_colour(&self, what: For) -> bool {
        match what {
            For::Canvas => true,
            _ if !self.targets().is_empty() => self
                .targets()
                .iter()
                .any(|one| if what == For::Stroke { has_stroke(one) || one.is_frame() } else { has_background(one) }),
            For::Stroke => self.tool.draws() && self.tool != Tool::Image,
            For::Background => {
                matches!(self.tool, Tool::Rectangle | Tool::Diamond | Tool::Ellipse | Tool::Line | Tool::Freedraw)
            }
        }
    }

    pub(super) fn open_colours(&mut self, id: Id<Self>, what: For, tx: &mut Tx) {
        if !self.takes_colour(what) {
            return;
        }
        let now = self.colour_now(what).same().unwrap_or_else(|| TRANSPARENT.into());
        self.ui.words = TextEdit::new(now.trim_start_matches('#'));
        self.ui.open = Some(Open::Colours(what));
        tx.focus_when_shown(key(id, "palette"), true);
    }

    /// Colours in this sketch that aren't in the palette, the most used ones first.
    fn own_colours(&self, what: For) -> Vec<Colour> {
        let mut counts: HashMap<Colour, usize> = HashMap::new();
        for one in self.scene.live() {
            let used = if what == For::Background { &one.background } else { &one.stroke };
            let known = palette::find(used).is_some() || ["transparent", "#ffffff", "#1e1e1e"].contains(&&**used);
            if !known && what != For::Canvas {
                *counts.entry(used.clone()).or_default() += 1;
            }
        }
        let mut all: Vec<(Colour, usize)> = counts.into_iter().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        all.into_iter().map(|(colour, _)| colour).take(5).collect()
    }
}

/// A square in a colour. One without a colour is crossed out.
fn patch(t: &Theme, colour: &str, size: f32) -> El {
    let base = el().size(size, size).radius(R1).border(1.0, t.ink.alpha(0.16));
    if colour::parse(colour).is_none_or(|colour| colour.alpha() == 0.0) {
        return base.center().child(glyph("prohibit", size - 6.0, t.ink_3));
    }
    base.fill(colour::shown(colour, t.dark).color())
}

fn choice(t: &Theme, id: Id<Sketch>, what: For, name: &str, colour: &str, chosen: bool) -> El {
    let base = el()
        .role("radio")
        .label(name.to_owned())
        .help(name.to_owned())
        .checked(chosen)
        .focusable(true)
        .press_on_return();
    let base = base.padding(2.0).radius(R1 + 2.0).border(1.5, if chosen { t.ink_2 } else { rune::Color::TRANSPARENT });
    let own: Colour = colour.into();
    base.child(patch(t, colour, 22.0)).does(id, move |sketch, _, _| {
        sketch.set_colour(what, &own);
        sketch.ui.words = TextEdit::new(own.trim_start_matches('#'));
    })
}

/// The colours in the panel, and at the end the one that is there now.
pub fn row(id: Id<Sketch>, sketch: &Sketch, what: For, w: &Window) -> El {
    let t = &w.theme;
    let now = sketch.colour_now(what).same();
    let is = |colour: &str| now.as_deref().is_some_and(|now| now.eq_ignore_ascii_case(colour));
    let picks = what.picks().iter().map(|(name, colour)| {
        aside(choice(t, id, what, name, colour, is(colour))).key(key(id, &format!("{}-{colour}", what.name())))
    });
    let own = key(id, &format!("{}-colour", what.name()));
    let label = now.as_deref().map_or("Several colours".to_owned(), named);
    let open = sketch.ui.open == Some(Open::Colours(what));
    let all =
        el().key(own).role("button").label(format!("{label}. Other colours")).help("Other colours").expanded(open);
    let mark = match &now {
        Some(now) => patch(t, now, 24.0),
        None => el().size(24.0, 24.0).center().radius(R1).border(1.0, t.line_strong).child(glyph(
            "dots-three",
            14.0,
            t.ink_2,
        )),
    };
    let all = aside(all.focusable(true).press_on_return()).padding(2.0).radius(R2).hover_fill(t.well).child(mark);
    let all = all.on_press(move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, tx| {
            if sketch.ui.open == Some(Open::Colours(what)) { sketch.close() } else { sketch.open_colours(id, what, tx) }
        });
    });
    let picks = rune::row().role("radiogroup").label(format!("Colour, {}", what.name())).focus_group().children(picks);
    rune::row()
        .w_full()
        .items_center()
        .justify_between()
        .child(picks)
        .child(el().size(1.0, 18.0).fill(t.line))
        .child(all)
}

/// What a colour is called.
fn named(colour: &str) -> String {
    match (palette::find(colour), colour) {
        (Some((shades, at)), _) => format!("{} {}", shades.name, at + 1),
        (_, "transparent") => "None".into(),
        (_, "#ffffff") => "White".into(),
        (_, "#1e1e1e") => "Black".into(),
        _ => colour.into(),
    }
}

/// All colours, beside the button that opened them.
pub fn all(id: Id<Sketch>, sketch: &Sketch, what: For, w: &Window) -> El {
    let t = &w.theme;
    let now = sketch.colour_now(what).same();
    let is = |colour: &str| now.as_deref().is_some_and(|now| now.eq_ignore_ascii_case(colour));
    let heading =
        |words: &'static str| text(words).key(format!("{words}-title")).font(style(T1, NORMAL)).color(t.ink_3);
    let found = now.as_deref().and_then(palette::find);
    let shade = found.map_or(what.shade(), |(_, shade)| shade);
    let none = if what == For::Canvas { "The page" } else { "None" };
    let plain = [(none, "transparent"), ("White", "#ffffff"), ("Black", "#1e1e1e")];
    let mut grid = plain.map(|(name, colour)| choice(t, id, what, name, colour, is(colour)).key(name)).to_vec();
    for one in &SHADES {
        let chosen = found.is_some_and(|(shades, _)| shades.name == one.name);
        grid.push(choice(t, id, what, one.name, one.all[shade], chosen).key(one.name));
    }
    let grid =
        rune::row().role("radiogroup").label("Colours").focus_group().w(158.0).flex_wrap().gap(3.0).children(grid);
    let grid = grid.key(key(id, "palette"));
    let mut sheet = col().gap(7.0).padding(12.0).child(heading("Colours")).child(grid);
    if let Some((shades, _)) = found {
        let row = shades.all.iter().enumerate();
        let row = row.map(|(at, colour)| {
            choice(t, id, what, &format!("Shade {}", at + 1), colour, is(colour)).key(format!("shade-{at}"))
        });
        let row = rune::row().key("shades").role("radiogroup").label("Shades").focus_group().gap(3.0).children(row);
        sheet = sheet.child(heading("Shades")).child(row);
    }
    let own = sketch.own_colours(what);
    if !own.is_empty() {
        let row = own.iter().map(|colour| choice(t, id, what, colour, colour, is(colour)).key(format!("own-{colour}")));
        let row = rune::row()
            .key("used")
            .role("radiogroup")
            .label("Used in this sketch")
            .focus_group()
            .gap(3.0)
            .children(row);
        sheet = sheet.child(heading("Used in this sketch")).child(row);
    }
    sheet = sheet.child(heading("Number")).child(number(id, sketch, what, t));
    let anchor = if what == For::Canvas { key(id, "menu") } else { key(id, &format!("{}-colour", what.name())) };
    let sheet = floating(t, sheet.key(key(id, "colours")).role("dialog").label("Colours"));
    let close = move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, _| sketch.close());
        tx.focus(key(id, "canvas"), false);
    };
    sheet.modal_tx(false, close).on_escape(close).anchored_fit(anchor, Side::Right, Align::Start, 14.0)
}

/// The number of a colour, to be typed, and taking one from the canvas.
fn number(id: Id<Sketch>, sketch: &Sketch, what: For, t: &Theme) -> El {
    let field =
        ui::bare_field(t, &sketch.ui.words, "1971c2").key(key(id, "colour-number")).label("Number of the colour");
    let field = field.h(28.0).on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.ui.words));
    let field = field.on_input_change(move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, _| {
            if let Some(colour) = written(&sketch.ui.words.text) {
                sketch.set_colour(what, &colour);
            }
        });
    });
    let field = field.on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
        let done = event.key == Key::Enter;
        if done {
            act(id, w, tx, |sketch, _, _| sketch.close());
            tx.focus(key(id, "canvas"), false);
        }
        done
    });
    let sign = text("#").font(style(T2, NORMAL)).color(t.ink_3);
    let field =
        row_of(vec![sign, field.grow(1.0).shrink()]).grow(1.0).px(8.0).gap(3.0).radius(R2).border(1.0, t.line_strong);
    let picking = sketch.ui.picking == Some(what);
    let take = ui::icon_button(t, On::Page, "eyedropper", "Take one from the canvas", 17.0, picking);
    let take = take.key(key(id, "take-colour")).does(id, move |sketch, _, _| {
        sketch.close();
        sketch.ui.picking = Some(what);
    });
    let take = if what == For::Canvas { None } else { Some(take) };
    row_of(vec![field]).w(158.0).gap(4.0).children(take)
}

fn row_of(all: Vec<El>) -> El {
    rune::row().items_center().children(all)
}

/// What was typed as a colour, if it is one.
fn written(words: &str) -> Option<String> {
    let words = words.trim();
    let digits = words.trim_start_matches('#');
    let hex = matches!(digits.len(), 3 | 4 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit());
    if hex {
        return Some(format!("#{}", digits.to_ascii_lowercase()));
    }
    colour::parse(words).map(|_| words.to_ascii_lowercase())
}

impl Sketch {
    /// The colour of what is drawn at a place: a line, or what is between lines.
    pub(super) fn colour_at(&self, p: Point, dark: bool) -> Colour {
        let mut all = self.all_at(p, crate::select::Among { labels: true, locked: true });
        all.reverse();
        let seen = |colour: &Colour| colour::parse(colour).is_some_and(|colour| colour.alpha() > 0.0);
        for one in &all {
            if let Some(colour) = self.colour_in_picture(one, p, dark) {
                return colour;
            }
            if !one.is_image()
                && !one.is_frame()
                && self.scene.is_on_line(one, p, 3.0 / self.eye.zoom)
                && seen(&one.stroke)
            {
                return one.stroke.clone();
            }
            if seen(&one.background) && !one.is_text() {
                return one.background.clone();
            }
        }
        self.background.clone()
    }

    /// What a picture shows at a place, unless one can see through it there.
    fn colour_in_picture(&self, one: &Element, p: Point, dark: bool) -> Option<Colour> {
        let image = one.image()?;
        let State::Here(picture) = self.pictures.state(image.file.as_ref()) else { return None };
        let around = one.frame_box();
        let p = p.turned(around.center(), -one.angle);
        let part = |at: f64, size: f64, scale: f64| if scale < 0.0 { 1.0 - at / size } else { at / size };
        let mut x = part(p.x - around.x1, around.width(), image.scale.0);
        let mut y = part(p.y - around.y1, around.height(), image.scale.1);
        if let Some(crop) = image.crop {
            x = (crop.x + x * crop.width) / crop.natural_width;
            y = (crop.y + y * crop.height) / crop.natural_height;
        }
        let pixel = |width: u32, height: u32, bytes: &[u8]| {
            let at = |part: f64, size: u32| (part * f64::from(size)).clamp(0.0, f64::from(size.max(1) - 1)) as usize;
            let start = (at(y, height) * width as usize + at(x, width)) * 4;
            bytes.get(start..start + 4).and_then(|pixel| <[u8; 4]>::try_from(pixel).ok())
        };
        // Its own pixels, as long as one can't see through them. Others have to be worked out.
        let plain = picture.with_mip(0, pixel).flatten().filter(|[.., alpha]| *alpha == 255);
        let [r, g, b, alpha] =
            plain.or_else(|| picture.to_rgba().and_then(|(width, height, bytes)| pixel(width, height, &bytes)))?;
        if alpha < 128 {
            return None;
        }
        let mut colour = Rgba([r, g, b, 255].map(|part| f32::from(part) / 255.0));
        let mime = image.file.as_ref().and_then(|file| Some(&self.pictures.0.get(file)?.mime));
        // In the dark, all but drawings keep their colours, and those of elements change.
        if dark && !mime.is_some_and(|mime| mime.contains("svg")) {
            colour = colour.before_dark();
        }
        Some(colour.hex().into())
    }
}

/// The colour that a press would take, small beside the pointer.
pub fn under_pointer(sketch: &Sketch, w: &Window) -> Option<El> {
    sketch.ui.picking?;
    let at = sketch.ui.at?;
    let colour = sketch.colour_at(sketch.eye.to_sketch(at), w.theme.dark);
    let place = el().key("taken").absolute(at.x as f32 + 14.0, at.y as f32 + 14.0).inert();
    Some(place.padding(2.0).radius(R1 + 2.0).fill(w.theme.page).child(patch(&w.theme, &colour, 22.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_colour_is_understood() {
        assert_eq!(written("1971C2"), Some("#1971c2".into()));
        assert_eq!(written(" #abc "), Some("#abc".into()));
        assert_eq!(written("teal"), Some("teal".into()));
        for words in ["", "#12", "19 71", "quay"] {
            assert_eq!(written(words), None, "{words}");
        }
        assert_eq!(
            (named("#1971c2"), named("transparent"), named("#123456")),
            ("Blue 5".into(), "None".into(), "#123456".into())
        );
    }
}
