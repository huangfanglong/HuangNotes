//! Rows of tools at the edge of a board. A press on one leaves the keyboard with the map.

use huangnotes_base::fonts::{NORMAL, T2, numeral};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{self, On, R2, R3};
use huangnotes_base::{Id, Window};
use rune::{El, Tx, el, row, text};

use super::part::{Board, act, fit};
use super::space::{LARGEST, SMALLEST};
use super::viewport::Viewport;

pub fn bar(t: &Theme, label: &str, tools: impl IntoIterator<Item = El>) -> El {
    let base = row().role("toolbar").label(label).items_center().gap(1.0).padding(3.0);
    base.radius(R3).border(1.0, t.line).fill(t.page).preserve_focus_on_press(true).children(tools)
}

/// A press on it leaves the keyboard where it is.
pub fn aside(button: El) -> El {
    button.keyboard_focus_only().preserve_focus_on_press(true)
}

pub fn divider(t: &Theme) -> El {
    el().size(1.0, 18.0).mx(4.0).fill(t.line)
}

/// A tool with a sign, and the keys that do the same.
pub fn tool(t: &Theme, key: &str, icon: &str, label: &str, shortcut: Option<&str>, pressed: bool) -> El {
    let base = ui::icon_button(t, On::Page, icon, label, 18.0, pressed).key(key.to_owned());
    aside(ui::with_keys(base, shortcut))
}

/// A button in a bar that says in words what it does.
pub fn word_button(t: &Theme, key: &str, icon: Option<&str>, words: &str) -> El {
    let base = row().key(key.to_owned()).role("button").label(words).focusable(true).press_on_return();
    let base = aside(base).min_w(46.0).h(30.0).px(9.0).gap(6.0).center().radius(R2);
    let words = text(words.to_owned()).font(numeral(T2, NORMAL)).color(t.ink_2).group_color(t.ink).a11y_hidden();
    let icon = icon.map(|name| glyph(name, 17.0, t.ink_2).group_color(t.ink));
    base.hover_group().hover_fill(t.well).children(icon).child(words)
}

/// Shows how large the board is drawn, and changes it.
pub fn zoom_bar<T: Board>(id: Id<T>, port: &Viewport, t: &Theme) -> El {
    let k = port.view().k;
    let percent = (k * 100.0).round();
    let zoom = |by: f64| {
        move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |part, _, tx| part.base().port.zoom(by, tx.clock()))
    };
    let actual = word_button(t, "zoom-actual", None, &format!("{percent}%"))
        .label(format!("{percent} percent. Back to actual size."))
        .help("Actual size")
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |part, _, tx| part.base().port.zoom_to(1.0, tx.clock()));
        });
    let all = tool(t, "zoom-all", "frame-corners", "Show everything", Some("Mod+0"), false);
    let all = all.on_press(move |w: &mut Window, tx: &mut Tx| act(id, w, tx, |part, _, tx| fit(part, tx.clock())));
    let out = tool(t, "zoom-out", "minus", "Zoom out", Some("Mod+-"), false).on_press(zoom(0.8));
    let closer = tool(t, "zoom-in", "plus", "Zoom in", Some("Mod+="), false).on_press(zoom(1.25));
    bar(t, "Zoom", [ui::off(out, k <= SMALLEST), actual, ui::off(closer, k >= LARGEST), all])
}

/// Along the lower edge: tools at the left, what is common to all boards at the right.
pub fn along_the_edge(left: Option<El>, right: El) -> El {
    let base = row().pin(Some(12.0), None, Some(12.0), Some(12.0)).flex_wrap().justify_between().gap(8.0);
    let base = if left.is_none() { base.justify_end() } else { base };
    base.children(left).child(right)
}
