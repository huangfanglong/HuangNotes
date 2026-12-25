//! Fonts as their files describe them, for systems other than Windows.

use std::collections::BTreeMap;

use fontdb::{Database, FaceInfo, Source, Style as Slant};
use huangnotes_core::FontSource;
use ttf_parser::{Face, Tag};

use super::{Installed, Style, loose, sans, scale};

fn database() -> Database {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    fonts
}

pub fn list() -> Vec<Installed> {
    let fonts = database();
    // Its regular style tells how large a font looks.
    let special = |face: &FaceInfo| (face.style != Slant::Normal, face.weight.0.abs_diff(400));
    let mut families: BTreeMap<&str, &FaceInfo> = BTreeMap::new();
    for face in fonts.faces() {
        // A Mac hides the fonts of its own interface behind a dot.
        let Some((name, _)) = face.families.first().filter(|(name, _)| !name.starts_with('.')) else { continue };
        let best = families.entry(name).or_insert(face);
        if special(face) < special(best) {
            *best = face;
        }
    }
    let describe = |(name, face): (&str, &FaceInfo)| {
        let native = face.families.iter().map(|(name, _)| name).find(|n| !n.is_ascii() && *n != name).cloned();
        fonts.with_face_data(face.id, |data, index| {
            let font = Face::parse(data, index).ok()?;
            let has = |letter| font.glyph_index(letter).is_some();
            let class = font.raw_face().table(Tag::from_bytes(b"OS/2")).and_then(|t| t.get(32..34)).unwrap_or(&[0, 0]);
            // Fonts of signs have no letters.
            has('a').then(|| Installed {
                name: name.to_owned(),
                native,
                scale: scale(f64::from(font.x_height().unwrap_or(0)) / f64::from(font.units_per_em())),
                sans: sans(class[0], class[1]),
                loose: loose(has),
            })
        })?
    };
    families.into_iter().filter_map(describe).collect()
}

pub fn styles(name: &str) -> Vec<Style> {
    let fonts = database();
    let family = fonts.faces().filter(|face| face.families.first().is_some_and(|(n, _)| n == name));
    let style = |face: &FaceInfo| {
        let (Source::File(path) | Source::SharedFile(path, _)) = &face.source else { return None };
        let (weight, italic) = (face.weight.0, face.style != Slant::Normal);
        let source = FontSource { path: path.clone(), index: face.index, weight, italic };
        Some(Style { source, width: i32::from(face.stretch.to_number()) })
    };
    family.filter_map(style).collect()
}
