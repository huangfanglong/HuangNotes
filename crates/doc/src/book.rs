use std::io::Cursor;
use std::sync::LazyLock;

use image::ImageDecoder;
use image::metadata::Orientation;
use serde_json::Value;

use crate::outline::{is_blank, is_scene_break};
use crate::{children, node};

/// A manuscript put together for export.
#[derive(Clone, Debug, Default)]
pub struct Book {
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    /// BCP 47 tag, for example `en`, `vi` or `zh-Hans`.
    pub language: String,
    pub description: Option<String>,
    /// Hash of the cover image.
    pub cover: Option<String>,
    /// What stands between two scenes, for example `* * *`. Empty for a blank line.
    pub scene_break: String,
    pub sections: Vec<Section>,
}

/// A part, chapter or scene.
#[derive(Clone, Debug)]
pub struct Section {
    /// `None` for a scene that continues its chapter. A scene break comes
    /// before it unless it opens the chapter.
    pub title: Option<String>,
    /// 1 for a top-level part or chapter, 2 for one inside it, and so on.
    pub level: u8,
    pub doc: Value,
}

#[derive(Clone, Debug)]
pub struct MediaFile {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Where exporters get the files that figures point at.
pub trait MediaSource {
    fn load(&self, file: &str) -> Option<MediaFile>;
}

impl MediaSource for () {
    fn load(&self, _file: &str) -> Option<MediaFile> {
        None
    }
}

/// What an importer found in a file.
#[derive(Clone, Debug, Default)]
pub struct Imported {
    pub title: Option<String>,
    pub author: Option<String>,
    /// The title stood at the top of the text. It isn't in the sections any more.
    pub titled: bool,
    /// The line below it that names the author, which isn't in them either.
    pub signed: Option<String>,
    /// In reading order. Text before the first heading has an empty title.
    pub sections: Vec<ImportedSection>,
    pub media: Vec<ImportedMedia>,
}

#[derive(Clone, Debug)]
pub struct ImportedSection {
    pub title: String,
    /// 1 for the outermost heading.
    pub level: u8,
    /// Figures carry `import:<key>` in `file` until the caller stores the media.
    pub doc: Value,
}

#[derive(Clone, Debug)]
pub struct ImportedMedia {
    pub key: String,
    pub name: String,
    pub mime: Option<String>,
    pub source: ImportedSource,
}

#[derive(Clone, Debug)]
pub enum ImportedSource {
    Bytes(Vec<u8>),
    /// Named by the document but not contained in it.
    Url(String),
}

/// Media types and the extensions their files have, the usual one first.
const MEDIA_TYPES: &[(&str, &[&str])] = &[
    ("image/png", &["png"]),
    ("image/jpeg", &["jpg", "jpeg"]),
    ("image/gif", &["gif"]),
    ("image/webp", &["webp"]),
    ("image/avif", &["avif"]),
    ("image/svg+xml", &["svg"]),
    ("image/bmp", &["bmp"]),
    ("image/tiff", &["tif", "tiff"]),
    ("image/heic", &["heic", "heif"]),
    ("image/x-emf", &["emf"]),
    ("image/x-wmf", &["wmf"]),
    ("video/mp4", &["mp4", "m4v"]),
    ("video/webm", &["webm"]),
    ("video/quicktime", &["mov"]),
    ("video/ogg", &["ogv"]),
    ("audio/mpeg", &["mp3"]),
    ("audio/mp4", &["m4a", "aac"]),
    ("audio/ogg", &["ogg", "opus", "oga"]),
    ("audio/wav", &["wav"]),
    ("audio/flac", &["flac"]),
];

/// The media type of a file. The first bytes of a picture say what it is more
/// reliably than its name or the server it came from.
pub(crate) fn media_type(bytes: &[u8], declared: Option<&str>, name: &str) -> Option<String> {
    let known = |mime: &&str| MEDIA_TYPES.iter().any(|(known, _)| known == mime);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase());
    let named = || {
        let extension = extension.as_deref()?;
        MEDIA_TYPES.iter().find(|(_, all)| all.contains(&extension)).map(|(mime, _)| *mime)
    };
    picture_type(bytes).or(declared.filter(known)).or_else(named).map(str::to_owned)
}

fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    let at = |offset: usize, magic: &[u8]| bytes.get(offset..).is_some_and(|b| b.starts_with(magic));
    Some(match bytes {
        _ if at(0, b"\x89PNG") => "image/png",
        _ if at(0, b"\xff\xd8\xff") => "image/jpeg",
        _ if at(0, b"GIF8") => "image/gif",
        _ if at(0, b"RIFF") && at(8, b"WEBP") => "image/webp",
        _ if at(4, b"ftypavi") => "image/avif",
        _ if at(4, b"ftyphei") || at(4, b"ftypmif1") => "image/heic",
        _ if at(0, b"BM") => "image/bmp",
        _ if at(0, b"II*\0") || at(0, b"MM\0*") => "image/tiff",
        _ if at(40, b" EMF") => "image/x-emf",
        _ if at(0, b"\xd7\xcd\xc6\x9a") => "image/x-wmf",
        _ => return None,
    })
}

/// The usual extension of a media type, without the dot.
pub(crate) fn extension(mime: &str) -> &'static str {
    MEDIA_TYPES.iter().find(|(known, _)| *known == mime).map_or("bin", |(_, all)| all[0])
}

/// Width and height of a picture as it is shown, read from its header.
pub(crate) fn pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    // Cameras and phones store pictures lying on their side.
    let on_side = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH)
    );
    Some(if on_side { (height, width) } else { (width, height) })
}

/// A section with a title, or the first one, and those that continue it.
pub(crate) struct Chapter<'a> {
    pub title: Option<&'a str>,
    pub level: u8,
    /// Without blank lines at either end, and with a scene break between two
    /// sections.
    pub blocks: Vec<&'a Value>,
}

static SCENE_BREAK: LazyLock<Value> = LazyLock::new(|| node("horizontalRule", None, Vec::new()));

/// Words that exporters add, in the language of the book.
pub(crate) struct Labels {
    pub contents: &'static str,
    pub cover: &'static str,
    /// The length of a manuscript, with `{}` for the number.
    pub length: &'static str,
}

impl MediaFile {
    pub(crate) fn media_type(&self) -> String {
        media_type(&self.bytes, Some(&self.mime), &self.name).unwrap_or_else(|| self.mime.clone())
    }
}

impl Book {
    pub(crate) fn chapters(&self) -> Vec<Chapter<'_>> {
        let mut out: Vec<Chapter> = Vec::new();
        for section in &self.sections {
            let title = section.title.as_deref().map(str::trim).filter(|title| !title.is_empty());
            let mut blocks = children(&section.doc);
            while let [first, rest @ ..] = blocks
                && is_blank(first)
            {
                blocks = rest;
            }
            while let [rest @ .., last] = blocks
                && is_blank(last)
            {
                blocks = rest;
            }
            match out.last_mut().filter(|_| title.is_none()) {
                Some(chapter) => {
                    let breaks = |block: Option<&&Value>| block.is_none_or(|block| is_scene_break(block));
                    if !breaks(chapter.blocks.last()) && !breaks(blocks.first().as_ref()) {
                        chapter.blocks.push(&SCENE_BREAK);
                    }
                    chapter.blocks.extend(blocks);
                }
                None => {
                    let level = section.level.max(1);
                    out.push(Chapter { title, level, blocks: blocks.iter().collect() });
                }
            }
        }
        out.retain(|chapter| chapter.title.is_some() || !chapter.blocks.is_empty());
        out
    }

    /// How deep the titles go. Headings inside a section start below that.
    pub(crate) fn deepest_level(&self) -> u8 {
        self.sections.iter().map(|section| section.level).max().unwrap_or(1).max(1)
    }

    /// The language as a tag that is safe to write into a file.
    pub(crate) fn language_tag(&self) -> &str {
        let tag = self.language.trim();
        let valid = tag.starts_with(|c: char| c.is_ascii_alphabetic())
            && tag.len() <= 35
            && tag
                .split('-')
                .all(|part| (1..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphanumeric()));
        if valid { tag } else { "en" }
    }

    /// Whether the book is in the language or one of its variants.
    pub(crate) fn is_in(&self, language: &str) -> bool {
        self.language_tag().split('-').next().is_some_and(|tag| tag.eq_ignore_ascii_case(language))
    }

    pub(crate) fn is_traditional_chinese(&self) -> bool {
        let tag = self.language_tag().to_ascii_lowercase();
        self.is_in("zh") && ["hant", "tw", "hk", "mo"].iter().any(|part| tag.split('-').any(|t| t == *part))
    }

    pub(crate) fn labels(&self) -> Labels {
        let (contents, cover, length) = match self.language_tag().split('-').next().unwrap_or("") {
            "vi" => ("Mục lục", "Bìa", "khoảng {} từ"),
            "zh" if self.is_traditional_chinese() => ("目錄", "封面", "約 {} 字"),
            "zh" => ("目录", "封面", "约 {} 字"),
            "ja" => ("目次", "表紙", "約 {} 字"),
            "ko" => ("차례", "표지", "약 {}자"),
            "fr" => ("Table des matières", "Couverture", "environ {} mots"),
            "de" => ("Inhalt", "Umschlag", "etwa {} Wörter"),
            "es" => ("Índice", "Cubierta", "unas {} palabras"),
            _ => ("Contents", "Cover", "about {} words"),
        };
        Labels { contents, cover, length }
    }

    /// Replaces the `import:<key>` placeholders in a document.
    pub fn resolve_imports(doc: &mut Value, find: &dyn Fn(&str) -> Option<String>) {
        if let Some(file) = doc.pointer("/attrs/file").and_then(Value::as_str)
            && let Some(key) = file.strip_prefix("import:")
        {
            doc["attrs"]["file"] = find(key).map_or(Value::Null, Value::from);
        }
        if let Some(content) = doc.get_mut("content").and_then(Value::as_array_mut) {
            for child in content.iter_mut() {
                Self::resolve_imports(child, find);
            }
            // A figure whose file could not be stored has nothing left to show
            // unless it has a caption, which becomes a paragraph.
            for child in content.iter_mut() {
                if child["type"] == "figure" && child["attrs"]["file"].is_null() {
                    let caption = child.get("content").cloned();
                    *child = serde_json::json!({ "type": "paragraph" });
                    if let Some(caption) = caption {
                        child["content"] = caption;
                    }
                }
            }
        }
    }
}
