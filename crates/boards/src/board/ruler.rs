//! Measures text before it is drawn.

use rune::Family;
use rune::text::advance;
use rune::tok::TextStyle;

use huangnotes_base::fonts;

/// What stands in for the app's own type in pictures that other programs show.
pub const PLAIN: &str = "'Segoe UI', system-ui, 'Microsoft YaHei UI', 'PingFang SC', 'Noto Sans CJK SC', sans-serif";
/// The same as Rune looks for it.
const PLAIN_FAMILY: Family = Family::Named("Segoe UI, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Type {
    /// The interface's own.
    #[default]
    App,
    Plain,
}

impl Type {
    pub fn style(self, size: f32, weight: f32) -> TextStyle {
        let family = if self == Self::Plain { PLAIN_FAMILY } else { fonts::SANS };
        TextStyle { family, ..fonts::ui(size, weight) }
    }
}

/// Tells how wide a line of text is in this style.
pub fn ruler(style: TextStyle) -> impl Fn(&str) -> f64 {
    move |text| f64::from(advance(text, style))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wider_text_measures_more() {
        fonts::register();
        fonts::load("Archivo SemiBold");
        for kind in [Type::App, Type::Plain] {
            let width = ruler(kind.style(14.0, 400.0));
            assert_eq!(width(""), 0.0);
            assert!(width("Mai") < width("Mai Trần") && width("Mai Trần") < width("Mai Trần 船长"));
        }
        let bold = ruler(Type::App.style(14.0, 640.0));
        assert!(bold("Harbour") > ruler(Type::App.style(14.0, 400.0))("Harbour"));
    }
}
