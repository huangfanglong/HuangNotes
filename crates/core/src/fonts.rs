//! Fonts that travel with the library. A typeface chosen from the fonts of a
//! computer names its files as a note names its pictures, so they are stored
//! once, sync encrypted, and a device without the font shows the same text.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::Result;
use crate::library::Library;

/// The setting with the typeface of all notes that have none of their own. It
/// follows the library to every device.
pub(crate) const SETTING: &str = "typeface";

/// One style of a font on this computer. A file can hold several fonts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontSource {
    pub path: PathBuf,
    pub index: u32,
    pub weight: u16,
    pub italic: bool,
}

/// One style of a typeface in the library.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontFile {
    pub file: String,
    /// The lightest and the heaviest it can show. The same twice for most fonts.
    pub weight: [u16; 2],
    pub italic: bool,
}

impl Library {
    /// Takes the styles of a font into the library. Nothing comes back when the
    /// font can't be read or its maker doesn't let it out of the computer.
    pub fn add_font(&self, name: &str, styles: &[FontSource]) -> Result<Vec<FontFile>> {
        let mut out = Vec::new();
        for style in styles {
            let Some((bytes, weight)) = read(&style.path, style.index) else { return Ok(Vec::new()) };
            let kind = if bytes.starts_with(b"OTTO") { "otf" } else { "ttf" };
            let slant = if style.italic { " italic" } else { "" };
            let file = self.add_file(&format!("{name} {}{slant}.{kind}", style.weight), &bytes)?;
            out.push(FontFile { file: file.hash, weight: weight.unwrap_or([style.weight; 2]), italic: style.italic });
        }
        Ok(out)
    }

    /// Typefaces with files of their own that notes or the settings use.
    pub fn fonts(&self) -> Result<Vec<Value>> {
        const USERS: &str =
            "SELECT u.owner FROM files f JOIN file_uses u ON u.hash = f.hash WHERE f.mime LIKE 'font/%'";
        let db = self.read()?;
        let mut query = db.prepare(&format!(
            "SELECT json_extract(meta, '$.look.face') FROM notes WHERE id IN ({USERS})
             UNION SELECT value FROM settings WHERE key = ?"
        ))?;
        let named = query.query_map([SETTING], |r| r.get::<_, Option<String>>(0))?;
        let mut faces: Vec<Value> = Vec::new();
        for face in named {
            faces.extend(face?.and_then(|f| serde_json::from_str(&f).ok()));
        }
        // A sketch names those of its texts in its content. One that is locked or
        // can't be read is no reason to have none at all.
        let mut query = db.prepare(&format!(
            "SELECT c.note_id, c.body, c.sealed FROM contents c JOIN notes n ON n.id = c.note_id
             WHERE n.kind = 'sketch' AND n.id IN ({USERS})"
        ))?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let (id, body, sealed): (String, Vec<u8>, bool) = (row.get(0)?, row.get(1)?, row.get(2)?);
            if let Ok(content) = self.open_body(&id, &body, sealed) {
                faces.extend(content.get("fonts").and_then(Value::as_array).into_iter().flatten().cloned());
            }
        }
        let mut out: Vec<Value> = Vec::new();
        for face in faces {
            if !files(&face).is_empty() && !out.contains(&face) {
                out.push(face);
            }
        }
        Ok(out)
    }
}

/// The files a typeface names. The ones that come with the app name none.
pub(crate) fn files(face: &Value) -> Vec<String> {
    let list = face.get("files").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|f| f.get("file")?.as_str()).map(str::to_owned).collect()
}

/// Fonts are no secret, so one of a protected note stays readable. Otherwise
/// every other note with it would have to be unlocked as well.
pub(crate) fn is_font(db: &Connection, hash: &str) -> Result<bool> {
    Ok(db.prepare_cached("SELECT 1 FROM files WHERE hash = ? AND mime LIKE 'font/%'")?.exists([hash])?)
}

/// A font as a file of its own, and the weights it covers if it is variable.
fn read(path: &Path, index: u32) -> Option<(Vec<u8>, Option<[u16; 2]>)> {
    let bytes = std::fs::read(path).ok()?;
    let font = Font::open(&bytes, index)?;
    if !font.may_travel() {
        return None;
    }
    let weights = font.weights();
    let alone = if bytes.starts_with(b"ttcf") { font.alone() } else { bytes };
    Some((alone, weights))
}

/// The tables of an OpenType font. Whatever a broken file claims, nothing
/// outside of it is read.
struct Font<'a> {
    version: &'a [u8],
    tables: Vec<(&'a [u8], &'a [u8])>,
}

impl<'a> Font<'a> {
    fn open(all: &'a [u8], index: u32) -> Option<Self> {
        // A collection begins with the places of its fonts.
        let start = if all.starts_with(b"ttcf") {
            if index >= long(all, 8)? {
                return None;
            }
            long(all, 12 + 4 * index as usize)? as usize
        } else {
            0
        };
        let version = all.get(start..start + 4)?;
        if !matches!(version, b"\0\x01\0\0" | b"OTTO" | b"true") {
            return None;
        }
        let tables = (0..usize::from(short(all, start + 4)?))
            .map(|i| {
                let at = start + 12 + 16 * i;
                let (offset, len) = (long(all, at + 8)? as usize, long(all, at + 12)? as usize);
                Some((all.get(at..at + 4)?, all.get(offset..offset.checked_add(len)?)?))
            })
            .collect::<Option<_>>()?;
        Some(Self { version, tables })
    }

    fn table(&self, tag: &[u8; 4]) -> Option<&'a [u8]> {
        self.tables.iter().find(|(name, _)| name == tag).map(|(_, data)| *data)
    }

    /// Whether the maker lets the font go along with a document that is edited
    /// elsewhere. Word goes by the same mark when it embeds fonts.
    fn may_travel(&self) -> bool {
        const EDITABLE: u16 = 8;
        const RESTRICTED: u16 = 2 | 4;
        const BITMAPS_ONLY: u16 = 0x200;
        match self.table(b"OS/2").and_then(|t| short(t, 8)) {
            Some(rights) => (rights & EDITABLE != 0 || rights & RESTRICTED == 0) && rights & BITMAPS_ONLY == 0,
            None => false,
        }
    }

    fn weights(&self) -> Option<[u16; 2]> {
        let axes = self.table(b"fvar")?;
        let (start, count, size) = (short(axes, 4)?, short(axes, 8)?, short(axes, 10)?);
        let at = (0..usize::from(count))
            .map(|i| usize::from(start) + i * usize::from(size))
            .find(|at| axes.get(*at..at + 4) == Some(b"wght"))?;
        // Numbers with 16 bits before and 16 after the point.
        Some([short(axes, at + 4)?, short(axes, at + 12)?])
    }

    /// Browsers can't take one font out of a collection, so it gets a file with
    /// just its tables.
    fn alone(&self) -> Vec<u8> {
        let count = self.tables.len() as u16;
        let step = count.max(1).ilog2() as u16;
        let search = 16u16 << step;
        let mut out = self.version.to_vec();
        for number in [count, search, step, (count * 16).saturating_sub(search)] {
            out.extend(number.to_be_bytes());
        }
        let mut offset = 12 + 16 * self.tables.len();
        for (tag, data) in &self.tables {
            out.extend(*tag);
            for number in [checksum(data), offset as u32, data.len() as u32] {
                out.extend(number.to_be_bytes());
            }
            offset += data.len().next_multiple_of(4);
        }
        for (_, data) in &self.tables {
            out.extend(*data);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        out
    }
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum, chunk| {
        let mut four = [0; 4];
        four[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(four))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::library::testing::*;
    use crate::{NewNote, ROOT};
    use serde_json::json;

    /// A font with nothing to draw, but with everything that is read here.
    pub fn font(rights: u16, weights: Option<[u16; 2]>, mark: &[u8]) -> Vec<u8> {
        let mut os2 = vec![0; 78];
        os2[8..10].copy_from_slice(&rights.to_be_bytes());
        let mut tables: Vec<(&[u8], Vec<u8>)> = vec![(b"OS/2", os2)];
        if let Some([from, to]) = weights {
            let mut axes = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 20];
            axes.extend(b"wght");
            for number in [from, 400, to] {
                axes.extend((u32::from(number) << 16).to_be_bytes());
            }
            axes.extend([0; 4]);
            tables.push((b"fvar", axes));
        }
        tables.push((b"mark", mark.to_vec()));
        let tables = tables.iter().map(|(tag, data)| (*tag, data.as_slice())).collect();
        Font { version: b"\0\x01\0\0", tables }.alone()
    }

    /// Puts fonts into one file, one after the other.
    fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"ttcf\0\x01\0\0".to_vec();
        out.extend((fonts.len() as u32).to_be_bytes());
        let mut start = 12 + 4 * fonts.len();
        for font in fonts {
            out.extend((start as u32).to_be_bytes());
            start += font.len();
        }
        for font in fonts {
            let base = out.len() as u32;
            let mut font = font.clone();
            for i in 0..usize::from(short(&font, 4).unwrap()) {
                let at = 12 + 16 * i + 8;
                let moved = long(&font, at).unwrap() + base;
                font[at..at + 4].copy_from_slice(&moved.to_be_bytes());
            }
            out.extend(font);
        }
        out
    }

    fn style(dir: &Path, name: &str, bytes: &[u8], index: u32, weight: u16, italic: bool) -> FontSource {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        FontSource { path, index, weight, italic }
    }

    #[test]
    fn takes_a_font_along() {
        let lib = library();
        let dir = lib.dir.path();
        let both = collection(&[font(8, None, b"regular"), font(8, None, b"bold!")]);
        let files = lib
            .add_font(
                "Harbour",
                &[
                    style(dir, "both.ttc", &both, 0, 400, false),
                    style(dir, "both.ttc", &both, 1, 700, false),
                    style(dir, "slanted.ttf", &font(0, Some([200, 900]), b"slanted"), 0, 400, true),
                ],
            )
            .unwrap();
        assert_eq!(
            files.iter().map(|f| (f.weight, f.italic)).collect::<Vec<_>>(),
            [([400, 400], false), ([700, 700], false), ([200, 900], true)]
        );
        // Each font of a collection is a file of its own now.
        let bold = lib.open_file(&files[1].file).unwrap().read_all().unwrap();
        assert_eq!(bold, font(8, None, b"bold!"));
        let info = lib.file(&files[1].file).unwrap().unwrap();
        assert_eq!((info.name.as_str(), info.mime.as_str()), ("Harbour 700.ttf", "font/ttf"));
    }

    #[test]
    fn leaves_fonts_that_must_not_travel() {
        let lib = library();
        let dir = lib.dir.path();
        for (rights, travels) in [(0, true), (8, true), (2, false), (4, false), (4 | 8, true), (0x208, false)] {
            let styles = [style(dir, "one.ttf", &font(rights, None, b"x"), 0, 400, false)];
            assert_eq!(!lib.add_font("One", &styles).unwrap().is_empty(), travels, "{rights}");
        }
        // One style that has to stay keeps the others.
        let mixed = [
            style(dir, "free.ttf", &font(0, None, b"free"), 0, 400, false),
            style(dir, "not.ttf", &font(2, None, b"not"), 0, 700, false),
        ];
        assert!(lib.add_font("Mixed", &mixed).unwrap().is_empty());
        assert!(lib.add_font("Gone", &[style(dir, "gone.ttf", b"no font", 0, 400, false)]).unwrap().is_empty());
    }

    #[test]
    fn survives_broken_fonts() {
        let whole = collection(&[font(8, Some([100, 900]), b"regular"), font(8, None, b"bold")]);
        for end in 0..whole.len() {
            for index in 0..3 {
                if let Some(font) = Font::open(&whole[..end], index) {
                    font.may_travel();
                    font.weights();
                    font.alone();
                }
            }
        }
        let mut wild = whole.clone();
        for at in 0..wild.len() {
            let before = std::mem::replace(&mut wild[at], 0xff);
            if let Some(font) = Font::open(&wild, 0) {
                font.may_travel();
                font.weights();
            }
            wild[at] = before;
        }
    }

    #[test]
    fn knows_which_notes_use_a_font() {
        let lib = library();
        let path = style(lib.dir.path(), "one.ttf", &font(0, None, b"x"), 0, 400, false);
        let files = lib.add_font("One", std::slice::from_ref(&path)).unwrap();
        let face = json!({ "name": "One", "scale": 1.1, "files": files });
        let uses = || {
            let db = lib.read().unwrap();
            // The id of a note is random, so it can't be sorted by.
            let mut query = db.prepare("SELECT owner FROM file_uses ORDER BY owner LIKE 'setting %'").unwrap();
            query.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect::<Vec<_>>()
        };
        assert!(lib.fonts().unwrap().is_empty());

        let id = lib.add(ROOT, "Letter");
        let set = |look: Value| lib.set_meta(&id, json!({ "look": look }).as_object().unwrap()).unwrap();
        set(json!({ "face": face, "size": 21 }));
        lib.set_setting(SETTING, &face).unwrap();
        assert_eq!(uses(), [id.clone(), "setting typeface".into()]);
        // Both use the same one, so it is listed once.
        assert_eq!(lib.fonts().unwrap(), [face]);

        // A version of the text has nothing to do with how it is set.
        lib.keep(&id, "First").unwrap();
        assert_eq!(uses().len(), 2);

        set(json!({ "face": "garamond" }));
        lib.set_setting(SETTING, &"literata".into()).unwrap();
        assert!(uses().is_empty());
        assert!(lib.fonts().unwrap().is_empty());
    }

    #[test]
    fn a_sketch_names_the_fonts_of_its_texts() {
        let lib = library();
        let face = |name: &str| {
            let path = style(lib.dir.path(), "one.ttf", &font(0, None, name.as_bytes()), 0, 400, false);
            json!({ "name": name, "scale": 1, "files": lib.add_font(name, &[path]).unwrap() })
        };
        let (hand, print) = (face("Hand"), face("Print"));
        let drawn = |faces: &[&Value]| {
            let files: Vec<String> = faces.iter().flat_map(|f| files(f)).collect();
            json!({ "type": "sketch", "elements": [], "fonts": faces, "files": files })
        };
        let add = |faces: &[&Value]| {
            let note = NewNote {
                parent: ROOT.into(),
                kind: "sketch".into(),
                content: Some(drawn(faces)),
                ..NewNote::default()
            };
            lib.create(note).unwrap()
        };
        let plan = add(&[&hand, &print]);
        let secret = add(&[&hand]);
        assert_eq!(lib.fonts().unwrap(), [hand.clone(), print.clone()]);

        // An older version is drawn with the fonts it had.
        lib.keep(&plan, "First").unwrap();
        lib.save(&plan, drawn(&[&hand]), lib.note(&plan).unwrap().hash.as_deref(), None).unwrap();
        assert_eq!(lib.fonts().unwrap(), std::slice::from_ref(&hand));
        let users = |face: &Value| {
            let db = lib.read().unwrap();
            db.query_row("SELECT COUNT(*) FROM file_uses WHERE hash = ?", [&files(face)[0]], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!((users(&hand), users(&print)), (3, 1));

        // One that is locked keeps its fonts for itself, not those of the others.
        lib.set_password("a long password").unwrap();
        lib.protect(&secret, true, false).unwrap();
        lib.lock().unwrap();
        assert_eq!(lib.fonts().unwrap(), [hand]);
    }
}
