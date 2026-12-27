//! The fonts of texts in sketches. Excalidraw brings some of its own, which have
//! numbers there; every other font, of the app or of a computer, is known by its name.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use huangnotes_base::face::{FACES, Face, OwnFace};
use huangnotes_base::fonts::NORMAL;
use rune::Family;
use rune::text::{LazyFont, font_epoch, on_demand, primary_extents, register_lazy_font_with};
use rune::tok::TextStyle;
use serde_json::Value;

use crate::element::{Element, Font, Name};

/// How far the letters reach, in sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub up: f64,
    pub down: f64,
    /// What a new text in this font gets.
    pub line_height: f64,
}

struct File {
    name: &'static str,
    bytes: &'static [u8],
    letters: &'static [(u32, u32)],
}

/// A font that comes with the tool.
pub struct Included {
    pub id: i64,
    pub name: &'static str,
    /// What Rune asks for: the font under its own name, then fonts of the system for
    /// letters that it doesn't have.
    family: &'static str,
    weight: f32,
    metrics: Metrics,
    /// Old sketches have others, which aren't offered any longer.
    pub offered: bool,
    files: &'static [File],
}

macro_rules! file {
    ($name:literal, [$($from:literal $(- $to:literal)?),* $(,)?]) => {
        File {
            name: concat!("sketch-", $name),
            bytes: include_bytes!(concat!("../fonts/", $name, ".woff2")),
            letters: &[$(file!(@range $from $(, $to)?)),*],
        }
    };
    (@range $from:literal) => { ($from, $from) };
    (@range $from:literal, $to:literal) => { ($from, $to) };
}

const fn metrics(units: f64, up: f64, down: f64, line_height: f64) -> Metrics {
    Metrics { up: up / units, down: down / units, line_height }
}

macro_rules! family {
    ($name:literal) => {
        concat!($name, ", Segoe UI, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC, Segoe UI Emoji")
    };
}

pub static INCLUDED: [Included; 8] = [
    Included {
        id: 5,
        name: "Excalifont",
        family: family!("Excalifont"),
        weight: NORMAL,
        metrics: metrics(1000.0, 886.0, 374.0, 1.25),
        offered: true,
        files: &[
            file!(
                "excalifont-latin",
                [
                    0x20 - 0x7e,
                    0xa0 - 0xff,
                    0x131,
                    0x152 - 0x153,
                    0x2bc,
                    0x2c6,
                    0x2da,
                    0x2dc,
                    0x304,
                    0x308,
                    0x2013 - 0x2014,
                    0x2018 - 0x201e,
                    0x2020,
                    0x2022,
                    0x2024 - 0x2026,
                    0x2030,
                    0x2039 - 0x203a,
                    0x20ac,
                    0x2122,
                    0x2212
                ]
            ),
            file!(
                "excalifont-latin-ext",
                [
                    0x100 - 0x130,
                    0x132 - 0x137,
                    0x139 - 0x149,
                    0x14c - 0x151,
                    0x154 - 0x17e,
                    0x192,
                    0x1fc - 0x1ff,
                    0x218 - 0x21b,
                    0x237,
                    0x1e80 - 0x1e85,
                    0x1ef2 - 0x1ef3,
                    0x2113
                ]
            ),
            file!("excalifont-cyrillic", [0x400 - 0x45f, 0x490 - 0x491, 0x2116]),
            file!(
                "excalifont-greek",
                [0x37e, 0x384 - 0x38a, 0x38c, 0x38e - 0x393, 0x395 - 0x3a1, 0x3a3 - 0x3a8, 0x3aa - 0x3cf, 0x3d7]
            ),
            file!(
                "excalifont-signs",
                [
                    0x2c7,
                    0x2d8 - 0x2d9,
                    0x2db,
                    0x2dd,
                    0x302,
                    0x306 - 0x307,
                    0x30a - 0x30c,
                    0x326 - 0x328,
                    0x212e,
                    0x2211,
                    0xfb01 - 0xfb02
                ]
            ),
            file!(
                "excalifont-cyrillic-ext",
                [0x462 - 0x463, 0x472 - 0x475, 0x4d8 - 0x4d9, 0x4e2 - 0x4e3, 0x4e6 - 0x4e9, 0x4ee - 0x4ef]
            ),
            file!("excalifont-accents", [0x300 - 0x301, 0x303]),
        ],
    },
    Included {
        id: 6,
        name: "Nunito",
        family: family!("Nunito ExtraLight"),
        weight: 500.0,
        metrics: metrics(1000.0, 1011.0, 353.0, 1.35),
        offered: true,
        files: &[
            file!(
                "nunito-latin",
                [
                    0x0 - 0xff,
                    0x131,
                    0x152 - 0x153,
                    0x2bb - 0x2bc,
                    0x2c6,
                    0x2da,
                    0x2dc,
                    0x304,
                    0x308,
                    0x329,
                    0x2000 - 0x206f,
                    0x2074,
                    0x20ac,
                    0x2122,
                    0x2191,
                    0x2193,
                    0x2212,
                    0x2215,
                    0xfeff,
                    0xfffd
                ]
            ),
            file!(
                "nunito-latin-ext",
                [
                    0x100 - 0x2af,
                    0x304,
                    0x308,
                    0x329,
                    0x1e00 - 0x1e9f,
                    0x1ef2 - 0x1eff,
                    0x2020,
                    0x20a0 - 0x20ab,
                    0x20ad - 0x20c0,
                    0x2113,
                    0x2c60 - 0x2c7f,
                    0xa720 - 0xa7ff
                ]
            ),
            file!("nunito-cyrillic", [0x301, 0x400 - 0x45f, 0x490 - 0x491, 0x4b0 - 0x4b1, 0x2116]),
            file!(
                "nunito-cyrillic-ext",
                [0x460 - 0x52f, 0x1c80 - 0x1c88, 0x20b4, 0x2de0 - 0x2dff, 0xa640 - 0xa69f, 0xfe2e - 0xfe2f]
            ),
            file!(
                "nunito-vietnamese",
                [
                    0x102 - 0x103,
                    0x110 - 0x111,
                    0x128 - 0x129,
                    0x168 - 0x169,
                    0x1a0 - 0x1a1,
                    0x1af - 0x1b0,
                    0x300 - 0x301,
                    0x303 - 0x304,
                    0x308 - 0x309,
                    0x323,
                    0x329,
                    0x1ea0 - 0x1ef9,
                    0x20ab
                ]
            ),
        ],
    },
    Included {
        id: 7,
        name: "Lilita One",
        family: family!("Lilita One"),
        weight: NORMAL,
        metrics: metrics(1000.0, 923.0, 220.0, 1.15),
        offered: true,
        files: &[
            file!(
                "lilita-one-latin",
                [
                    0x0 - 0xff,
                    0x131,
                    0x152 - 0x153,
                    0x2bb - 0x2bc,
                    0x2c6,
                    0x2da,
                    0x2dc,
                    0x304,
                    0x308,
                    0x329,
                    0x2000 - 0x206f,
                    0x2074,
                    0x20ac,
                    0x2122,
                    0x2191,
                    0x2193,
                    0x2212,
                    0x2215,
                    0xfeff,
                    0xfffd
                ]
            ),
            file!(
                "lilita-one-latin-ext",
                [
                    0x100 - 0x2af,
                    0x304,
                    0x308,
                    0x329,
                    0x1e00 - 0x1e9f,
                    0x1ef2 - 0x1eff,
                    0x2020,
                    0x20a0 - 0x20ab,
                    0x20ad - 0x20c0,
                    0x2113,
                    0x2c60 - 0x2c7f,
                    0xa720 - 0xa7ff
                ]
            ),
        ],
    },
    Included {
        id: 8,
        name: "Comic Shanns",
        family: family!("Comic Shanns Regular"),
        weight: NORMAL,
        metrics: metrics(1000.0, 750.0, 250.0, 1.25),
        offered: true,
        files: &[
            file!(
                "comic-shanns-latin",
                [
                    0x20 - 0x7e,
                    0xa1 - 0xff,
                    0x131,
                    0x152 - 0x153,
                    0x2c6,
                    0x2da,
                    0x2dc,
                    0x2013 - 0x2014,
                    0x2018 - 0x201d,
                    0x2020 - 0x2022,
                    0x2026,
                    0x2039 - 0x203a,
                    0x2044,
                    0x20ac,
                    0x2191,
                    0x2193,
                    0x2212
                ]
            ),
            file!(
                "comic-shanns-latin-ext",
                [
                    0x100 - 0x10f,
                    0x112 - 0x125,
                    0x128 - 0x130,
                    0x134 - 0x137,
                    0x139 - 0x13c,
                    0x141 - 0x148,
                    0x14c - 0x151,
                    0x154 - 0x161,
                    0x164 - 0x165,
                    0x168 - 0x17f,
                    0x1bf,
                    0x1f7,
                    0x218 - 0x21b,
                    0x237,
                    0x1e80 - 0x1e85,
                    0x1ef2 - 0x1ef3,
                    0xa75b
                ]
            ),
            file!(
                "comic-shanns-signs",
                [
                    0x2c7,
                    0x2d8 - 0x2d9,
                    0x2db,
                    0x2dd,
                    0x315,
                    0x2190,
                    0x2192,
                    0x2200,
                    0x2203 - 0x2204,
                    0x2264 - 0x2265,
                    0xf6c3
                ]
            ),
            file!("comic-shanns-greek", [0x3bb]),
        ],
    },
    Included {
        id: 1,
        name: "Virgil",
        family: family!("Virgil"),
        weight: NORMAL,
        metrics: metrics(1000.0, 886.0, 374.0, 1.25),
        offered: false,
        files: &[file!("virgil", [])],
    },
    Included {
        id: 2,
        name: "Helvetica",
        family: "Helvetica, Arial, Liberation Sans, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC, Segoe UI Emoji",
        weight: NORMAL,
        metrics: metrics(2048.0, 1577.0, 471.0, 1.15),
        offered: false,
        files: &[],
    },
    Included {
        id: 3,
        name: "Cascadia",
        family: "Cascadia Code, Consolas, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC, Segoe UI Emoji",
        weight: NORMAL,
        metrics: metrics(2048.0, 1900.0, 480.0, 1.2),
        offered: false,
        files: &[file!("cascadia", [])],
    },
    Included {
        id: 9,
        name: "Liberation Sans",
        // Arial is as wide. The copy that Excalidraw has is from 2009, and its license doesn't
        // go together with the one of this app.
        family: "Arial, Liberation Sans, Helvetica, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC, Segoe UI Emoji",
        weight: NORMAL,
        metrics: metrics(2048.0, 1854.0, 434.0, 1.15),
        offered: false,
        files: &[],
    },
];

pub fn included(id: i64) -> Option<&'static Included> {
    INCLUDED.iter().find(|font| font.id == id)
}

/// Reads the files of a font before anything is set in it.
fn load(font: &'static Included) {
    static DONE: Mutex<Vec<i64>> = Mutex::new(Vec::new());
    let mut done = DONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if done.contains(&font.id) {
        return;
    }
    done.push(font.id);
    for file in font.files {
        register_lazy_font_with(LazyFont {
            family: Some(font.name.into()),
            url: file.name.into(),
            weight: Some(100.0..=900.0),
            italic: Some(false),
            unicode_ranges: file.letters.iter().map(|(from, to)| *from..=*to).collect(),
        });
        on_demand::complete_load(file.name, file.bytes.to_vec());
    }
}

/// What is known about a font that has a name, as long as no new font arrives.
#[derive(Clone, Copy)]
struct Known {
    family: Family,
    metrics: Metrics,
    epoch: u64,
}

thread_local! {
    /// Fonts that sketches named, for all sketches.
    static NAMED: RefCell<HashMap<Name, (Face, Option<Known>)>> = RefCell::default();
}

/// A font of which only the name is known.
fn nameless(name: &str) -> OwnFace {
    OwnFace { name: name.into(), scale: 1.0, sans: false, loose: false, files: Vec::new() }
}

/// Makes a typeface known and says how a text names it.
pub fn add(face: &Face) -> Font {
    let name = match face {
        Face::Included(face) => face.key,
        Face::Own(face) => {
            // It may be installed here as well.
            if let Some(font) = INCLUDED.iter().find(|font| font.name == face.name) {
                return Font::Own(font.id);
            }
            &face.name
        }
    };
    let name: Name = name.into();
    NAMED.with_borrow_mut(|all| {
        // The list of this computer doesn't know that the font was copied before.
        let without_files = matches!(face, Face::Own(own) if own.files.is_empty());
        if !(without_files && all.contains_key(&name)) {
            all.insert(name.clone(), (face.clone(), None));
        }
    });
    Font::Named(name)
}

/// Makes the typefaces known that a sketch brings along.
pub fn learn(faces: Option<&Value>) {
    for face in faces.and_then(Value::as_array).into_iter().flatten().filter_map(Face::read) {
        add(&face);
    }
}

fn named(name: &Name) -> Face {
    NAMED.with_borrow(|all| all.get(name).map(|(face, _)| face.clone())).unwrap_or_else(|| {
        // A text can be pasted, or come from a version of the app that dropped the rest.
        match FACES.iter().find(|face| face.key == &**name) {
            Some(face) => Face::Included(face),
            None => Face::Own(nameless(name)),
        }
    })
}

/// The typeface that a text names.
pub fn face(font: &Font) -> Face {
    match font {
        Font::Own(id) => Face::Own(nameless(included(*id).map_or("Excalifont", |font| font.name))),
        Font::Named(name) => named(name),
    }
}

fn known(name: &Name) -> Known {
    let epoch = font_epoch();
    let before = NAMED.with_borrow(|all| all.get(name).and_then(|(_, known)| *known));
    if let Some(known) = before.filter(|known| known.epoch == epoch) {
        return known;
    }
    let face = named(name);
    if let Face::Included(face) = &face {
        huangnotes_base::fonts::register();
        huangnotes_base::fonts::load(face.family.split(',').next().unwrap_or_default());
    }
    let family = huangnotes_base::fonts::family(&face);
    let (up, down) = primary_extents(TextStyle::new(100.0, 400.0).family(family)).unwrap_or((0.9, 0.3));
    let (up, down) = (f64::from(up), f64::from(down));
    // Fonts for formulas claim the height of several lines.
    let line_height = ((up + down) * 100.0).round().clamp(115.0, 200.0) / 100.0;
    let known = Known { family, metrics: Metrics { up, down, line_height }, epoch: font_epoch() };
    NAMED.with_borrow_mut(|all| all.insert(name.clone(), (face, Some(known))));
    known
}

pub fn metrics_of(font: &Font) -> Metrics {
    match font {
        Font::Own(id) => included(*id).unwrap_or(&INCLUDED[0]).metrics,
        Font::Named(name) => known(name).metrics,
    }
}

pub fn family(font: &Font) -> Family {
    match font {
        Font::Own(id) => {
            let font = included(*id).unwrap_or(&INCLUDED[0]);
            load(font);
            Family::Named(font.family)
        }
        Font::Named(name) => known(name).family,
    }
}

/// How Rune sets a line in this font.
pub fn style(font: &Font, size: f64, line_height: f64) -> TextStyle {
    let line_height = (size * line_height) as f32;
    let weight = match font {
        Font::Own(id) => included(*id).unwrap_or(&INCLUDED[0]).weight,
        Font::Named(_) => NORMAL,
    };
    TextStyle { family: family(font), line_height, ..TextStyle::new(size as f32, weight) }
}

/// From the top of a line to what its letters stand on.
pub fn baseline(font: &Font, size: f64, line_height: f64) -> f64 {
    let Metrics { up, down, .. } = metrics_of(font);
    let gap = (size * line_height - size * up - size * down) / 2.0;
    size * up + gap
}

/// How styles name the font, in the way of the older version of the app. It shows the
/// picture that a sketch has of itself, and knows its fonts by these names.
pub fn css(font: &Font) -> String {
    const EMOJI: &str = "Segoe UI Emoji";
    let families = match font {
        Font::Own(5) => return format!("Excalifont, Xiaolai, {EMOJI}"),
        Font::Own(id) => match included(*id) {
            Some(font) => return format!("{}, {EMOJI}", font.name),
            None => return EMOJI.into(),
        },
        Font::Named(name) => match named(name) {
            Face::Included(face) => vec![included_css(face.key).to_owned()],
            Face::Own(face) => {
                let stand_in = if face.sans { "archivo" } else { "literata" };
                let mut list = Vec::new();
                if face.loose {
                    list.push(if face.sans { "Archivo Vietnamese" } else { "Literata Vietnamese" }.to_owned());
                }
                if !face.files.is_empty() {
                    let files: Vec<&str> = face.files.iter().map(|file| &file.file[..8]).collect();
                    list.push(format!("note-font-{}", files.join("-")));
                }
                list.push(face.name.replace(['"', '\\', '\n', '\r', '\u{c}'], " "));
                list.push(included_css(stand_in).to_owned());
                list
            }
        },
    };
    let list: Vec<String> = families.iter().map(|name| bare(name)).collect();
    format!("{}, {EMOJI}", list.join(", "))
}

fn included_css(key: &str) -> &'static str {
    match key {
        "source" => "'Source Serif 4 Variable'",
        "garamond" => "EB Garamond Variable",
        "gentium" => "Gentium Book Plus",
        "vollkorn" => "Vollkorn Variable",
        "archivo" => "Archivo Variable",
        "courier" => "Courier New, Courier",
        _ => "Literata Variable",
    }
}

/// Names go without quotes where they can.
fn bare(name: &str) -> String {
    let letter = |c: char| c.is_ascii_alphabetic() || c == '_' || ('\u{80}'..='\u{ffff}').contains(&c);
    let word = |word: &str| {
        let mut letters = word.chars();
        letters.next().is_some_and(letter) && letters.all(|c| letter(c) || c.is_ascii_digit() || c == '-')
    };
    let known = name.starts_with('\'') || name.contains(", ");
    if known || name.split(' ').all(word) { name.into() } else { format!("\"{name}\"") }
}

/// The fonts of these elements that another device may not have.
pub fn used<'a>(elements: impl IntoIterator<Item = &'a Element>) -> Vec<OwnFace> {
    let mut out: Vec<OwnFace> = Vec::new();
    for element in elements {
        if let Some(Font::Named(name)) = element.text().map(|text| &text.font)
            && let Face::Own(face) = named(name)
            && !out.iter().any(|one| one.name == face.name)
        {
            out.push(face);
        }
    }
    out
}

/// The files of one of the tool's fonts: what the font is called, the file, and its letters.
pub fn files_of(id: i64) -> impl Iterator<Item = (&'static str, &'static [u8], &'static [(u32, u32)])> {
    let font = included(id).filter(|font| !font.files.is_empty()).unwrap_or(&INCLUDED[0]);
    font.files.iter().map(|file| (font.name, file.bytes, file.letters))
}

/// The fonts of the tool that can be chosen, for lists of fonts.
pub fn offered() -> impl Iterator<Item = OwnFace> {
    INCLUDED.iter().filter(|font| font.offered).map(|font| nameless(font.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fonts_go_by_number_or_by_name() {
        let georgia = Face::read(&json!({ "name": "Georgia", "scale": 1.02 })).unwrap();
        assert_eq!(add(&georgia), Font::Named("Georgia".into()));
        assert_eq!(add(&Face::read(&json!({ "name": "Nunito" })).unwrap()), Font::Own(6));
        assert_eq!(add(&Face::read(&json!("garamond")).unwrap()), Font::Named("garamond".into()));
        assert_eq!(face(&Font::Named("garamond".into())).name(), "EB Garamond");
        assert_eq!(face(&Font::Named("Nowhere".into())).name(), "Nowhere");
        assert_eq!(face(&Font::Own(7)).name(), "Lilita One");
    }

    #[test]
    fn lines_are_as_high_as_their_font_asks_for() {
        assert_eq!(metrics_of(&Font::EXCALIFONT).line_height, 1.25);
        assert_eq!(metrics_of(&Font::Own(77)).line_height, 1.25);
        let own = metrics_of(&Font::Named("literata".into())).line_height;
        assert!((1.15..=2.0).contains(&own), "{own}");
        // As Excalidraw counts it for 20 pixels.
        assert!((baseline(&Font::EXCALIFONT, 20.0, 1.25) - 17.62).abs() < 1e-9);
    }

    #[test]
    fn the_fonts_of_the_tool_are_found() {
        for font in INCLUDED.iter().filter(|font| !font.files.is_empty()) {
            let (up, down) = primary_extents(style(&Font::Own(font.id), 20.0, 1.25)).unwrap();
            // So these are the letters that the numbers above are from.
            let near = |a: f32, b: f64| (f64::from(a) - b).abs() < 0.002;
            assert!(near(up, font.metrics.up) && near(down, font.metrics.down), "{}: {up} {down}", font.name);
        }
    }

    #[test]
    fn every_font_of_the_tool_has_its_own_letters() {
        let width = |font: &Font, text: &str| rune::text::measure(text, &[], style(font, 100.0, 1.25), None).0;
        let nowhere = Font::Named("No Such Font".into());
        for font in INCLUDED.iter().filter(|font| !font.files.is_empty()) {
            let own = Font::Own(font.id);
            assert_ne!(width(&own, "Harbour"), width(&nowhere, "Harbour"), "{}", font.name);
        }
        assert_ne!(width(&Font::EXCALIFONT, "Гавань"), width(&nowhere, "Гавань"));
        assert_ne!(width(&Font::Own(6), "Đêm mưa ở bến"), width(&nowhere, "Đêm mưa ở bến"));
    }
}
