//! The files of typefaces. Rune asks for one when a text first needs it, for its
//! style and its letters, as a page in a browser would.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, Once};

use rune::text::{LazyFont, on_demand, register_lazy_font_with};
use rune::tok::TextStyle;
use rune::{Family, Waker};

use crate::face::{Face, FontFile};
use crate::{api, tasks};

pub type Ranges = &'static [RangeInclusive<u32>];

const LATIN: Ranges = &[
    0x0000..=0x00FF,
    0x0131..=0x0131,
    0x0152..=0x0153,
    0x02BB..=0x02BC,
    0x02C6..=0x02C6,
    0x02DA..=0x02DA,
    0x02DC..=0x02DC,
    0x0304..=0x0304,
    0x0308..=0x0308,
    0x0329..=0x0329,
    0x2000..=0x206F,
    0x20AC..=0x20AC,
    0x2122..=0x2122,
    0x2191..=0x2191,
    0x2193..=0x2193,
    0x2212..=0x2212,
    0x2215..=0x2215,
    0xFEFF..=0xFEFF,
    0xFFFD..=0xFFFD,
];
const LATIN_EXT: Ranges = &[
    0x0100..=0x02BA,
    0x02BD..=0x02C5,
    0x02C7..=0x02CC,
    0x02CE..=0x02D7,
    0x02DD..=0x02FF,
    0x0304..=0x0304,
    0x0308..=0x0308,
    0x0329..=0x0329,
    0x1D00..=0x1DBF,
    0x1E00..=0x1E9F,
    0x1EF2..=0x1EFF,
    0x2020..=0x2020,
    0x20A0..=0x20AB,
    0x20AD..=0x20C0,
    0x2113..=0x2113,
    0x2C60..=0x2C7F,
    0xA720..=0xA7FF,
];
const VIETNAMESE: Ranges = &[
    0x0102..=0x0103,
    0x0110..=0x0111,
    0x0128..=0x0129,
    0x0168..=0x0169,
    0x01A0..=0x01A1,
    0x01AF..=0x01B0,
    0x0300..=0x0301,
    0x0303..=0x0304,
    0x0308..=0x0309,
    0x0323..=0x0323,
    0x0329..=0x0329,
    0x1EA0..=0x1EF9,
    0x20AB..=0x20AB,
];
const CYRILLIC: Ranges = &[0x0301..=0x0301, 0x0400..=0x045F, 0x0490..=0x0491, 0x04B0..=0x04B1, 0x2116..=0x2116];
const GREEK: Ranges =
    &[0x0370..=0x0377, 0x037A..=0x037F, 0x0384..=0x038A, 0x038C..=0x038C, 0x038E..=0x03A1, 0x03A3..=0x03FF];

struct File {
    family: &'static str,
    name: &'static str,
    bytes: &'static [u8],
    weight: (f32, f32),
    italic: bool,
    letters: Ranges,
}

macro_rules! file {
    ($family:literal, $file:literal, $set:literal, $cut:literal, $weight:expr, $italic:expr, $letters:expr) => {
        File {
            family: $family,
            name: concat!($file, "-", $set, "-", $cut),
            bytes: include_bytes!(concat!("../fonts/", $file, "-", $set, "-", $cut, ".woff2")),
            weight: $weight,
            italic: $italic,
            letters: $letters,
        }
    };
}
macro_rules! sets {
    ($family:literal, $file:literal, $cut:literal, $weight:expr, $italic:expr) => {
        [
            file!($family, $file, "latin", $cut, $weight, $italic, LATIN),
            file!($family, $file, "latin-ext", $cut, $weight, $italic, LATIN_EXT),
            file!($family, $file, "vietnamese", $cut, $weight, $italic, VIETNAMESE),
            file!($family, $file, "cyrillic", $cut, $weight, $italic, CYRILLIC),
            file!($family, $file, "greek", $cut, $weight, $italic, GREEK),
        ]
    };
}

static ARCHIVO: [File; 3] = [
    file!("Archivo SemiBold", "archivo", "latin", "standard-normal", (100.0, 900.0), false, LATIN),
    file!("Archivo SemiBold", "archivo", "latin-ext", "standard-normal", (100.0, 900.0), false, LATIN_EXT),
    file!("Archivo SemiBold", "archivo", "vietnamese", "standard-normal", (100.0, 900.0), false, VIETNAMESE),
];
static TEXTS: [[File; 5]; 12] = [
    sets!("Literata", "literata", "standard-normal", (200.0, 900.0), false),
    sets!("Literata", "literata", "standard-italic", (200.0, 900.0), true),
    sets!("Source Serif 4", "source-serif-4", "standard-normal", (200.0, 900.0), false),
    sets!("Source Serif 4", "source-serif-4", "standard-italic", (200.0, 900.0), true),
    sets!("EB Garamond", "eb-garamond", "wght-normal", (400.0, 800.0), false),
    sets!("EB Garamond", "eb-garamond", "wght-italic", (400.0, 800.0), true),
    sets!("Vollkorn", "vollkorn", "wght-normal", (400.0, 900.0), false),
    sets!("Vollkorn", "vollkorn", "wght-italic", (400.0, 900.0), true),
    sets!("Gentium Book Plus", "gentium-book-plus", "400-normal", (100.0, 549.0), false),
    sets!("Gentium Book Plus", "gentium-book-plus", "400-italic", (100.0, 549.0), true),
    sets!("Gentium Book Plus", "gentium-book-plus", "700-normal", (550.0, 900.0), false),
    sets!("Gentium Book Plus", "gentium-book-plus", "700-italic", (550.0, 900.0), true),
];

fn included() -> impl Iterator<Item = &'static File> {
    ARCHIVO.iter().chain(TEXTS.iter().flatten())
}

static WINDOW: Mutex<Option<Waker>> = Mutex::new(None);
static LOADED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Makes the typefaces known, without reading any of them yet.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for File { family, name, weight, italic, letters, .. } in included() {
            register_lazy_font_with(LazyFont {
                family: Some((*family).into()),
                url: (*name).into(),
                weight: Some(weight.0..=weight.1),
                italic: Some(*italic),
                unicode_ranges: letters.to_vec(),
            });
        }
        on_demand::set_fetcher(Arc::new(fetch));
    });
}

/// Reads a typeface before anything is set in it, so that nothing shows in another one first.
pub fn load(family: &str) {
    let mut done = LOADED.lock().unwrap();
    if !done.iter().any(|known| known == family) {
        done.push(family.to_owned());
        // The letters of most texts. Others follow when they are needed.
        let common = |file: &&File| file.family == family && [LATIN, LATIN_EXT, VIETNAMESE].contains(&file.letters);
        for file in included().filter(common) {
            on_demand::complete_load(file.name, file.bytes.to_vec());
        }
    }
}

/// Whom to wake when a font has arrived from the library.
pub fn attach(window: Waker) {
    *WINDOW.lock().unwrap() = Some(window);
}

fn wake() {
    let window = WINDOW.lock().unwrap().clone();
    if let Some(wake) = window {
        wake();
    }
}

/// Rune doesn't ask for italics or bold letters once it has upright ones, which it
/// can slant itself. So all styles of a typeface come together.
fn fetch(url: &str) {
    let Some(asked) = included().find(|file| file.name == url) else { return on_demand::fail_load(url) };
    for file in included().filter(|file| file.family == asked.family && file.letters == asked.letters) {
        on_demand::complete_load(file.name, file.bytes.to_vec());
    }
    wake();
}

/// A file of a font in the library.
#[derive(Clone, Debug, PartialEq)]
enum State {
    Asked,
    /// It may come with a later sync. See `retry`.
    Missing,
    /// What the font calls itself in there.
    Here(Vec<String>),
}

static STORED: Mutex<BTreeMap<String, State>> = Mutex::new(BTreeMap::new());

fn take(hash: String) {
    tasks::spawn(async move {
        let state = match api::file(&hash, None).await {
            Ok(bytes) => State::Here(rune::text::add_font(bytes)),
            Err(_) => State::Missing,
        };
        STORED.lock().unwrap().insert(hash, state);
        wake();
    });
}

/// Asks once more for files that weren't on this device yet when a text needed them.
pub fn retry() {
    let mut all = STORED.lock().unwrap();
    for (hash, state) in all.iter_mut().filter(|(_, state)| **state == State::Missing) {
        *state = State::Asked;
        take(hash.clone());
    }
}

/// What a font from the library calls itself. Nothing until its files are here,
/// which are asked for the first time a text needs them.
pub fn stored(files: &[FontFile]) -> Vec<String> {
    let mut all = STORED.lock().unwrap();
    let mut names = Vec::new();
    for FontFile { file, .. } in files {
        match all.get(file) {
            Some(State::Here(own)) => names.extend(own.iter().cloned()),
            Some(_) => {}
            None => {
                all.insert(file.clone(), State::Asked);
                take(file.clone());
            }
        }
    }
    names.dedup();
    names
}

/// One file of a typeface that comes with the app.
pub struct Style {
    pub bytes: &'static [u8],
    pub weight: (f32, f32),
    pub italic: bool,
    pub letters: Ranges,
}

/// The files of a typeface, for a page that is shown by another program.
pub fn files(family: &str) -> impl Iterator<Item = Style> {
    included().filter(move |file| file.family == family).map(|file| Style {
        bytes: file.bytes,
        weight: file.weight,
        italic: file.italic,
        letters: file.letters,
    })
}

/// The Vietnamese letters that fonts with loose accents put together badly. In a
/// text with such a font they are set in the typeface that stands in for it.
pub fn is_loose(letter: char) -> bool {
    matches!(letter, '\u{1A0}'..='\u{1A1}' | '\u{1AF}'..='\u{1B0}' | '\u{1EA0}'..='\u{1EF9}')
}

/// The typeface of the interface.
/// Its file has the name of one of its weights, and all of them in it.
pub const SANS: Family = Family::Named("Archivo SemiBold, Segoe UI, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC");
pub const MONO: Family = Family::Named("Cascadia Code, SF Mono, Consolas, Liberation Mono");

/// Sizes of the interface, about 1.14 apart.
pub const T1: f32 = 12.0;
pub const T2: f32 = 13.0;
pub const T3: f32 = 14.0;
pub const T4: f32 = 16.0;
pub const T5: f32 = 19.0;
pub const T6: f32 = 24.0;
pub const T7: f32 = 32.0;

pub const NORMAL: f32 = 400.0;
/// Controls.
pub const FIRM: f32 = 560.0;
/// Headings.
pub const STRONG: f32 = 640.0;

/// A line of the interface.
pub const fn ui(size: f32, weight: f32) -> TextStyle {
    TextStyle { family: SANS, line_height: size * 1.45, ..TextStyle::new(size, weight) }
}

pub const fn heading(size: f32) -> TextStyle {
    TextStyle { family: SANS, line_height: size * 1.2, ..TextStyle::new(size, STRONG) }
}

/// With digits that are all as wide.
pub const fn numeral(size: f32, weight: f32) -> TextStyle {
    TextStyle { features: "'tnum' 1", ..ui(size, weight) }
}

/// A typeface for texts, as Rune names it.
pub fn family(face: &Face) -> Family {
    Family::try_intern(&face.family()).unwrap_or(Family::Named("Literata"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::FACES;
    use rune::text::measure;

    fn width(text: &str, family: &str, italic: bool) -> f32 {
        let style = TextStyle { family: Family::try_intern(family).unwrap(), italic, ..TextStyle::new(100.0, 400.0) };
        // The first time only asks for the font.
        measure(text, &[], style, None);
        measure(text, &[], style, None).0
    }

    #[test]
    fn every_typeface_has_its_own_letters() {
        register();
        for text in ["Then the lamp went out", "Đêm ấy trời đổ mưa", "Łódź, naïve", "Дождь", "Θάλασσα"]
        {
            let mut widths = Vec::new();
            for face in &FACES[..5] {
                load(face.family.split(',').next().unwrap());
                let own = width(text, face.family.split(',').next().unwrap(), false);
                assert_ne!(own, width(text, "No Such Font", false), "{text} in {}", face.name);
                assert_ne!(
                    own,
                    width(text, face.family.split(',').next().unwrap(), true),
                    "{text} in italics of {}",
                    face.name
                );
                widths.push(own.to_bits());
            }
            widths.sort_unstable();
            widths.dedup();
            assert_eq!(widths.len(), 5, "{text}");
        }
        assert_ne!(width("Notes", "Archivo SemiBold", false), width("Notes", "No Such Font", false));
    }
}
