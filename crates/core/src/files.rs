//! Pictures, videos and other files. Each is stored once under the hash of its
//! bytes, outside the database.

use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageDecoder, ImageReader};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::content::UNKNOWN;
use crate::crypto::{Keyring, SealedFile};
use crate::db::set_kv;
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
    /// Stored encrypted, because only protected notes show it.
    #[serde(skip)]
    pub(crate) sealed: bool,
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

/// Whether a file has to be encrypted, which it has if only protected notes show it. Nothing if
/// no note is known to show it.
pub(crate) fn must_be_sealed(db: &Connection, hash: &str) -> Result<Option<bool>> {
    if is_font(db, hash)? {
        return Ok(Some(false));
    }
    // What arrives before its note is known to be protected is encrypted itself.
    let (all, protected): (i64, i64) = db
        .prepare_cached(
            "SELECT COUNT(*), COALESCE(SUM(n.protected = 1 OR COALESCE(r.sealed, c.sealed, 0) = 1), 0) FROM file_uses u
               LEFT JOIN revisions r ON r.id = substr(u.owner, 10) AND u.owner LIKE 'revision %'
               JOIN notes n ON n.id = COALESCE(r.note_id, u.owner)
               LEFT JOIN contents c ON c.note_id = n.id AND r.id IS NULL
             WHERE u.hash = ? AND n.purged = 0",
        )?
        .query_row([hash], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok((all > 0).then_some(all == protected))
}

/// A file that is here in another form than its notes ask for.
pub(crate) fn misfit(db: &Connection, hash: &str) -> Result<Option<FileInfo>> {
    let Some(info) = file(db, hash)?.filter(|file| file.here) else { return Ok(None) };
    Ok(must_be_sealed(db, hash)?.is_some_and(|sealed| sealed != info.sealed).then_some(info))
}

/// All of them. Only those are looked at that are encrypted, or that a protected note shows.
pub(crate) fn misfits(db: &Connection) -> Result<Vec<FileInfo>> {
    let hashes: Vec<String> = db
        .prepare_cached(
            "SELECT hash FROM files WHERE here = 1 AND sealed = 1
             UNION SELECT f.hash FROM notes n JOIN file_uses u ON u.owner = n.id JOIN files f ON f.hash = u.hash
               WHERE n.protected = 1 AND f.here = 1 AND f.sealed = 0
             UNION SELECT f.hash FROM notes n JOIN revisions r ON r.note_id = n.id
               JOIN file_uses u ON u.owner = 'revision ' || r.id JOIN files f ON f.hash = u.hash
               WHERE n.protected = 1 AND f.here = 1 AND f.sealed = 0",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut found = Vec::new();
    for hash in hashes {
        found.extend(misfit(db, &hash)?);
    }
    Ok(found)
}

/// Those of them that this transaction made so.
pub(crate) fn touched(db: &Connection) -> Result<Vec<String>> {
    let hashes: Vec<String> =
        db.prepare_cached("SELECT hash FROM touched")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if hashes.is_empty() {
        return Ok(hashes);
    }
    db.prepare_cached("DELETE FROM touched")?.execute([])?;
    let mut found = Vec::new();
    for hash in hashes {
        if misfit(db, &hash)?.is_some() {
            found.push(hash);
        }
    }
    Ok(found)
}

/// What a file is remembered under that was stored in another form in a place before.
pub(crate) fn swapped(remote: i64, hash: &str) -> String {
    format!("swapped:{remote}:{hash}")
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
            let sealed = file(&w.tx, &hash)?.filter(|known| known.here && known.sealed);
            // Already here for a protected note. If an open one is to show it as well, it is
            // decrypted once that is known.
            let stays = sealed.is_some() && self.lib.opens(&hash);
            if stays {
                fs::remove_file(&self.path)?;
            } else if let Some(sealed) = sealed {
                fs::rename(&self.path, &to)?;
                let _ = fs::remove_file(sealed_path(self.lib.dir(), &hash));
                w.has_new_form(&FileInfo { sealed: false, ..sealed })?;
            } else if to.exists() {
                fs::remove_file(&self.path)?;
            } else {
                fs::rename(&self.path, &to)?;
            }
            w.tx.execute(
                "INSERT INTO files (hash, size, mime, name, width, height, animated, created_at, here, clock)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9)
                 ON CONFLICT DO UPDATE SET here = 1, sealed = ?10, unused_since = NULL",
                params![
                    hash,
                    self.size as i64,
                    found.mime,
                    self.name,
                    found.width,
                    found.height,
                    found.animated,
                    now_ms(),
                    w.stamp(),
                    stays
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
        // It may be changing its form at this moment.
        for _ in 0..3 {
            match self.open_file_now(hash) {
                Err(Error::File(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                done => return done,
            }
        }
        self.open_file_now(hash)
    }

    fn open_file_now(&self, hash: &str) -> Result<OpenFile> {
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
            // It may have been encrypted meanwhile.
            if self.file(hash)?.is_some_and(|now| now.sealed) {
                remove_thumbnails(self.dir(), hash);
            }
        }
        Ok(Some((out, mime)))
    }

    /// Whether an open note shows this file. Others must not get into any cache.
    pub fn is_open_file(&self, hash: &str) -> Result<bool> {
        Ok(must_be_sealed(&*self.read()?, hash)? == Some(false))
    }

    /// Whether an encrypted file can be read with the password that is open now.
    fn opens(&self, hash: &str) -> bool {
        self.key().is_some_and(|key| key.derive("files").open_file(&sealed_path(self.dir(), hash)).is_ok())
    }

    /// Encrypts files that only protected notes show, and decrypts files that an open note shows.
    /// Without the password that has to wait, or another device does it and sends them on.
    pub fn settle_files(&self) -> Result<()> {
        if self.key().is_none() {
            return Ok(());
        }
        let odd = misfits(&*self.read()?)?;
        odd.iter().try_for_each(|file| self.settle_file(&file.hash))
    }

    /// The same for one file. Large ones take a while, so nobody else has to wait meanwhile.
    pub(crate) fn settle_file(&self, hash: &str) -> Result<()> {
        let Some(key) = self.key().map(|key| key.derive("files")) else { return Ok(()) };
        let Some(old) = misfit(&*self.read()?, hash)? else { return Ok(()) };
        let from = self.stored_file(&old);
        let new = FileInfo { sealed: !old.sealed, ..old };
        let partial = self.dir().join("files").join(format!("partial-{}", random_name(12)));
        let done = change_form(&key, &new, &from, &partial).and_then(|()| {
            self.write(|w| {
                // Its notes, or another thread, may have changed it meanwhile.
                if misfit(&w.tx, hash)?.is_none_or(|now| now.sealed == new.sealed) {
                    return Ok(false);
                }
                fs::rename(&partial, self.stored_file(&new))?;
                w.has_new_form(&new)?;
                Ok(true)
            })
        });
        // Gone already if it was put into its place.
        let _ = fs::remove_file(&partial);
        if done? {
            self.drop_other_form(hash)?;
        }
        Ok(())
    }

    /// Removes what is left of a file in the form that it no longer has. Nobody can change that
    /// form meanwhile, or add the file once more, for that takes the writing connection too.
    fn drop_other_form(&self, hash: &str) -> Result<()> {
        self.maintain(|db| {
            let Some(file) = file(db, hash)?.filter(|file| file.here) else { return Ok(()) };
            if file.sealed {
                remove_thumbnails(self.dir(), hash);
            }
            let _ = fs::remove_file(self.stored_file(&FileInfo { sealed: !file.sealed, ..file }));
            Ok(())
        })
    }

    /// Stores a file that arrived from another device.
    pub(crate) fn receive_file(&self, hash: &str, partial: &Path, sealed: bool) -> Result<()> {
        let to = if sealed { sealed_path(self.dir(), hash) } else { plain_path(self.dir(), hash) };
        fs::create_dir_all(to.parent().unwrap_or(self.dir()))?;
        fs::rename(partial, &to)?;
        self.write_from(Some(0), |w| {
            if let Some(old) = file(&w.tx, hash)?.filter(|old| old.here && old.sealed != sealed) {
                w.has_new_form(&FileInfo { sealed, ..old })?;
            }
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
        })?;
        self.drop_other_form(hash)?;
        if let Err(e) = self.settle_file(hash) {
            tracing::warn!("a file of a protected note stays as it came for now: {e}");
        }
        Ok(())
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
        // If the power went just as a file was encrypted, it may still lie there as it was.
        let sealed: Vec<String> = self
            .read()?
            .prepare("SELECT hash FROM files WHERE here = 1 AND sealed = 1")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        sealed.iter().try_for_each(|hash| self.drop_other_form(hash))?;
        self.clear_partial_files();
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

    /// Removes what the app was writing when it ended. A day later nobody goes on with it.
    fn clear_partial_files(&self) {
        let day = std::time::Duration::from_secs(86_400);
        for folder in ["files", "thumbnails"] {
            for entry in fs::read_dir(self.dir().join(folder)).into_iter().flatten().flatten() {
                let old = || {
                    entry
                        .metadata()
                        .and_then(|file| file.modified())
                        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > day))
                };
                if entry.file_name().to_string_lossy().starts_with("partial-") && old() {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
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
    /// Every place gets the file in this form as well, and the other one goes there.
    fn has_new_form(&self, file: &FileInfo) -> Result<()> {
        self.tx.execute("UPDATE files SET sealed = ? WHERE hash = ?", params![file.sealed, file.hash])?;
        self.tx.execute("DELETE FROM sent_files WHERE hash = ?", [&file.hash])?;
        let remotes: Vec<i64> =
            self.tx.prepare("SELECT id FROM remotes")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        remotes.into_iter().try_for_each(|remote| set_kv(&self.tx, &swapped(remote, &file.hash), ""))
    }
}

/// Writes a file once more in the form that `file` says.
fn change_form(key: &Keyring, file: &FileInfo, from: &Path, to: &Path) -> Result<()> {
    if file.sealed {
        return SealedFile::write(key.first(), &file.hash, File::open(from)?, file.size, to);
    }
    let mut sealed = key.open_file(from)?;
    let mut out = File::create(to)?;
    let mut at = 0;
    while at < sealed.len {
        let bytes = sealed.read(at, 1 << 20)?;
        out.write_all(&bytes)?;
        at += bytes.len() as u64;
    }
    Ok(out.sync_all()?)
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
    fn a_file_is_encrypted_while_only_protected_notes_show_it() {
        const PASSWORD: &str = "a long password";
        let lib = library();
        let (diary, harbour) = (lib.add_text(crate::ROOT, "Diary", &["Secret."]), lib.add(crate::ROOT, "Harbour"));
        lib.set_password(PASSWORD).unwrap();
        lib.protect(&diary, true, false).unwrap();
        let file = lib.add_file("lamp.png", &picture(300, 200)).unwrap();
        let forms = || (plain_path(lib.dir(), &file.hash).exists(), sealed_path(lib.dir(), &file.hash).exists());
        let (readable, encrypted) = ((true, false), (false, true));
        let cover = |note: &str, cover: serde_json::Value| {
            lib.set_meta(note, serde_json::json!({ "cover": cover }).as_object().unwrap()).unwrap();
        };
        let hash = serde_json::Value::from(file.hash.clone());
        assert_eq!((forms(), lib.is_open_file(&file.hash).unwrap()), (readable, false));
        // Put into the text of the protected note.
        let note = lib.note(&diary).unwrap();
        let mut content = note.content.unwrap();
        let figure = serde_json::json!({ "type": "figure", "attrs": { "file": file.hash } });
        content["content"].as_array_mut().unwrap().push(figure);
        lib.save(&diary, content, note.hash.as_deref(), None).unwrap();
        assert_eq!(forms(), encrypted);
        // The same picture once more doesn't change that.
        lib.add_file("again.png", &picture(300, 200)).unwrap();
        assert_eq!(forms(), encrypted);
        assert_eq!(lib.open_file(&file.hash).unwrap().read_all().unwrap(), picture(300, 200));

        // An open note shows it as well, for a while.
        cover(&harbour, hash.clone());
        assert_eq!((forms(), lib.is_open_file(&file.hash).unwrap()), (readable, true));
        lib.thumbnail(&file.hash, 160).unwrap().unwrap();
        let thumbnails = || std::fs::read_dir(lib.dir().join("thumbnails")).unwrap().count();
        assert_eq!(thumbnails(), 1);
        cover(&harbour, serde_json::Value::Null);
        assert_eq!((forms(), thumbnails()), (encrypted, 0));

        // Without the password everything stays as it is, until it is there again.
        lib.lock().unwrap();
        cover(&harbour, hash);
        assert!(forms() == encrypted && matches!(lib.open_file(&file.hash), Err(Error::Locked)));
        lib.unlock(PASSWORD).unwrap();
        lib.settle_files().unwrap();
        assert_eq!(forms(), readable);
        lib.lock().unwrap();
        cover(&harbour, serde_json::Value::Null);
        assert_eq!(forms(), readable);
        lib.unlock(PASSWORD).unwrap();
        lib.settle_files().unwrap();
        assert_eq!(forms(), encrypted);

        // What was left behind when the power went doesn't stay.
        std::fs::write(plain_path(lib.dir(), &file.hash), picture(300, 200)).unwrap();
        let [old, new] = ["partial-old", "partial-new"].map(|name| lib.dir().join("files").join(name));
        [&old, &new].iter().for_each(|path| std::fs::write(path, picture(300, 200)).unwrap());
        let days = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
        File::options().write(true).open(&old).unwrap().set_modified(days).unwrap();
        lib.clear_unused_files().unwrap();
        assert_eq!((forms(), old.exists(), new.exists()), (encrypted, false, true));
        lib.protect(&diary, false, false).unwrap();
        assert_eq!(forms(), readable);
        assert_eq!(lib.open_file(&file.hash).unwrap().read_all().unwrap(), picture(300, 200));
    }

    #[test]
    fn a_version_in_the_history_shows_its_files_too() {
        let lib = library();
        let note = lib.add_text(crate::ROOT, "Harbour", &["Open."]);
        let diary = lib.add_text(crate::ROOT, "Diary", &["Secret."]);
        lib.set_password("a long password").unwrap();
        let file = lib.add_file("lamp.png", &picture(30, 20)).unwrap();
        let write = |note: &str, with: bool| {
            let base = lib.note(note).unwrap().hash;
            let mut content = doc(&["Words."]);
            if with {
                let figure = serde_json::json!({ "type": "figure", "attrs": { "file": file.hash } });
                content["content"].as_array_mut().unwrap().push(figure);
            }
            lib.save(note, content, base.as_deref(), None).unwrap();
        };
        let encrypted = || !plain_path(lib.dir(), &file.hash).exists();
        [&note, &diary].iter().for_each(|note| write(note, true));
        lib.protect(&diary, true, false).unwrap();
        lib.keep(&note, "With the lamp").unwrap();
        write(&note, false);
        assert!(!encrypted(), "an older version of an open note shows it");
        lib.protect(&note, true, false).unwrap();
        assert!(encrypted());
    }

    #[test]
    fn refuses_paths_for_hashes() {
        let lib = library();
        for bad in ["", "../library.db", &"g".repeat(64)] {
            assert!(lib.open_file(bad).is_err());
        }
    }
}
