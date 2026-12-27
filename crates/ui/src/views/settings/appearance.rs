use huangnotes_base::Window;
use huangnotes_base::fonts::{FIRM, NORMAL, T2, ui};
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::ui::{R1, R2};
use rune::{Color, El, col, el, row, text};

use super::{prose, rows};
use crate::state::settings::{Scheme, change, settings};
use crate::views::parts::swatch;

/// The window in small: tree, tab and page.
fn part(t: &Theme) -> El {
    let line = |color: Color, height: f32| el().h(height).radius(2.0).fill(color);
    let tree = col()
        .w_frac(0.34)
        .px(6.0)
        .py(9.0)
        .gap(6.0)
        .child(line(t.line_strong, 4.0).w_full())
        .child(line(t.ink_3, 4.0).w_full())
        .child(line(t.line_strong, 4.0).w_full());
    let page = col()
        .grow(1.0)
        .h_full()
        .px(10.0)
        .py(11.0)
        .gap(6.0)
        .fill(t.page)
        .corners([R1, 0.0, 0.0, 0.0])
        .child(line(t.ink, 7.0).w_frac(0.6).mb(3.0))
        .child(line(t.line_strong, 4.0).w_full())
        .child(line(t.line_strong, 4.0).w_full())
        .child(line(t.line_strong, 4.0).w_frac(0.7));
    row().grow(1.0).shrink().flex_basis(0.0).h_full().pt(9.0).fill(t.side).child(tree).child(page)
}

pub fn view(w: &Window) -> El {
    let t = &w.theme;
    let all = settings(w);
    let name = |words: &'static str| text(words).font(ui(T2, FIRM)).color(t.ink);
    let theme = |scheme: Scheme, key: &'static str, label: &'static str, shows: &[bool]| {
        let on = all.theme == scheme;
        let parts = shows.iter().map(|dark| part(&Theme::new(*dark, all.accent)));
        let window = row().w_full().h(92.0).radius(R2).clip_rounded(R2).children(parts);
        let window = el().w_full().radius(R2).child(window);
        let window = if on { window.outline(2.0, 2.0, t.accent) } else { window.outline(1.0, 0.0, t.line_strong) };
        col()
            .key(key)
            .role("radio")
            .label(label)
            .checked(on)
            .focusable(true)
            .press_on_return()
            .focus_ring(2.0, 4.0, t.ink)
            .grow(1.0)
            .shrink()
            .flex_basis(0.0)
            .gap(8.0)
            .child(window)
            .child(text(label).font(ui(T2, NORMAL)).color(t.ink).a11y_hidden())
            .on_press(move |w: &mut Window| change(w, |all| all.theme = scheme))
    };
    let themes = row()
        .role("radiogroup")
        .label("Theme")
        .w_full()
        .gap(14.0)
        .child(theme(Scheme::Light, "theme-light", "Light", &[false]))
        .child(theme(Scheme::Dark, "theme-dark", "Dark", &[true]))
        .child(theme(Scheme::System, "theme-system", "Like the system", &[false, true]));
    let colours = Accent::ALL.map(|(accent, label)| {
        let look = Theme::new(t.dark, accent);
        swatch(t, label, (look.solid, look.solid_ink), true, all.accent == accent)
            .key(format!("accent-{}", label.to_lowercase().replace(' ', "-")))
            .on_press(move |w: &mut Window| change(w, |all| all.accent = accent))
    });
    let colours = row().role("radiogroup").label("Colour").flex_wrap().gap(2.0).mx(-3.5).children(colours);
    let about = "For buttons, links and what is selected. The greys take on a trace of it.";
    rows()
        .child(col().w_full().gap(10.0).child(name("Theme")).child(themes))
        .child(col().w_full().child(name("Colour")).child(prose(w, about).pt(4.0).pb(12.0)).child(colours))
}
