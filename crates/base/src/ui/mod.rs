//! The small controls. Each function makes an element that lacks only its key and
//! what happens when it is pressed: `button(t, Plain, "Undo").key("undo").on_press(..)`.

pub mod ask;
pub mod bars;
pub mod choices;
pub mod dialog;
pub mod keys;
pub mod menu;
pub mod slider;
pub mod toast;

use rune::{
    Color, El, HelpKey, HelpLook, Icon, PointerEvent, Shadow, Side, TextEdit, Tx, col, el, icon, row, text, text_input,
};

use crate::Window;
use crate::fonts::{self, FIRM, NORMAL, T1, T2, T3, ui};
use crate::icons::glyph;
use crate::theme::Theme;
use crate::types::Status;

/// What is inside something round is less round than it.
pub const R1: f32 = 4.0;
pub const R2: f32 = 6.0;
pub const R3: f32 = 10.0;
/// Height of the strip at the top with the tabs and the window's buttons.
pub const STRIP: f32 = 42.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Make {
    Plain,
    /// The one that is meant to be pressed.
    Solid,
    Danger,
}
pub use Make::{Danger, Plain, Solid};

pub fn button(t: &Theme, make: Make, label: &str) -> El {
    icon_text_button(t, make, None, label)
}

pub fn icon_text_button(t: &Theme, make: Make, icon: Option<&str>, label: &str) -> El {
    let (ground, over, press, ink, edge) = match make {
        Plain => (t.page, t.panel, t.well, t.ink, t.line_strong),
        Solid => (t.solid, t.solid_over, t.solid_over, t.solid_ink, Color::TRANSPARENT),
        Danger => (t.page, t.bad_tint, t.bad_tint, t.bad, t.bad),
    };
    let base = row()
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .h(34.0)
        .px(14.0)
        .gap(7.0)
        .center()
        .radius(R2)
        .fill(ground)
        .border(1.0, edge)
        .hover_fill(over)
        .press_fill(press);
    base.children(icon.map(|name| glyph(name, 17.0, ink)))
        .child(text(label.to_owned()).font(ui(T3, FIRM)).color(ink).a11y_hidden())
}

/// For something that can't be done now.
pub fn off(control: El, off: bool) -> El {
    if off { control.disabled(true).opacity(0.45) } else { control }
}

/// Where a square button is: on the page, or on the frame around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Page,
    Frame,
}

/// A square button with a sign. Its name shows when the pointer rests on it.
pub fn icon_button(t: &Theme, on: On, name: &str, label: &str, size: f32, pressed: bool) -> El {
    let (ground, ink) = match (pressed, on) {
        (true, On::Page) => (t.tint, t.accent),
        (true, On::Frame) => (t.label, t.ink),
        _ => (Color::TRANSPARENT, t.ink_2),
    };
    let over = if on == On::Page { t.well } else { t.side_over };
    let base = el()
        .role("button")
        .label(label)
        .help(label.to_owned())
        .focusable(true)
        .press_on_return()
        .size(30.0, 30.0)
        .center()
        .radius(R2)
        .fill(ground);
    let base = if pressed { base.checked(true) } else { base.hover_fill(over) };
    base.child(glyph(name, size, ink))
}

/// With the keys that do the same, in its tooltip.
pub fn with_keys(control: El, shortcut: Option<&str>) -> El {
    match shortcut {
        Some(shortcut) => control.help_keys([HelpKey::text(keys::write(shortcut))]),
        None => control,
    }
}

/// How tooltips look in the whole window.
pub fn help_look(t: &Theme) -> HelpLook {
    HelpLook::system(t.dark)
        .fill(t.ink)
        .ink(t.page)
        .ring(0.0, t.ink)
        .radius(R2)
        .padding(9.0, 5.0)
        .font(ui(T2, NORMAL))
        .keycaps(Color::TRANSPARENT, t.page.alpha(0.72), ui(T2, NORMAL), false)
        .side(Side::Bottom)
}

/// A switch with its name, and what it means below that.
pub fn toggle(t: &Theme, on: bool, label: &str, help: Option<&str>) -> El {
    let knob = el()
        .key("knob")
        .size(14.0, 14.0)
        .radius(7.0)
        .fill(t.page)
        .absolute(if on { 17.0 } else { 3.0 }, 3.0)
        .motion(CALM);
    let track = el().size(34.0, 20.0).radius(10.0).fill(if on { t.accent } else { t.line_strong }).child(knob);
    let mut words =
        col().grow(1.0).shrink().gap(2.0).child(text(label.to_owned()).font(ui(T3, NORMAL)).color(t.ink).wrap());
    if let Some(help) = help {
        words = words.child(quiet(t, help));
    }
    let base = row().role("switch").label(label).checked(on).focusable(true).press_on_return();
    base.w_full().min_h(34.0).gap(16.0).items_center().child(words).child(track)
}

/// Small grey words that explain something.
pub fn quiet(t: &Theme, words: &str) -> El {
    text(words.to_owned()).font(ui(T2, NORMAL)).color(t.ink_3).wrap()
}

pub fn words(t: &Theme, words: &str) -> El {
    text(words.to_owned()).font(ui(T3, NORMAL)).color(t.ink).wrap()
}

pub fn heading(t: &Theme, words: &str, size: f32) -> El {
    text(words.to_owned()).role("heading").font(fonts::heading(size)).color(t.ink).wrap()
}

/// A line of text to fill in, bound to its state by `on_edit` or `on_edit_opt`.
pub fn field(t: &Theme, edit: &TextEdit, placeholder: &str) -> El {
    bare_field(t, edit, placeholder)
        .h(34.0)
        .px(10.0)
        .radius(R2)
        .fill(t.page)
        .border(1.0, t.line_strong)
        .focus_ring(2.0, -1.0, t.accent)
        .focus_ring_always()
}

/// The same without a box around it.
pub fn bare_field(t: &Theme, edit: &TextEdit, placeholder: &str) -> El {
    text_input(edit, ui(T3, NORMAL))
        .single_line()
        .placeholder(placeholder.to_owned(), t.ink_3)
        .color(t.ink)
        .caret(t.accent, t.selection())
        .align_y(rune::Align::Center)
        .w_full()
        .no_focus_ring()
}

/// Several lines, as high as what is in them.
pub fn area(t: &Theme, edit: &TextEdit, placeholder: &str, lines: f32) -> El {
    text_input(edit, ui(T3, NORMAL))
        .placeholder(placeholder.to_owned(), t.ink_3)
        .return_inserts_newline(true)
        .color(t.ink)
        .caret(t.accent, t.selection())
        .w_full()
        .min_h(lines * T3 * 1.45 + 14.0)
        .px(10.0)
        .py(7.0)
        .radius(R2)
        .fill(t.page)
        .border(1.0, t.line_strong)
        .focus_ring(2.0, -1.0, t.accent)
        .focus_ring_always()
}

/// A control with its name above it, and help or what is wrong below.
pub fn labelled(t: &Theme, name: &str, control: El, help: Option<&str>, error: Option<&str>) -> El {
    let mut all = col().w_full().gap(5.0).child(text(name.to_owned()).font(ui(T2, FIRM)).color(t.ink)).child(control);
    if let Some(error) = error {
        all = all.child(text(error.to_owned()).role("alert").font(ui(T2, NORMAL)).color(t.bad).wrap());
    } else if let Some(help) = help {
        all = all.child(quiet(t, help));
    }
    all
}

/// A line across.
pub fn line(t: &Theme) -> El {
    el().w_full().h(1.0).fill(t.line)
}

/// What floats above the page.
pub fn floating(t: &Theme, content: El) -> El {
    t.shadow().into_iter().fold(content.radius(R3).fill(t.page).border(1.0, t.line), El::box_shadow)
}

/// Marks a line of a list for a pointer that moves onto it. One that only rests where a list
/// appears, or where its lines change while somebody types, means nothing.
pub fn pointed<S: 'static>(line: El, is_marked: bool, mark: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    line.on_pointer_move_local(
        move |s: &mut S, _: PointerEvent, tx: &mut Tx| {
            if is_marked { tx.live_only() } else { mark(s, tx) }
        },
    )
}

pub fn shadows(t: &Theme, content: El) -> El {
    t.shadow().into_iter().fold(content, |content, shadow: Shadow| content.box_shadow(shadow))
}

/// The circle fills as a chapter ripens, so it reads without colour.
pub fn status_mark(status: Option<Status>, size: f32, color: Color) -> El {
    macro_rules! mark {
        ($name:literal, $body:literal) => {{
            static MARK: Icon = Icon { name: $name, view: 12.0, body: $body };
            &MARK
        }};
    }
    let mark = match status {
        Some(Status::Final) => mark!(
            "status-final",
            r#"<path fill="currentColor" fill-rule="evenodd" d="M6 .5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM5.3 8.9 3.1 6.7l1-1 1.2 1.2 2.7-3 1 .95z"/>"#
        ),
        Some(Status::Revised) => mark!(
            "status-revised",
            r#"<circle cx="6" cy="6" r="4.9" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="6" cy="6" r="3.1" fill="currentColor"/>"#
        ),
        Some(Status::Draft) => mark!(
            "status-draft",
            r#"<circle cx="6" cy="6" r="4.9" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6 1.1a4.9 4.9 0 0 1 0 9.8z" fill="currentColor"/>"#
        ),
        Some(Status::Idea) => mark!(
            "status-idea",
            r#"<circle cx="6" cy="6" r="4.9" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray="1.7 1.38"/>"#
        ),
        None => mark!(
            "status-none",
            r#"<circle cx="6" cy="6" r="4.9" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        ),
    };
    icon(mark, size).color(color).label(Status::label(status))
}

/// Several colours, one of which is chosen.
pub fn swatch(t: &Theme, label: &str, ground: Color, ink: Color, round: bool, chosen: bool) -> El {
    let base = el().role("radio").label(label).help(label.to_owned()).checked(chosen).focusable(true).press_on_return();
    let base = base.size(28.0, 28.0).center().radius(if round { 14.0 } else { R1 }).fill(ground);
    let base = base.children(chosen.then(|| glyph("check", 15.0, ink)));
    el().padding(3.5)
        .radius(if round { 18.0 } else { R1 + 3.0 })
        .border(1.5, if chosen { t.ink_2 } else { Color::TRANSPARENT })
        .child(base)
}

/// Several words, one of which is chosen.
pub fn segment(t: &Theme, label: &str, chosen: bool) -> El {
    let base = el().role("radio").label(label).checked(chosen).focusable(true).press_on_return();
    let base = base.h(28.0).px(12.0).center().radius(R1).fill(if chosen { t.label } else { Color::TRANSPARENT });
    let base = if chosen { base } else { base.hover_fill(t.side_over) };
    base.child(
        text(label.to_owned())
            .font(ui(T2, if chosen { FIRM } else { NORMAL }))
            .color(if chosen { t.ink } else { t.ink_2 })
            .a11y_hidden(),
    )
}

pub fn segments(t: &Theme, name: &str, all: impl IntoIterator<Item = El>) -> El {
    row().role("radiogroup").label(name).focus_group().padding(2.0).gap(2.0).radius(R2).fill(t.well).children(all)
}

/// A keyboard key.
pub fn key_cap(t: &Theme, name: &str) -> El {
    el().h(20.0)
        .min_w(20.0)
        .px(6.0)
        .center()
        .radius(R1)
        .border(1.0, t.line_strong)
        .child(text(name.to_owned()).font(ui(T1, NORMAL)).color(t.ink_2))
}

/// For a change of colour, and for a change of place.
pub const QUICK: rune::Spring = rune::Spring::new(0.14, 0.0);
pub const CALM: rune::Spring = rune::Spring::new(0.22, 0.0);

/// Where a part puts what has to lie above every page, such as a list to choose from:
/// `page.portal(ABOVE, list)`. In the page itself, its edges would cut it off.
pub const ABOVE: &str = "above-pages";

/// What lies above every page of the window.
pub fn overlays(w: &Window) -> Vec<El> {
    let t = &w.theme;
    let above = el().key(ABOVE).absolute(0.0, 0.0).overlay_target(ABOVE);
    [Some(above), menu::view(t, w), ask::view(t, w), toast::view(t, w)].into_iter().flatten().collect()
}
