//! How texts are set, as fields: for one note, or for all that don't say otherwise.

use huangnotes_base::face::{FACES, Face};
use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::look::{LEADING, Look, MEASURE, Measure, OwnLook, Paragraphs, SIZE};
use huangnotes_base::ui::slider::{Range, slider};
use huangnotes_base::ui::{On, R2, icon_button, quiet};
use huangnotes_base::{Id, Window, attempt};
use rune::{El, Tx, col, el, row, text};

use crate::state::session::{self, Session};
use crate::state::settings::{change, set_face, settings};
use crate::views::face_field;
use crate::views::parts::{name, select, toggle};

/// What the fields belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Note(Id<Session>),
    Defaults,
}

/// Changes of the defaults that are being tried out and not made yet.
#[derive(Default)]
pub struct Trying(Option<OwnLook>);

impl Target {
    pub fn look(self, w: &Window) -> Look {
        match self {
            Self::Note(id) => match w.get(id) {
                Some(session) => session.look(w),
                None => settings(w).look(false),
            },
            Self::Defaults => {
                let look = settings(w).look(false);
                w.the::<Trying>().0.iter().fold(look, Look::with)
            }
        }
    }

    /// What the note has chosen itself. Each can go back to what is usual.
    fn own(self, w: &Window) -> OwnLook {
        match self {
            Self::Note(id) => w.get(id).map(|session| session.meta.look()).unwrap_or_default(),
            Self::Defaults => OwnLook::default(),
        }
    }

    pub fn key(self, name: &str) -> String {
        match self {
            Self::Note(_) => format!("look-{name}"),
            Self::Defaults => format!("default-{name}"),
        }
    }
}

type Change = Box<dyn Fn(&mut OwnLook)>;

/// Shows a change that isn't made yet, or takes that back.
pub fn try_out(w: &mut Window, target: Target, change: Option<Change>) {
    let trying = change.map(|change| {
        let mut own = OwnLook::default();
        change(&mut own);
        own
    });
    match target {
        Target::Note(id) => {
            if let Some(session) = w.get_mut(id) {
                session.trying = trying;
            }
        }
        Target::Defaults => w.the_mut::<Trying>().0 = trying,
    }
}

pub fn set(w: &mut Window, target: Target, part: impl Fn(&mut OwnLook) + 'static) {
    match target {
        Target::Note(id) => session::set_look(w, id, &part),
        Target::Defaults => {
            let mut own = OwnLook::default();
            part(&mut own);
            if let Some(face) = own.face {
                attempt(set_face(face));
            }
            let OwnLook { size, leading, measure, justify, spelling, .. } = own;
            change(w, move |all| {
                all.size = size.unwrap_or(all.size);
                all.leading = leading.unwrap_or(all.leading);
                all.measure = measure.unwrap_or(all.measure);
                all.justify = justify.unwrap_or(all.justify);
                all.spelling = spelling.unwrap_or(all.spelling);
            });
        }
    }
    try_out(w, target, None);
}

/// A button that leads back to the default, where a note has something of its own.
fn back(w: &Window, target: Target, part: &str, what: &str, own: bool, clear: fn(&mut OwnLook)) -> Option<El> {
    own.then(|| {
        let label = format!("{what}: back to the default");
        let button = icon_button(&w.theme, On::Page, "arrow-counter-clockwise", &label, 14.0, false);
        let button = button.size(22.0, 22.0).key(target.key(&format!("{part}-back")));
        // Takes no height, so that nothing moves when it appears.
        el().h(0.0).items_center().child(button.on_press(move |w: &mut Window| set(w, target, clear)))
    })
}

/// A switch, with the way back to the default next to it.
fn beside(switch: El, back: Option<El>) -> El {
    let back = back.map(|back| el().pin(None, Some(17.0), Some(42.0), None).child(back));
    el().w_full().child(switch).children(back)
}

fn top(w: &Window, label: &str, back: Option<El>) -> El {
    row().gap(4.0).items_center().child(name(&w.theme, label)).children(back)
}

#[derive(Clone, Copy)]
enum Slide {
    Size,
    Leading,
    Measure,
}

struct Slider {
    slide: Slide,
    label: &'static str,
    range: Range,
    at: f32,
    text: String,
    back: Option<El>,
}

fn put(own: &mut OwnLook, slide: Slide, value: f32, most: f32) {
    match slide {
        Slide::Size => own.size = Some(value),
        Slide::Leading => own.leading = Some(value),
        Slide::Measure => {
            own.measure = Some(if value >= most { Measure::Full } else { Measure::Characters(value) });
        }
    }
}

fn range(w: &Window, target: Target, slider_: Slider, wide: bool) -> El {
    let t = &w.theme;
    let Slider { slide, label, range, at, text: words, back } = slider_;
    let part = match slide {
        Slide::Size => "size",
        Slide::Leading => "leading",
        Slide::Measure => "measure",
    };
    let control = slider(t, target.key(part), label, range, at, &words, move |w, value, meant, _| {
        if meant {
            set(w, target, move |own| put(own, slide, value, range.max));
        } else {
            try_out(w, target, Some(Box::new(move |own| put(own, slide, value, range.max))));
        }
    });
    let shown = text(words).font(numeral(T2, NORMAL)).color(t.ink_2);
    let top = top(w, label, back);
    // Beside the text there is less room, and the slider takes the whole width.
    if wide {
        let shown = row().w(92.0).justify_end().child(shown);
        row().w_full().gap(14.0).items_center().child(top.w(150.0)).child(control.grow(1.0)).child(shown)
    } else {
        let head = row().w_full().justify_between().items_center().child(top).child(shown);
        col().w_full().gap(5.0).child(head).child(control)
    }
}

/// A page in small, with the end of a paragraph on it.
fn drawing(w: &Window, look: &Look, page: f32) -> El {
    let t = &w.theme;
    let line = |share: f32| el().w_frac(share).h(3.0).radius(2.0).fill(t.line_strong);
    let lines = col().w_frac(look.text_width(page) / page).gap(5.0).child(line(1.0)).child(line(1.0)).child(line(0.62));
    row()
        .w_full()
        .h(42.0)
        .pt(11.0)
        .justify_center()
        .items_start()
        .radius(R2)
        .border(1.0, t.line)
        .a11y_hidden()
        .child(lines)
}

/// What a font of the user's own means for other devices.
fn about(face: &Face) -> Option<String> {
    let Face::Own(own) = face else { return None };
    let name = &own.name;
    Some(if own.files.is_empty() {
        let stand_in = FACES[if own.sans { 5 } else { 0 }].name;
        format!("{name} can't be copied, so it stays on this computer. Devices without it show {stand_in} instead.")
    } else {
        format!("{name} is stored with your notes and encrypted when they sync, so your other devices show it too.")
    })
}

pub struct Fields {
    pub target: Target,
    /// How wide the page is now, in pixels, and how wide the fields are.
    pub page: f32,
    pub width: f32,
    /// There is no text here to see the page width by, so it is drawn.
    pub drawing: bool,
    /// Another way to choose how paragraphs are told apart.
    pub paragraphs: Option<El>,
}

pub fn view(w: &Window, fields: Fields) -> El {
    let Fields { target, page, width, drawing: draws, paragraphs } = fields;
    let t = &w.theme;
    let (look, own) = (target.look(w), target.own(w));
    let wide = width > 420.0;
    // Where the slider for the width ends: a line can't have more characters here.
    let most = look.widest(page).max(MEASURE.0 + 1.0);
    let (at, text) = match look.measure {
        Measure::Full => (most, "Full".into()),
        Measure::Characters(n) => (n.min(most), format!("{} characters", n.round())),
    };
    let has = |part: &str, what: &str, own: bool, clear| back(w, target, part, what, own, clear);
    let size = Slider {
        slide: Slide::Size,
        label: "Size",
        range: Range { min: SIZE.0, max: SIZE.1, step: 1.0 },
        at: look.size,
        text: format!("{}", (look.size * 100.0).round() / 100.0),
        back: has("size", "Size", own.size.is_some(), |own| own.size = None),
    };
    let leading = Slider {
        slide: Slide::Leading,
        label: "Space between lines",
        range: Range { min: LEADING.0, max: LEADING.1, step: 0.05 },
        at: look.leading,
        text: format!("{:.2}", look.leading),
        back: has("leading", "Space between lines", own.leading.is_some(), |own| own.leading = None),
    };
    let measure = Slider {
        slide: Slide::Measure,
        label: "Page width",
        range: Range { min: MEASURE.0, max: most, step: 1.0 },
        at,
        text,
        back: has("measure", "Page width", own.measure.is_some(), |own| own.measure = None),
    };
    let face = col()
        .w_full()
        .gap(5.0)
        .child(top(w, "Typeface", has("face", "Typeface", own.face.is_some(), |own| own.face = None)))
        .child(face_field::view(w, target))
        .children(about(&look.face).map(|words| quiet(t, &words).pt(2.0)));
    let paragraphs = paragraphs.unwrap_or_else(|| {
        let all = [(Paragraphs::Space, "Space between them"), (Paragraphs::Indent, "First line indented")];
        let all = all.map(|(value, words)| (value, words.to_owned()));
        let choice = select(t, target.key("paragraphs"), "Paragraphs", all, &look.paragraphs, move |w, value, _| {
            set(w, target, move |own| own.paragraphs = Some(value));
        });
        let back = has("paragraphs", "Paragraphs", own.paragraphs.is_some(), |own| own.paragraphs = None);
        col().w_full().gap(5.0).child(top(w, "Paragraphs", back)).child(choice)
    });
    let (justify, spelling) = (look.justify, look.spelling);
    let edge = toggle(t, justify, "Straight right edge", None).key(target.key("justify"));
    let edge = edge.on_press(move |w: &mut Window, _: &mut Tx| set(w, target, move |own| own.justify = Some(!justify)));
    let edge = beside(edge, has("justify", "Right edge", own.justify.is_some(), |own| own.justify = None));
    // The page of the settings has it among what happens while typing.
    let words = matches!(target, Target::Note(_)).then(|| {
        let words = toggle(t, spelling, "Check spelling", None).key(target.key("spelling"));
        let turn = move |w: &mut Window, _: &mut Tx| set(w, target, move |own| own.spelling = Some(!spelling));
        let back = has("spelling", "Spelling", own.spelling.is_some(), |own| own.spelling = None);
        beside(words.on_press(turn), back)
    });
    let page = draws.then(|| drawing(w, &look, page));
    col()
        .w_full()
        .gap(16.0)
        .child(face)
        .child(range(w, target, size, wide))
        .child(range(w, target, leading, wide))
        .child(col().w_full().gap(9.0).child(range(w, target, measure, wide)).children(page))
        .child(paragraphs)
        .child(edge)
        .children(words)
}

/// The words of an explanation below fields.
pub fn note(w: &Window, words: &str) -> El {
    text(words.to_owned()).font(ui(T2, NORMAL)).color(w.theme.ink_3).wrap()
}
