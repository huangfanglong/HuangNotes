//! Typefaces for texts: those that come with the app, and fonts from the user's
//! computers, whose files are in the library.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A typeface that comes with the app.
#[derive(Debug, PartialEq)]
pub struct Included {
    /// How notes and settings call it.
    pub key: &'static str,
    pub name: &'static str,
    /// What Rune asks for, as a list like in CSS.
    pub family: &'static str,
    /// Makes typefaces look about as large as each other at the same size.
    pub scale: f32,
}

pub static FACES: [Included; 7] = [
    Included {
        key: "literata",
        name: "Literata",
        family: "Literata, Source Han Serif SC, Noto Serif CJK SC, SimSun, Yu Mincho",
        scale: 1.0,
    },
    Included {
        key: "source",
        name: "Source Serif",
        family: "Source Serif 4, Literata, Source Han Serif SC, Noto Serif CJK SC, SimSun, Yu Mincho",
        scale: 1.03,
    },
    Included {
        key: "garamond",
        name: "EB Garamond",
        family: "EB Garamond, Literata, Source Han Serif SC, Noto Serif CJK SC, SimSun, Yu Mincho",
        scale: 1.12,
    },
    Included {
        key: "gentium",
        name: "Gentium Book",
        family: "Gentium Book Plus, Literata, Source Han Serif SC, Noto Serif CJK SC, SimSun, Yu Mincho",
        scale: 1.05,
    },
    Included {
        key: "vollkorn",
        name: "Vollkorn",
        family: "Vollkorn, Literata, Source Han Serif SC, Noto Serif CJK SC, SimSun, Yu Mincho",
        scale: 1.04,
    },
    Included {
        key: "archivo",
        name: "Archivo",
        family: "Archivo SemiBold, Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC",
        scale: 0.95,
    },
    Included { key: "courier", name: "Courier", family: "Courier New, Courier, Literata, SimSun", scale: 1.0 },
];

/// One style of a font: a file in the library, and the weights it can show.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FontFile {
    pub file: String,
    pub weight: [f32; 2],
    pub italic: bool,
}

impl FontFile {
    fn usable(&self) -> bool {
        let hash = self.file.len() == 64 && self.file.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        hash && self.weight.iter().all(|w| (1.0..=1000.0).contains(w))
    }
}

/// A font of a computer. One without files can't be copied, and shows only where
/// it is installed.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnFace {
    pub name: String,
    pub scale: f32,
    /// Without serifs.
    pub sans: bool,
    /// Has loose accents but not the Vietnamese letters made with them. Those come
    /// from one of the included typefaces then.
    pub loose: bool,
    pub files: Vec<FontFile>,
}

/// Whole numbers without a dot, others as short as they are meant: 1.02, not
/// 1.0199999809265137.
pub fn number(n: f32) -> Value {
    let n = (f64::from(n) * 10_000.0).round() / 10_000.0;
    if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }
}

impl OwnFace {
    pub fn write(&self) -> Value {
        let files = self.files.iter();
        let files =
            files.map(|file| json!({ "file": file.file, "weight": file.weight.map(number), "italic": file.italic }));
        json!({
            "name": self.name,
            "scale": number(self.scale),
            "sans": self.sans,
            "loose": self.loose,
            "files": files.collect::<Vec<_>>(),
        })
    }
}

/// A font of this computer, before anything is set in it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Installed {
    pub name: String,
    /// Its name in its own script.
    pub native: Option<String>,
    pub scale: f32,
    pub sans: bool,
    pub loose: bool,
}

impl Installed {
    pub fn own(&self, files: Vec<FontFile>) -> OwnFace {
        OwnFace { name: self.name.clone(), scale: self.scale, sans: self.sans, loose: self.loose, files }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Included(&'static Included),
    Own(OwnFace),
}

impl Default for Face {
    fn default() -> Self {
        Self::Included(&FACES[0])
    }
}

impl Face {
    /// A typeface out of the library, unless this version can't make sense of it.
    pub fn read(value: &Value) -> Option<Self> {
        if let Value::String(key) = value {
            return FACES.iter().find(|face| face.key == key).map(Self::Included);
        }
        let name = value.get("name")?.as_str().filter(|name| !name.trim().is_empty())?;
        let scale = value.get("scale").and_then(Value::as_f64).map(|s| s as f32).filter(|s| (0.5..=2.0).contains(s));
        let flag = |name: &str| value.get(name).and_then(Value::as_bool).unwrap_or(false);
        let files = value.get("files").and_then(Value::as_array).into_iter().flatten();
        let files =
            files.filter_map(|file| serde_json::from_value(file.clone()).ok()).filter(FontFile::usable).collect();
        Some(Self::Own(OwnFace {
            name: name.into(),
            scale: scale.unwrap_or(1.0),
            sans: flag("sans"),
            loose: flag("loose"),
            files,
        }))
    }

    pub fn write(&self) -> Value {
        match self {
            Self::Included(face) => face.key.into(),
            Self::Own(face) => face.write(),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Included(face) => face.name,
            Self::Own(face) => &face.name,
        }
    }

    pub fn scale(&self) -> f32 {
        match self {
            Self::Included(face) => face.scale,
            Self::Own(face) => face.scale,
        }
    }

    /// The same typeface, whatever is known about its files.
    pub fn same(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Included(_), Self::Included(_)) | (Self::Own(_), Self::Own(_)))
            && self.name() == other.name()
    }

    /// What Rune asks for: the font itself, then what stands in for letters it lacks.
    pub fn family(&self) -> String {
        let face = match self {
            Self::Included(face) => return face.family.into(),
            Self::Own(face) => face,
        };
        let stand_in = &FACES[if face.sans { 5 } else { 0 }];
        let mut list = Vec::new();
        list.extend(crate::fonts::stored(&face.files).iter().map(|name| quoted(name)));
        // The font itself may be installed here as well, and is, where it has no files.
        list.push(quoted(&face.name));
        list.push(stand_in.family.into());
        list.join(", ")
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace(['"', '\\', '\n', '\r'], " "))
}

impl Serialize for Face {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.write().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Face {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::read(&Value::deserialize(d)?).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn typefaces_from_other_devices_are_read_with_care() {
        assert_eq!(Face::read(&json!("garamond")).unwrap().name(), "EB Garamond");
        assert_eq!(Face::read(&json!("comic")), None);
        assert_eq!(Face::read(&json!({ "name": " " })), None);
        let hash = "ab".repeat(32);
        let given = json!({ "name": "Calisto MT", "scale": 9, "sans": 1, "loose": true, "files": [
            { "file": hash, "weight": [400, 400], "italic": false }, { "file": "../x", "weight": [400, 400], "italic": false }] });
        let Some(Face::Own(face)) = Face::read(&given) else { panic!() };
        assert_eq!((face.scale, face.sans, face.loose, face.files.len()), (1.0, false, true, 1));
        assert_eq!(Face::read(&Face::Own(face.clone()).write()), Some(Face::Own(face)));

        // Written as it came, or a note would differ although nobody changed anything.
        let given = json!({ "name": "Georgia", "scale": 1.02, "sans": false, "loose": false,
            "files": [{ "file": hash, "weight": [400, 700], "italic": true }] });
        assert_eq!(Face::read(&given).unwrap().write().to_string(), given.to_string());
    }
}
