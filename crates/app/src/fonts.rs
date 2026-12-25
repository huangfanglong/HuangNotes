//! The fonts installed on this computer. Windows is asked itself, because the
//! page finds a font by the very names that Windows gives out. Elsewhere the
//! font files are read.

use huangnotes_core::FontSource;
use serde::Serialize;

#[cfg(any(not(windows), test))]
mod files;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use files as system;
#[cfg(windows)]
use windows as system;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Installed {
    pub name: String,
    /// Its name in its own script, such as 宋体 for SimSun.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native: Option<String>,
    /// Makes fonts look about as large as each other at the same size.
    pub scale: f64,
    /// Without serifs. What it lacks comes from a font that has none either.
    pub sans: bool,
    /// Has accents by themselves, but not the Vietnamese letters made with
    /// them. A page would put the two together, and badly.
    pub loose: bool,
}

/// All fonts that have letters, by name.
pub fn list() -> Vec<Installed> {
    let mut fonts = system::list();
    fonts.sort_by_cached_key(|font| font.name.to_lowercase());
    fonts
}

/// The files with the styles a text needs.
pub fn styles(name: &str) -> Vec<FontSource> {
    choose(system::styles(name))
}

/// One style of a font, and how wide it is from 1 to 9. 5 is normal.
struct Style {
    source: FontSource,
    width: i32,
}

/// Upright and italic, each in regular and bold. A font can have twenty styles,
/// and nothing in a text would use the others.
fn choose(mut styles: Vec<Style>) -> Vec<FontSource> {
    let off = |style: &Style| (style.width - 5).abs();
    let normal = styles.iter().map(off).min();
    styles.retain(|style| Some(off(style)) == normal);
    let mut out: Vec<FontSource> = Vec::new();
    for italic in [false, true] {
        for weight in [400, 700] {
            let fitting = styles.iter().map(|s| &s.source).filter(|s| s.italic == italic);
            let Some(best) = fitting.min_by_key(|s| (s.weight.abs_diff(weight), s.weight)) else { continue };
            // A variable font has all its weights in one file.
            if !out.iter().any(|s| (&s.path, s.index) == (&best.path, best.index)) {
                out.push(best.clone());
            }
        }
    }
    out
}

/// The size of an x tells how large a font looks. Half of the difference to
/// Literata is evened out, the same as for the typefaces that come with the app.
fn scale(x_height: f64) -> f64 {
    const LITERATA: f64 = 0.507;
    if x_height <= 0.0 {
        return 1.0;
    }
    ((LITERATA / x_height).sqrt().clamp(0.9, 1.2) * 100.0).round() / 100.0
}

fn loose(has: impl Fn(char) -> bool) -> bool {
    !has('ấ') && ['\u{300}', '\u{301}', '\u{303}', '\u{309}', '\u{323}'].into_iter().any(has)
}

/// The first two numbers of a font's PANOSE class: a text font, and one
/// of the kinds without serifs.
fn sans(family: u8, serifs: u8) -> bool {
    family == 2 && (11..=15).contains(&serifs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(file: &str, weight: u16, italic: bool, width: i32) -> Style {
        Style { source: FontSource { path: file.into(), index: 0, weight, italic }, width }
    }

    fn chosen(styles: Vec<Style>) -> Vec<String> {
        choose(styles).into_iter().map(|s| s.path.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn takes_the_styles_a_text_needs() {
        let many = || {
            let weights = [300, 350, 400, 600, 700, 900];
            let upright = weights.map(|w| style(&format!("{w}"), w, false, 5));
            upright.into_iter().chain(weights.map(|w| style(&format!("{w}i"), w, true, 5)))
        };
        assert_eq!(chosen(many().collect()), ["400", "700", "400i", "700i"]);
        // Narrow cuts don't get in the way of normal ones, but are better than nothing.
        assert_eq!(chosen(many().chain([style("narrow", 400, false, 3)]).collect()), ["400", "700", "400i", "700i"]);
        assert_eq!(chosen(vec![style("narrow", 400, false, 3), style("narrower", 400, false, 2)]), ["narrow"]);
        // One file with all weights, and a font that has only an italic.
        assert_eq!(chosen([200, 400, 700].map(|w| style("all", w, false, 5)).into()), ["all"]);
        assert_eq!(chosen(vec![style("script", 400, true, 5)]), ["script"]);
        assert!(chosen(Vec::new()).is_empty());
    }

    #[test]
    fn evens_out_sizes() {
        assert_eq!([0.507, 0.4, 0.545, 0.0, 2.0].map(scale), [1.0, 1.13, 0.96, 1.0, 0.9]);
    }

    /// Both ways to look for fonts on a computer that has them for certain.
    #[cfg(windows)]
    #[test]
    fn finds_the_fonts_of_windows() {
        let fonts = list();
        let named = |name: &str| fonts.iter().find(|f| f.name == name);
        assert!(named("Arial").is_some() && named("Times New Roman").is_some());
        assert!(named("Wingdings").is_none(), "signs are no letters");
        let traits = ["Arial", "Times New Roman", "Georgia"].map(|name| named(name).map(|f| (f.sans, f.loose)));
        assert_eq!(traits, [Some((true, false)), Some((false, false)), Some((false, true))]);
        assert!(fonts.is_sorted_by_key(|f| f.name.to_lowercase()));
        assert_eq!(
            styles("Arial").iter().map(|s| (s.weight, s.italic)).collect::<Vec<_>>(),
            [(400, false), (700, false), (400, true), (700, true)]
        );
        assert!(styles("No such font").is_empty());

        let read = files::list();
        for name in ["Arial", "Times New Roman", "Georgia"] {
            assert_eq!(read.iter().find(|f| f.name == name), named(name));
        }
        let names = |styles: Vec<FontSource>| {
            styles.iter().map(|s| s.path.file_name().unwrap().to_ascii_lowercase()).collect::<Vec<_>>()
        };
        assert_eq!(names(choose(files::styles("Arial"))), names(styles("Arial")));
    }
}
