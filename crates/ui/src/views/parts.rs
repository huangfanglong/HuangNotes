//! Small things that several views have in common.

use std::rc::Rc;

use huangnotes_base::Window;
use huangnotes_base::fonts::{FIRM, NORMAL, STRONG, T1, T2, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::types::{Crumb, Piece};
use huangnotes_base::ui::bars::scrolled;
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::ui::{self, On, QUICK, R1, R2};
use rune::tok::TextStyle;
use rune::{Color, El, HasPopup, Key, KeyEvent, Span, TextEdit, Tx, el, rich, row, text};

use crate::rowmenu;

/// A line of text to fill in. It shows where the caret is however that came there.
pub fn field(t: &Theme, edit: &TextEdit, placeholder: &str) -> El {
    ui::field(t, edit, placeholder).focus_ring_always()
}

/// The same for several lines.
pub fn area(t: &Theme, edit: &TextEdit, placeholder: &str, lines: f32) -> El {
    ui::area(t, edit, placeholder, lines).focus_ring_always()
}

/// A switch, whose knob glides where everything around it changes at once.
pub fn toggle(t: &Theme, on: bool, label: &str, help: Option<&str>) -> El {
    ui::toggle(t, on, label, help).animated_changes()
}

/// One of several colours. A ring is around the one that is chosen.
pub fn swatch(t: &Theme, label: &str, (ground, ink): (Color, Color), round: bool, chosen: bool) -> El {
    let radius = if round { 14.0 } else { R1 };
    let sign = chosen.then(|| glyph("check", 15.0, ink));
    el().role("radio")
        .label(label.to_owned())
        .help(label.to_owned())
        .checked(chosen)
        .focusable(true)
        .press_on_return()
        .padding(3.5)
        .radius(radius + 3.5)
        .border(1.5, if chosen { t.ink_2 } else { Color::TRANSPARENT })
        .child(el().size(28.0, 28.0).center().radius(radius).fill(ground).children(sign))
}

/// A page that scrolls if its content is higher than it.
pub fn scroller(t: &Theme, key: impl Into<String>, content: El) -> El {
    scrolled(t, key, content)
}

/// Content in the middle of a page, not wider than this.
pub fn middle(width: f32, content: El) -> El {
    row().w_full().justify_center().child(content.w_full().shrink().max_w(width))
}

/// What can be pressed and is drawn by its content alone.
pub fn pressable(label: impl Into<String>) -> El {
    row().role("button").label(label.into()).focusable(true).press_on_return().items_center()
}

/// A square button like `icon_button`, whose sign has a colour of its own.
pub fn tool(t: &Theme, on: On, icon: &str, label: &str, size: f32, ink: Color) -> El {
    let over = if on == On::Page { t.well } else { t.side_over };
    el().role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true)
        .press_on_return()
        .size(30.0, 30.0)
        .center()
        .radius(R2)
        .hover_fill(over)
        .child(glyph(icon, size, ink))
}

/// Words that lead somewhere.
pub fn link(t: &Theme, words: &str) -> El {
    let words = words.to_owned();
    let end = words.len();
    pressable(words.clone()).role("link").self_start().max_w_full().child(
        rich(words, vec![Span { underline: Some(t.accent), ..Span::new(0, end) }])
            .font(ui(T3, NORMAL))
            .color(t.accent)
            .truncate()
            .a11y_hidden(),
    )
}

/// Words that get a line below them when the pointer is on what they are in.
pub fn underlined(words: El, style: TextStyle, color: Color) -> [El; 1] {
    let below = ((style.line_height - style.size) / 2.0 - 1.0).max(0.0);
    let rule = el().pin(Some(0.0), None, Some(0.0), Some(below)).h(1.0).fill(color).group_opacity(0.0, 1.0);
    [el().shrink().min_w(0.0).hover_group().child(words.max_w_full().a11y_hidden()).child(rule)]
}

/// A title that is underlined under the pointer.
pub fn title_link(label: &str, style: TextStyle, color: Color) -> El {
    let words = text(label.to_owned()).font(style).color(color).truncate();
    pressable(label).max_w_full().children(underlined(words, style, color))
}

/// Words that aren't wider than this, with dots where something was left out.
pub fn fitting(words: &str, style: TextStyle, width: f32) -> String {
    let wide = |words: &str| rune::text::measure(words, &[], style, None).0;
    if wide(words) <= width {
        return words.to_owned();
    }
    let ends: Vec<usize> = words.char_indices().map(|(at, _)| at).collect();
    let short = |at: usize| format!("{}…", words[..ends[at]].trim_end());
    let fits = ends.partition_point(|end| wide(&format!("{}…", words[..*end].trim_end())) <= width);
    short(fits.saturating_sub(1))
}

/// How wide a text is that has this many characters in a line.
pub fn measure(characters: f32) -> f32 {
    /// A digit of the interface, at the size of its texts.
    const DIGIT: f32 = 8.03;
    characters * DIGIT
}

/// The heading of a group in a list or a panel.
pub fn group_heading(t: &Theme, words: &str) -> El {
    text(words.to_owned()).role("heading").font(ui(T2, STRONG)).color(t.ink_3)
}

/// The name above a control that isn't a field.
pub fn name(t: &Theme, words: &str) -> El {
    text(words.to_owned()).font(ui(T2, FIRM)).color(t.ink)
}

/// The titles on the way to a note.
pub fn way(path: &[Crumb]) -> String {
    path.iter().map(|crumb| rowmenu::name(&crumb.title, crumb.title.is_empty())).collect::<Vec<_>>().join(" / ")
}

/// Text in which the words that were looked for stand out.
pub fn pieces(all: &[Piece], style: TextStyle, color: Color, hit: impl Fn(Span) -> Span) -> El {
    let mut words = String::new();
    let mut spans = Vec::new();
    for piece in all {
        let from = words.len();
        words.push_str(&piece.text);
        if piece.hit {
            spans.push(hit(Span::new(from, words.len())));
        }
    }
    rich(words, spans).font(style).color(color).wrap()
}

/// One of several values, chosen from a menu.
pub fn select<T: Clone + PartialEq + 'static>(
    t: &Theme,
    key: impl Into<String>,
    label: &str,
    all: impl IntoIterator<Item = (T, String)>,
    now: &T,
    choose: impl Fn(&mut Window, T, &mut Tx) + 'static,
) -> El {
    let all: Rc<[(T, String)]> = all.into_iter().collect();
    let at = all.iter().position(|(value, _)| value == now);
    let shown = at.map_or(String::new(), |at| all[at].1.clone());
    let (key, choose) = (key.into(), Rc::new(choose));
    let field = row()
        .key(key.clone())
        .role("combobox")
        .label(label.to_owned())
        .a11y_value(shown.clone())
        .has_popup(HasPopup::Menu)
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(R2)
        .fill(t.page)
        .hover_fill(t.panel)
        .border(1.0, t.line_strong)
        .focus_border(t.accent)
        .child(text(shown).font(ui(T3, NORMAL)).color(t.ink).truncate().grow(1.0).a11y_hidden())
        .child(glyph("caret-down", 14.0, t.ink_2));
    let (listed, chosen) = (all.clone(), choose.clone());
    let field = field.on_press(move |w: &mut Window, tx: &mut Tx| {
        let entry = |(i, (value, words)): (usize, &(T, String))| {
            let (value, choose) = (value.clone(), chosen.clone());
            let item = Item::new(words.clone()).checked(Some(i) == at);
            Entry::from(item.run(move |w, tx| choose(w, value.clone(), tx)))
        };
        w.open_menu(At::Below(key.clone()), listed.iter().enumerate().map(entry).collect(), tx);
    });
    // The arrows change it without the menu, as they do in other programs.
    field.on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
        let now = at.unwrap_or(0);
        let next = match event.key {
            Key::Down => now + 1,
            Key::Up => now.wrapping_sub(1),
            _ => return false,
        };
        if let Some((value, _)) = all.get(next) {
            choose(w, value.clone(), tx);
        }
        true
    })
}

/// A box to tick.
pub fn checkbox(t: &Theme, label: &str, on: bool) -> El {
    let base = el().role("checkbox").label(label.to_owned()).checked(on).focusable(true).press_on_return();
    let base = base.size(15.0, 15.0).center().radius(3.0).motion(QUICK);
    if on {
        base.fill(t.accent).child(glyph("check", 11.0, t.page))
    } else {
        base.fill(t.page).border(1.0, t.line_strong).hover_border(t.ink_3)
    }
}

/// One of several choices with words beside it.
pub fn radio(t: &Theme, label: &str, on: bool) -> El {
    let dot = on.then(|| el().size(7.0, 7.0).radius(3.5).fill(t.page));
    let base = el().size(15.0, 15.0).center().radius(7.5).children(dot);
    let mark = if on { base.fill(t.accent) } else { base.fill(t.page).border(1.0, t.line_strong) };
    row()
        .role("radio")
        .label(label.to_owned())
        .checked(on)
        .focusable(true)
        .press_on_return()
        .items_start()
        .gap(10.0)
        .child(el().pt(3.0).child(mark))
}

/// The sign that something waits: what can't be pressed until it is done.
pub fn busy(control: El, busy: bool) -> El {
    ui::off(control.busy(busy), busy)
}

/// A line of names and values below each other.
pub fn fact(t: &Theme, name: &str, value: El, width: f32) -> El {
    row()
        .w_full()
        .gap(14.0)
        .items_start()
        .child(text(name.to_owned()).font(ui(T2, NORMAL)).color(t.ink_3).w(width))
        .child(value.grow(1.0).shrink())
}

/// Words for a list that has nothing in it.
pub fn small(t: &Theme, words: &str) -> El {
    text(words.to_owned()).font(ui(T1, NORMAL)).color(t.ink_3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::fonts;

    fn style() -> TextStyle {
        fonts::register();
        fonts::load("Archivo SemiBold");
        ui(T3, NORMAL)
    }

    #[test]
    fn a_character_is_as_wide_as_a_digit() {
        let digit = rune::text::measure("0", &[], style(), None).0;
        assert!((measure(1.0) - digit).abs() < 0.05, "{digit}");
    }

    #[test]
    fn words_are_cut_where_the_room_ends() {
        let style = style();
        assert_eq!(fitting("Salt", style, 200.0), "Salt");
        let short = fitting("What the river keeps in its bed", style, 100.0);
        assert!(short.ends_with('…') && rune::text::measure(&short, &[], style, None).0 <= 100.0, "{short}");
        assert!(short.starts_with("What the ri"), "{short}");
        assert_eq!(fitting("Long words", style, 1.0), "…");
    }
}
