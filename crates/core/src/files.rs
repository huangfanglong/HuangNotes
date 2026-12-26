//! Pictures, videos and other files. Each is stored once under the hash of its
//! bytes, outside the database.

use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageDecoder, ImageReader};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::content::UNKNOWN;
use crate::crypto::SealedFile;
use crate::error::{Error, Result};
use crate::fonts::is_font;
use crate::ids::{now_ms, random_name};
use crate::library::{Entity, Library, Write};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub hash: String,
    pub size: u64,
    pub mime: String,
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub animated: bool,
    /// The bytes are on this device.
    pub here: bool,
    #[serde(skip)]
    pub(crate) sealed: bool,
}

impl FileInfo {
    /// Stored encrypted because only protected notes use it.
    pub fn is_sealed(&self) -> bool {
        self.sealed
    }
}

const COLUMNS: &str = "hash, size, mime, name, width, height, animated, here, sealed";

fn info(r: &rusqlite::Row) -> rusqlite::Result<FileInfo> {
    Ok(FileInfo {
        hash: r.get(0)?,
        size: r.get::<_, i64>(1)? as u64,
        mime: r.get(2)?,
        name: r.get(3)?,
        width: r.get(4)?,
        height: r.get(5)?,
        animated: r.get(6)?,
        here: r.get(7)?,
        sealed: r.get(8)?,
    })
}

pub(crate) fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn plain_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join("files").join(&hash[..2]).join(hash)
}

fn sealed_path(dir: &Path, hash: &str) -> PathBuf {
    plain_path(dir, hash).with_extension("sealed")
}

/// A file being added piece by piece.
pub struct Upload {
    lib: Library,
    name: String,
    path: PathBuf,
    file: File,
    hash: blake3::Hasher,
    size: u64,
}

impl Upload {
    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.file.write_all(bytes)?;
        self.hash.update(bytes);
        self.size += bytes.len() as u64;
        Ok(())
    }

    pub fn finish(self) -> Result<FileInfo> {
        self.file.sync_all()?;
        let hash = self.hash.finalize().to_hex().to_string();
        let found = inspect(&self.path, &self.name)?;
        let to = plain_path(self.lib.dir(), &hash);
        fs::create_dir_all(to.parent().unwrap_or(self.lib.dir()))?;
        self.lib.write(|w| {
            // In here, so that the same file isn't cleared away at this moment.
            if file(&w.tx, &hash)?.is_some_and(|known| known.sealed) {
                // Already here for a protected note. The new use is a plain one.
                fs::rename(&self.path, &to)?;
                let _ = fs::remove_file(sealed_path(self.lib.dir(), &hash));
            } else if to.exists() {
                fs::remove_file(&self.path)?;
            } else {
                fs::rename(&self.path, &to)?;
            }
            w.tx.execute(
                "INSERT INTO files (hash, size, mime, name, width, height, animated, created_at, here, clock)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?)
                 ON CONFLICT DO UPDATE SET here = 1, sealed = 0, unused_since = NULL",
                params![
                    hash,
                    self.size as i64,
                    found.mime,
                    self.name,
                    found.width,
                    found.height,
                    found.animated,
                    now_ms(),
                    w.stamp()
                ],
            )?;
            w.mark(Entity::File, &hash)
        })?;
        self.lib.file(&hash)?.ok_or(Error::NoSuchNote)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        // Gone already when the upload finished.
        let _ = fs::remove_file(&self.path);
    }
}

/// An open file, whatever its form on disk.
pub struct OpenFile {
    pub info: FileInfo,
    source: Source,
}

enum Source {
    Plain(File),
    Sealed(SealedFile),
}

impl OpenFile {
    pub fn read(&mut self, start: u64, len: usize) -> Result<Vec<u8>> {
        match &mut self.source {
            Source::Sealed(file) => file.read(start, len),
            Source::Plain(file) => {
                let len = (len as u64).min(self.info.size.saturating_sub(start));
                let mut out = Vec::with_capacity(len as usize);
                file.seek(SeekFrom::Start(start))?;
                file.take(len).read_to_end(&mut out)?;
                Ok(out)
            }
        }
    }

    pub fn read_all(&mut self) -> Result<Vec<u8>> {
        self.read(0, self.info.size as usize)
    }
}

impl Library {
    pub fn upload(&self, name: &str) -> Result<Upload> {
        let path = self.dir().join("files").join(format!("partial-{}", random_name(12)));
        Ok(Upload {
            lib: self.clone(),
            name: clean_name(name),
            file: File::create(&path)?,
            path,
            hash: blake3::Hasher::new(),
            size: 0,
        })
    }

    pub fn add_file(&self, name: &str, bytes: &[u8]) -> Result<FileInfo> {
        let mut upload = self.upload(name)?;
        upload.write(bytes)?;
        upload.finish()
    }

    pub fn add_file_from(&self, path: &Path) -> Result<FileInfo> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut upload = self.upload(&name)?;
        let mut file = File::open(path)?;
        let mut chunk = vec![0; 1 << 20];
        loop {
            match file.read(&mut chunk)? {
                0 => return upload.finish(),
                n => upload.write(&chunk[..n])?,
            }
        }
    }

    pub fn file(&self, hash: &str) -> Result<Option<FileInfo>> {
        file(&*self.read()?, hash)
    }

    pub fn open_file(&self, hash: &str) -> Result<OpenFile> {
        let missing = || Error::invalid("That file isn't in the library.");
        if !valid_hash(hash) {
            return Err(missing());
        }
        let info = self.file(hash)?.ok_or_else(missing)?;
        if !info.here {
            return Err(Error::invalid("That file hasn't arrived on this device yet."));
        }
        let source = if info.sealed {
            let key = self.key().ok_or(Error::Locked)?.derive("files");
            Source::Sealed(key.open_file(&sealed_path(self.dir(), hash))?)
        } else {
            Source::Plain(File::open(plain_path(self.dir(), hash))?)
        };
        Ok(OpenFile { info, source })
    }

    /// A picture no wider than `width`. Animations and pictures that are small
    /// enough come back as they are, as `None`.
    pub fn thumbnail(&self, hash: &str, width: u32) -> Result<Option<(Vec<u8>, &'static str)>> {
        // A few sizes only, so that the cache can't grow without end.
        let width = [160, 480, 960, 1920].into_iter().find(|w| *w >= width).unwrap_or(1920);
        let mut file = self.open_file(hash)?;
        let info = &file.info;
        if info.animated || info.width.is_none_or(|w| w <= width) {
            return Ok(None);
        }
        let cache = self.dir().join("thumbnails");
        let sealed = info.sealed;
        let jpeg = cache.join(format!("{hash}-{width}.jpg"));
        let png = cache.join(format!("{hash}-{width}.png"));
        for (path, mime) in [(&jpeg, "image/jpeg"), (&png, "image/png")] {
            if let Ok(bytes) = fs::read(path) {
                return Ok(Some((bytes, mime)));
            }
        }
        let Some(picture) = decode(&file.read_all()?) else { return Ok(None) };
        let small = picture.thumbnail(width, u32::MAX);
        let mut out = Vec::new();
        let (path, mime) = if small.color().has_alpha() {
            small.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).map_err(unreadable)?;
            (png, "image/png")
        } else {
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 84);
            small.to_rgb8().write_with_encoder(encoder).map_err(unreadable)?;
            (jpeg, "image/jpeg")
        };
        // Nothing readable about a protected picture is left on the disk.
        if !sealed {
            fs::create_dir_all(&cache)?;
            let partial = cache.join(format!("partial-{}", random_name(12)));
            fs::write(&partial, &out)?;
            fs::rename(&partial, path)?;
        }
        Ok(Some((out, mime)))
    }

    /// Stores a file that arrived from another device.
    pub(crate) fn receive_file(&self, hash: &str, partial: &Path, sealed: bool) -> Result<()> {
        let to = if sealed { sealed_path(self.dir(), hash) } else { plain_path(self.dir(), hash) };
        fs::create_dir_all(to.parent().unwrap_or(self.dir()))?;
        fs::rename(partial, &to)?;
        self.write_from(Some(0), |w| {
            w.tx.execute("UPDATE files SET here = 1, sealed = ? WHERE hash = ?", params![sealed, hash])?;
            let owners: Vec<String> =
                w.tx.prepare("SELECT owner FROM file_uses WHERE hash = ? AND owner NOT LIKE 'revision %'")?
                    .query_map([hash], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
            for owner in owners {
                match owner.strip_prefix("setting ") {
                    Some(key) => w.changed_setting(key),
                    None => w.changed_note(&owner),
                }
            }
            Ok(())
        })
    }

    /// Notes since when nothing shows a file, and which are shown again.
    pub(crate) fn mark_unused_files(&self) -> Result<()> {
        self.maintain(|db| {
            // While it isn't known what a locked note shows, any file may be in use.
            db.execute(
                "UPDATE files SET unused_since = ? WHERE unused_since IS NULL
                   AND NOT EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = files.hash)
                   AND NOT EXISTS(SELECT 1 FROM file_uses WHERE hash = ?)",
                params![now_ms(), UNKNOWN],
            )?;
            db.execute(
                "UPDATE files SET unused_since = NULL WHERE unused_since IS NOT NULL
                   AND EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = files.hash)",
                [],
            )?;
            Ok(())
        })
    }

    /// Deletes files from this device that nothing has shown for a month. Until
    /// then an edit that is undone finds them, and so does another device whose
    /// notes still show them.
    pub fn clear_unused_files(&self) -> Result<()> {
        self.mark_unused_files()?;
        let old: Vec<FileInfo> = self
            .read()?
            .prepare(&format!(
                "SELECT {COLUMNS} FROM files WHERE here = 1 AND unused_since < ?
                   AND NOT EXISTS(SELECT 1 FROM file_uses WHERE hash = ?)"
            ))?
            .query_map(params![now_ms() - 30 * 86_400_000, UNKNOWN], info)?
            .collect::<Result<_, _>>()?;
        for file in old {
            self.write(|w| {
                let unused = w.tx.execute(
                    "UPDATE files SET here = 0 WHERE hash = ?1 AND NOT EXISTS(SELECT 1 FROM file_uses WHERE hash = ?1)",
                    [&file.hash],
                )?;
                if unused > 0 {
                    remove_thumbnails(self.dir(), &file.hash);
                    // Left behind, it would only take up room.
                    let _ = fs::remove_file(self.stored_file(&file));
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// The file as it is stored, for sending it on.
    pub(crate) fn stored_file(&self, info: &FileInfo) -> PathBuf {
        if info.sealed { sealed_path(self.dir(), &info.hash) } else { plain_path(self.dir(), &info.hash) }
    }
}

pub(crate) fn file(db: &Connection, hash: &str) -> Result<Option<FileInfo>> {
    Ok(db.prepare_cached(&format!("SELECT {COLUMNS} FROM files WHERE hash = ?"))?.query_row([hash], info).optional()?)
}

impl Write<'_> {
    /// Encrypts files that only protected notes use, and decrypts files that
    /// an open note uses.
    pub fn reseal_files(&self, hashes: &[String]) -> Result<()> {
        let key = self.lib.key().ok_or(Error::Locked)?.derive("files");
        let dir = self.lib.dir();
        for hash in hashes {
            let Some(info) = file(&self.tx, hash)?.filter(|f| f.here) else { continue };
            if is_font(&self.tx, hash)? {
                continue;
            }
            let open_use: bool = self.tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM file_uses u
                   LEFT JOIN revisions r ON u.owner = 'revision ' || r.id
                   JOIN notes n ON n.id = COALESCE(r.note_id, u.owner)
                 WHERE u.hash = ? AND n.protected = 0 AND n.purged = 0)",
                [hash],
                |r| r.get(0),
            )?;
            let (plain, sealed) = (plain_path(dir, hash), sealed_path(dir, hash));
            if open_use == !info.sealed {
                continue;
            }
            if open_use {
                let mut file = key.open_file(&sealed)?;
                let mut out = File::create(&plain)?;
                let mut at = 0;
                while at < file.len {
                    let bytes = file.read(at, 1 << 20)?;
                    out.write_all(&bytes)?;
                    at += bytes.len() as u64;
                }
                out.sync_all()?;
            } else {
                SealedFile::write(key.first(), File::open(&plain)?, info.size, &sealed)?;
                remove_thumbnails(dir, hash);
            }
            self.tx.execute("UPDATE files SET sealed = ? WHERE hash = ?", params![!open_use, hash])?;
            // The database row is not committed yet, but losing power between
            // the two would only leave a second copy behind, not a hole.
            let _ = fs::remove_file(if open_use { sealed } else { plain });
        }
        Ok(())
    }
}

fn remove_thumbnails(dir: &Path, hash: &str) {
    for width in [160, 480, 960, 1920] {
        for kind in ["jpg", "png"] {
            let _ = fs::remove_file(dir.join("thumbnails").join(format!("{hash}-{width}.{kind}")));
        }
    }
}

fn unreadable(e: image::ImageError) -> Error {
    Error::invalid(format!("The picture couldn't be read ({e})."))
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    Some(picture)
}

fn clean_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let clean: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    if clean.is_empty() { "file".into() } else { clean }
}

struct Inspected {
    mime: String,
    width: Option<u32>,
    height: Option<u32>,
    animated: bool,
}

/// Tells what a file is from its first bytes; the name only helps with formats
/// that have no signature.
fn inspect(path: &Path, name: &str) -> Result<Inspected> {
    let mut head = vec![0; 1 << 20];
    let mut file = File::open(path)?;
    let mut len = 0;
    while len < head.len() {
        match file.read(&mut head[len..])? {
            0 => break,
            n => len += n,
        }
    }
    head.truncate(len);
    let mime = sniff(&head, name);
    let mut out = Inspected { mime: mime.into(), width: None, height: None, animated: false };
    if mime.starts_with("image/") {
        out.animated = animated(&head, mime);
        // The size usually stands in the first megabyte, but a camera may put a
        // large preview before it.
        let size = dimensions(&head).or_else(|| fs::read(path).ok().and_then(|all| dimensions(&all)));
        (out.width, out.height) = size.map_or((None, None), |(w, h)| (Some(w), Some(h)));
    }
    Ok(out)
}

fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    use image::metadata::Orientation::*;
    match decoder.orientation() {
        Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) => Some((h, w)),
        _ => Some((w, h)),
    }
}

fn sniff(head: &[u8], name: &str) -> &'static str {
    let at = |i: usize, s: &[u8]| head.get(i..i + s.len()) == Some(s);
    match () {
        _ if at(0, b"\x89PNG\r\n\x1a\n") => "image/png",
        _ if at(0, b"\xff\xd8\xff") => "image/jpeg",
        _ if at(0, b"GIF8") => "image/gif",
        _ if at(0, b"RIFF") && at(8, b"WEBP") => "image/webp",
        _ if at(0, b"RIFF") && at(8, b"WAVE") => "audio/wav",
        _ if at(4, b"ftypavif") || at(4, b"ftypavis") => "image/avif",
        _ if at(4, b"ftypqt") => "video/quicktime",
        _ if at(4, b"ftypM4A") => "audio/mp4",
        _ if at(4, b"ftyp") => "video/mp4",
        _ if at(0, b"\x1a\x45\xdf\xa3") => "video/webm",
        _ if at(0, b"OggS") => "audio/ogg",
        _ if at(0, b"fLaC") => "audio/flac",
        _ if at(0, b"ID3") || at(0, b"\xff\xfb") || at(0, b"\xff\xf3") => "audio/mpeg",
        _ if at(0, b"%PDF-") => "application/pdf",
        _ if at(0, b"OTTO") => "font/otf",
        _ if at(0, b"\0\x01\0\0") || at(0, b"true\0") => "font/ttf",
        _ => match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
            "svg" if head.windows(4).any(|w| w == b"<svg") => "image/svg+xml",
            "txt" | "md" | "csv" => "text/plain",
            _ => "application/octet-stream",
        },
    }
}

fn animated(head: &[u8], mime: &str) -> bool {
    let has = |mark: &[u8]| head.windows(mark.len()).any(|w| w == mark);
    match mime {
        // The animation flag of the extended header.
        "image/webp" => head.get(12..16) == Some(b"VP8X") && head.get(20).is_some_and(|f| f & 2 != 0),
        "image/gif" => gif_frames(head) > 1,
        "image/png" => has(b"acTL"),
        "image/avif" => head.get(8..12) == Some(b"avis"),
        _ => false,
    }
}

/// Counts frames by stepping over blocks, up to two.
fn gif_frames(bytes: &[u8]) -> u32 {
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0usize };
    let Some(&flags) = bytes.get(10) else { return 0 };
    let mut at = 13 + table(flags);
    let mut frames = 0;
    let skip_blocks = |mut at: usize| {
        while let Some(&n) = bytes.get(at) {
            at += n as usize + 1;
            if n == 0 {
                break;
            }
        }
        at
    };
    while frames < 2 {
        match bytes.get(at) {
            Some(0x21) => at = skip_blocks(at + 2),
            Some(0x2C) => {
                frames += 1;
                let Some(&flags) = bytes.get(at + 9) else { break };
                at = skip_blocks(at + 11 + table(flags));
            }
            _ => break,
        }
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::*;
    use image::{Frame, RgbImage, RgbaImage};

    #[test]
    fn unused_files_leave_the_disk_after_a_month() {
        let lib = library();
        let id = lib.add(crate::ROOT, "One");
        let file = lib.add_file("harbour.png", &picture(300, 200)).unwrap();
        let show = |cover: serde_json::Value| {
            lib.set_meta(&id, serde_json::json!({ "cover": cover }).as_object().unwrap()).unwrap();
        };
        let path = plain_path(lib.dir(), &file.hash);
        let later = |days: i64| {
            let sql = format!("UPDATE files SET unused_since = unused_since - {}", days * 86_400_000);
            lib.maintain(|db| Ok(db.execute(&sql, [])?)).unwrap();
            lib.clear_unused_files().unwrap();
        };
        show(file.hash.clone().into());
        lib.thumbnail(&file.hash, 160).unwrap().unwrap();
        later(40);
        show(serde_json::Value::Null);
        later(0);
        later(29);
        assert!(path.exists(), "an edit can still be undone");
        // Shown again, it starts over.
        show(file.hash.clone().into());
        later(0);
        show(serde_json::Value::Null);
        later(0);
        later(29);
        assert!(path.exists());
        later(2);
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(lib.dir().join("thumbnails")).unwrap().count(), 0);
        assert!(!lib.file(&file.hash).unwrap().unwrap().here);
        assert_eq!(lib.totals().unwrap().files, 0);

        // The same picture can be added again.
        lib.add_file("harbour.png", &picture(300, 200)).unwrap();
        assert!(path.exists() && lib.file(&file.hash).unwrap().unwrap().here);
    }

    fn picture(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        RgbImage::from_fn(width, height, |x, y| image::Rgb([x as u8, y as u8, 90]))
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn gif(frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            for i in 0..frames {
                let shade = image::Rgba([i as u8 * 90, 10, 10, 255]);
                encoder.encode_frame(Frame::new(RgbaImage::from_pixel(8, 6, shade))).unwrap();
            }
        }
        out
    }

    #[test]
    fn stores_a_file_once() {
        let lib = library();
        let a = lib.add_file("C:\\pictures\\harbour.png", &picture(30, 20)).unwrap();
        let b = lib.add_file("copy.png", &picture(30, 20)).unwrap();
        assert_eq!(a.hash, b.hash);
        assert_eq!(
            (a.name.as_str(), a.mime.as_str(), a.width, a.height),
            ("harbour.png", "image/png", Some(30), Some(20))
        );
        assert_eq!(lib.open_file(&a.hash).unwrap().read_all().unwrap(), picture(30, 20));
        assert_eq!(lib.open_file(&a.hash).unwrap().read(1, 3).unwrap(), b"PNG");
        let left = fs::read_dir(lib.dir().join("files")).unwrap().count();
        assert_eq!(left, 1, "partial files are cleaned up");
    }

    #[test]
    fn tells_animations_apart() {
        let lib = library();
        assert!(!lib.add_file("still.gif", &gif(1)).unwrap().animated);
        let moving = lib.add_file("moving.gif", &gif(3)).unwrap();
        assert!(moving.animated);
        assert_eq!(moving.width, Some(8));
        assert!(lib.thumbnail(&moving.hash, 4).unwrap().is_none());

        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x02".to_vec();
        assert!(animated(&webp, sniff(&webp, "")));
        webp[20] = 0;
        assert!(!animated(&webp, "image/webp"));
    }

    #[test]
    fn makes_smaller_pictures() {
        let lib = library();
        let file = lib.add_file("wide.png", &picture(1000, 500)).unwrap();
        let (bytes, mime) = lib.thumbnail(&file.hash, 400).unwrap().unwrap();
        assert_eq!((mime, dimensions(&bytes)), ("image/jpeg", Some((480, 240))));
        assert!(lib.thumbnail(&file.hash, 1500).unwrap().is_none());
    }

    #[test]
    fn refuses_paths_for_hashes() {
        let lib = library();
        for bad in ["", "../library.db", &"g".repeat(64)] {
            assert!(lib.open_file(bad).is_err());
        }
    }
}
