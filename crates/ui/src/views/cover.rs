//! The cover of a book: its picture, or title and author printed on cloth.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, family, ui};
use huangnotes_base::theme::Cloth;
use rune::tok::TextStyle;
use rune::{El, col, el, text};

use huangnotes_base::pictures::filling;

/// `picture` is the hash of the picture.
pub fn view(w: &Window, title: &str, author: &str, cloth: Cloth, picture: Option<&str>, width: f32) -> El {
    let (ground, ink) = cloth.cover();
    let base = el().w(width).h(width * 16.0 / 11.0).corners([1.0, 3.0, 3.0, 1.0]).clip_corners([1.0, 3.0, 3.0, 1.0]);
    let base = base.fill(ground).a11y_hidden();
    if let Some(picture) = picture {
        return base.child(filling(w, picture, 480).w_full().h_full());
    }
    let share = |percent: f32| width * percent / 100.0;
    let size = share(11.5).max(13.0);
    let style = TextStyle {
        family: family(&huangnotes_base::face::Face::default()),
        line_height: size * 1.2,
        ..TextStyle::new(size, 480.0)
    };
    let title = if title.is_empty() { "Untitled book" } else { title };
    let small = share(6.6).max(10.5);
    let by = TextStyle { line_height: small * 1.3, ..ui(small, NORMAL) };
    // Printed on the cloth, beside the hinge.
    let print = col()
        .pin(Some(share(7.0)), Some(0.0), Some(0.0), Some(0.0))
        .px(share(8.0))
        .pt(share(12.0))
        .pb(share(9.0))
        .justify_between()
        .border_sides([0.0, 0.0, 0.0, 1.0], ground.mix(ink, 0.2))
        .child(text(title.to_owned()).font(style).color(ink).wrap_anywhere().max_lines(5))
        .children(
            (!author.is_empty()).then(|| text(author.to_owned()).font(by).color(ground.mix(ink, 0.78)).wrap_anywhere()),
        );
    base.child(print)
}
