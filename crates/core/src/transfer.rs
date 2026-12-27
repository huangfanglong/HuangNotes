//! Bringing writing in and taking it out: imports, clippings, exports, backups.

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Write as _};
use std::path::{Path, PathBuf};

use huangnotes_doc::{
    Book, Imported, ImportedMedia, ImportedSection, ImportedSource, MediaFile, MediaSource, docx, epub, html, markdown,
    plain_import, text,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::error::{Error, Result};
use crate::ids::now_ms;
use crate::library::{Library, Place};
use crate::{NewNote, db, trash};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Epub,
    Docx,
    /// Word, set the way publishers ask for submissions.
    Manuscript,
    Html,
    Markdown,
    Text,
}

#[derive(Clone, Debug)]
pub struct Exported {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ImportReport {
    /// The notes to show: one for each file or folder that was chosen.
    pub created: Vec<String>,
    pub notes: u32,
    pub words: u32,
    /// Files left out, each with the reason.
    pub skipped: Vec<String>,
}

/// A page or a selection sent by the web clipper.
#[derive(Debug, Deserialize)]
pub struct Clip {
    pub title: String,
    pub url: String,
    pub html: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Pictures the browser already has, by their address.
    #[serde(default)]
    pub images: Vec<ClipImage>,
}

#[derive(Debug, Deserialize)]
pub struct ClipImage {
    pub url: String,
    /// Base64.
    pub data: String,
}

struct Files<'a>(&'a Library);

impl MediaSource for Files<'_> {
    fn load(&self, hash: &str) -> Option<MediaFile> {
        let mut file = self.0.open_file(hash).ok()?;
        let bytes = file.read_all().ok()?;
        let info = file.info;
        Some(MediaFile { bytes, mime: info.mime, name: info.name, width: info.width, height: info.height })
    }
}

/// A title as a file name every system accepts.
fn file_name(title: &str) -> String {
    let clean: String =
        title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = clean.trim_matches(['.', ' ']).chars().take(80).collect();
    if short.is_empty() { "Untitled".into() } else { short }
}

impl Library {
    /// What an export will be called, for the dialog that asks where to save it.
    pub fn export_name(&self, id: &str, format: ExportFormat) -> Result<String> {
        let book = self.book_to_export(id)?;
        let extension = match format {
            ExportFormat::Epub => "epub",
            ExportFormat::Docx | ExportFormat::Manuscript => "docx",
            ExportFormat::Html => "html",
            ExportFormat::Text => "txt",
            ExportFormat::Markdown if self.media_paths(&book)?.is_empty() => "md",
            ExportFormat::Markdown => "zip",
        };
        Ok(format!("{}.{extension}", file_name(&book.title)))
    }

    fn book_to_export(&self, id: &str) -> Result<Book> {
        let book = self.compile(id)?;
        if book.sections.is_empty() {
            return Err(Error::invalid("There is no text to export yet."));
        }
        Ok(book)
    }

    pub fn export(&self, id: &str, format: ExportFormat) -> Result<Exported> {
        let book = self.book_to_export(id)?;
        let files = Files(self);
        let name = file_name(&book.title);
        let (extension, mime, bytes) = match format {
            ExportFormat::Epub => (
                "epub",
                "application/epub+zip",
                epub::write(&book, &files, &format!("huangnotes-{id}"), &iso_time(now_ms()))?,
            ),
            ExportFormat::Docx | ExportFormat::Manuscript => {
                let style =
                    if format == ExportFormat::Docx { docx::DocxStyle::Book } else { docx::DocxStyle::Manuscript };
                (
                    "docx",
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                    docx::write(&book, &files, style)?,
                )
            }
            ExportFormat::Html => ("html", "text/html", html::write(&book, &files).into_bytes()),
            ExportFormat::Text => ("txt", "text/plain", plain_book(&book).into_bytes()),
            ExportFormat::Markdown => return self.export_markdown(&book, name),
        };
        Ok(Exported { name: format!("{name}.{extension}"), mime, bytes })
    }

    /// Where a Markdown export puts each picture that is on this device.
    fn media_paths(&self, book: &Book) -> Result<HashMap<String, String>> {
        let mut paths: HashMap<String, String> = HashMap::new();
        for hash in book.sections.iter().flat_map(|s| text::files(&s.doc)) {
            if let Some(info) = self.file(&hash)?.filter(|f| f.here) {
                let number = paths.len() + 1;
                paths.entry(hash).or_insert_with(|| format!("media/{number:03}-{}", file_name(&info.name)));
            }
        }
        Ok(paths)
    }

    /// Plain Markdown, or a zip with a `media` folder when there are pictures.
    fn export_markdown(&self, book: &Book, name: String) -> Result<Exported> {
        let paths = self.media_paths(book)?;
        let text = markdown::write(book, &|hash| paths.get(hash).cloned());
        if paths.is_empty() {
            return Ok(Exported { name: format!("{name}.md"), mime: "text/markdown", bytes: text.into_bytes() });
        }
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let failed = |e: zip::result::ZipError| Error::invalid(format!("The archive couldn't be written ({e})."));
        zip.start_file(format!("{name}.md"), options).map_err(failed)?;
        zip.write_all(text.as_bytes())?;
        for (hash, path) in &paths {
            zip.start_file(path, options).map_err(failed)?;
            zip.write_all(&self.open_file(hash)?.read_all()?)?;
        }
        let bytes = zip.finish().map_err(failed)?.into_inner();
        Ok(Exported { name: format!("{name}.zip"), mime: "application/zip", bytes })
    }

    /// Imports files and folders. With `as_book`, each file becomes a book
    /// whose chapters are notes of their own; otherwise it becomes one note.
    pub fn import(
        &self,
        paths: &[PathBuf],
        parent: &str,
        as_book: bool,
        progress: &dyn Fn(u32),
    ) -> Result<ImportReport> {
        let mut report = ImportReport::default();
        let mut linked = Vec::new();
        for path in paths {
            if let Some(id) = self.import_path(path, parent, as_book, &mut report, &mut linked, progress, 0)? {
                report.created.push(id);
            }
        }
        self.connect_wiki_links(&linked)?;
        Ok(report)
    }

    #[allow(clippy::too_many_arguments)]
    fn import_path(
        &self,
        path: &Path,
        parent: &str,
        as_book: bool,
        report: &mut ImportReport,
        linked: &mut Vec<(String, String)>,
        progress: &dyn Fn(u32),
        depth: u32,
    ) -> Result<Option<String>> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if path.is_dir() {
            if name.starts_with('.') || depth > 40 {
                return Ok(None);
            }
            let folder = self.create(NewNote { parent: parent.into(), title: name, ..NewNote::default() })?;
            report.notes += 1;
            let mut entries: Vec<PathBuf> = fs::read_dir(path)?.flatten().map(|e| e.path()).collect();
            entries.sort_by_cached_key(|p| natural_key(&p.to_string_lossy()));
            for entry in entries {
                // Inside a folder every file is a note; loose pictures are
                // picked up by the notes that show them.
                if entry.is_dir() || importable(&entry) {
                    self.import_path(&entry, &folder, false, report, linked, progress, depth + 1)?;
                }
            }
            return Ok(Some(folder));
        }
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                report.skipped.push(format!("{name}: {e}"));
                return Ok(None);
            }
        };
        match self.import_bytes(&name, &bytes, path.parent(), parent, as_book, report, linked) {
            Ok(id) => {
                progress(report.notes);
                Ok(Some(id))
            }
            Err(e @ (Error::Format(_) | Error::Invalid(_))) => {
                report.skipped.push(format!("{name}: {e}"));
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Imports one uploaded file.
    pub fn import_file(&self, name: &str, bytes: &[u8], parent: &str, as_book: bool) -> Result<ImportReport> {
        let mut report = ImportReport::default();
        let id = self.import_bytes(name, bytes, None, parent, as_book, &mut report, &mut Vec::new())?;
        report.created.push(id);
        Ok(report)
    }

    #[allow(clippy::too_many_arguments)]
    fn import_bytes(
        &self,
        name: &str,
        bytes: &[u8],
        folder: Option<&Path>,
        parent: &str,
        as_book: bool,
        report: &mut ImportReport,
        linked: &mut Vec<(String, String)>,
    ) -> Result<String> {
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        let mut found = match extension.to_ascii_lowercase().as_str() {
            "docx" => docx::read(bytes)?,
            "epub" => epub::read(bytes)?,
            "md" | "markdown" => markdown::read(&plain_import::decode(bytes)),
            "html" | "htm" | "xhtml" => html::read(&plain_import::decode(bytes)),
            "txt" | "text" => plain_import::read(&plain_import::decode(bytes)),
            "doc" | "odt" | "rtf" | "pages" => {
                return Err(Error::invalid("Save it as .docx first. HuangNotes can't read this format."));
            }
            _ => return Err(Error::invalid("HuangNotes can't read this kind of file.")),
        };
        let files = self.store_media(&found.media, folder)?;
        for section in &mut found.sections {
            place_media(&mut section.doc, &found.media, &files);
            report.words += text::count_doc(&section.doc).words;
        }
        if as_book {
            // The name under which the e-book reader hands over the cover.
            return self.import_book(stem, found, files.get("cover"), parent, report);
        }
        // From the disk a note is called like its file, because others link to it by that name.
        let title = found.title.clone().filter(|_| folder.is_none()).unwrap_or_else(|| stem.to_owned());
        let content = join(found, &title);
        let has_wiki_links = text::plain(&content).contains("[[");
        let id = self.create(NewNote { parent: parent.into(), title, content: Some(content), ..NewNote::default() })?;
        report.notes += 1;
        linked.push((id.clone(), if has_wiki_links { "yes" } else { "" }.into()));
        Ok(id)
    }

    fn import_book(
        &self,
        stem: &str,
        found: Imported,
        cover: Option<&String>,
        parent: &str,
        report: &mut ImportReport,
    ) -> Result<String> {
        self.write(|w| {
            let mut meta = Map::new();
            if let Some(author) = &found.author {
                meta.insert("author".into(), author.clone().into());
            }
            if let Some(cover) = cover {
                meta.insert("cover".into(), cover.clone().into());
            }
            // Books stand at the top level unless they go into a plain folder.
            let book = w.create(NewNote {
                parent: parent.into(),
                kind: "book".into(),
                title: found.title.unwrap_or_else(|| stem.to_owned()),
                meta,
                ..NewNote::default()
            })?;
            report.notes += 1;
            let mut above: Vec<(u8, String)> = Vec::new();
            for section in found.sections {
                above.retain(|(level, _)| *level < section.level);
                let front = section.title.trim().is_empty();
                let id = w.create(NewNote {
                    parent: above.last().map_or_else(|| book.clone(), |(_, id)| id.clone()),
                    place: Place::Last,
                    title: if front { "Front matter".into() } else { section.title },
                    meta: if front {
                        json!({ "untitled": true }).as_object().cloned().unwrap_or_default()
                    } else {
                        Map::new()
                    },
                    content: Some(section.doc),
                    ..NewNote::default()
                })?;
                report.notes += 1;
                above.push((section.level, id));
            }
            Ok(book)
        })
    }

    /// Stores what the document contains or names. Addresses on the web are
    /// not fetched.
    fn store_media(&self, media: &[ImportedMedia], folder: Option<&Path>) -> Result<HashMap<String, String>> {
        let mut out = HashMap::new();
        for item in media {
            let stored = match &item.source {
                ImportedSource::Bytes(bytes) => Some(self.add_file(&item.name, bytes)?),
                ImportedSource::Url(url) if !url.contains("://") => {
                    let decoded = percent_decode(url);
                    let inside = |p: &Path| {
                        p.components()
                            .all(|c| !matches!(c, std::path::Component::RootDir | std::path::Component::Prefix(_)))
                    };
                    match folder {
                        Some(folder) if inside(Path::new(&decoded)) && folder.join(&decoded).is_file() => {
                            Some(self.add_file_from(&folder.join(&decoded))?)
                        }
                        _ => None,
                    }
                }
                ImportedSource::Url(_) => None,
            };
            if let Some(info) = stored {
                out.insert(item.key.clone(), info.hash);
            }
        }
        Ok(out)
    }

    /// Turns `[[Title]]` in imported notes into links to the notes that came
    /// with them, or to one already in the library.
    fn connect_wiki_links(&self, imported: &[(String, String)]) -> Result<()> {
        if imported.iter().all(|(_, wiki)| wiki.is_empty()) {
            return Ok(());
        }
        let mut by_title: HashMap<String, String> = HashMap::new();
        {
            let db = self.read()?;
            let mut query =
                db.prepare("SELECT title, id FROM notes WHERE trashed_at IS NULL AND purged = 0 AND title <> ''")?;
            for row in query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (title, id) = row?;
                by_title.insert(title.to_lowercase(), id);
            }
            let mut title = db.prepare("SELECT title FROM notes WHERE id = ?")?;
            for (id, _) in imported {
                by_title.insert(title.query_row([id], |r| r.get::<_, String>(0))?.to_lowercase(), id.clone());
            }
        }
        for batch in imported.chunks(200) {
            self.write(|w| {
                for (id, _) in batch.iter().filter(|(_, wiki)| !wiki.is_empty()) {
                    let Some((content, _)) = self.load(&w.tx, id)? else { continue };
                    let mut content = (*content).clone();
                    if link_wiki(&mut content, &by_title) {
                        w.put_content(id, &content)?;
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Files a clipping under "Clippings", which is made on first use.
    pub fn clip(&self, clip: Clip) -> Result<String> {
        use base64::Engine;
        let (mut doc, media) = html::parse(&clip.html);
        let mut files = HashMap::new();
        for item in &media {
            let ImportedSource::Url(url) = &item.source else {
                if let ImportedSource::Bytes(bytes) = &item.source {
                    files.insert(item.key.clone(), self.add_file(&item.name, bytes)?.hash);
                }
                continue;
            };
            let sent = clip.images.iter().find(|i| i.url == *url);
            if let Some(bytes) = sent.and_then(|i| base64::engine::general_purpose::STANDARD.decode(&i.data).ok()) {
                files.insert(item.key.clone(), self.add_file(&item.name, &bytes)?.hash);
            }
        }
        place_media(&mut doc, &media, &files);
        let shelf = match self.setting("clippings")?.and_then(|v| v.as_str().map(str::to_owned)) {
            Some(id) if self.note(&id).is_ok_and(|n| !n.trashed) => id,
            _ => {
                let meta = json!({ "icon": "scissors" }).as_object().cloned().unwrap_or_default();
                let id = self.create(NewNote { title: "Clippings".into(), meta, ..NewNote::default() })?;
                self.set_setting("clippings", &id.clone().into())?;
                id
            }
        };
        let mut meta = Map::new();
        if clip.url.starts_with("http://") || clip.url.starts_with("https://") {
            meta.insert("url".into(), clip.url.clone().into());
        }
        if !clip.tags.is_empty() {
            meta.insert("tags".into(), clip.tags.into());
        }
        let title = if clip.title.trim().is_empty() { clip.url } else { clip.title };
        self.create(NewNote {
            parent: shelf,
            place: Place::First,
            title,
            meta,
            content: Some(doc),
            ..NewNote::default()
        })
    }

    /// Writes a complete copy of the library file while work goes on.
    pub fn backup(&self, to: &Path) -> Result<()> {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        let partial = to.with_extension("partial");
        let _ = fs::remove_file(&partial);
        self.read()?.execute("VACUUM INTO ?", [partial.to_string_lossy()])?;
        // Whoever puts it back may be after a note in its trash.
        db::delete_kv(&Connection::open(&partial)?, &format!("local:{}", trash::NOTICED))?;
        fs::rename(&partial, to)?;
        Ok(())
    }

    /// Makes a backup in the library folder if the newest is older than a day,
    /// and keeps the last `keep`. Returns whether one was made.
    pub fn backup_if_due(&self, keep: usize) -> Result<bool> {
        let dir = self.dir().join("backups");
        let mut old: Vec<PathBuf> = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "db"))
            .collect();
        old.sort();
        let stamp = |ms: i64| iso_time(ms).replace(':', "-");
        let due = old
            .last()
            .and_then(|p| p.file_stem())
            .is_none_or(|newest| *newest.to_string_lossy() < *format!("library {}", stamp(now_ms() - 86_400_000)));
        if due {
            let path = dir.join(format!("library {}.db", stamp(now_ms())));
            self.backup(&path)?;
            old.push(path);
        }
        for path in &old[..old.len().saturating_sub(keep.max(1))] {
            fs::remove_file(path)?;
        }
        Ok(due)
    }
}

fn importable(path: &Path) -> bool {
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    ["docx", "epub", "md", "markdown", "html", "htm", "txt"].contains(&extension.as_str())
}

/// Sorts "Chapter 2" before "Chapter 10".
fn natural_key(name: &str) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let mut rest = name.to_lowercase();
    while !rest.is_empty() {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let after = rest[digits.len()..].to_owned();
        let word: String = after.chars().take_while(|c| !c.is_ascii_digit()).collect();
        rest = after[word.len()..].to_owned();
        out.push((digits.parse().unwrap_or(0), word));
    }
    out
}

/// Points figures at stored files. A picture that wasn't stored but has a web
/// address becomes a link to it.
fn place_media(doc: &mut Value, media: &[ImportedMedia], files: &HashMap<String, String>) {
    fn link_missing(node: &mut Value, media: &[ImportedMedia], files: &HashMap<String, String>) {
        let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) else { return };
        for child in content {
            let key = child.pointer("/attrs/file").and_then(Value::as_str).and_then(|f| f.strip_prefix("import:"));
            let url = key.filter(|k| !files.contains_key(*k)).and_then(|k| {
                media.iter().find(|m| m.key == k).and_then(|m| match &m.source {
                    ImportedSource::Url(url) if url.starts_with("http") => Some(url.clone()),
                    _ => None,
                })
            });
            if let Some(url) = url {
                let label = child
                    .pointer("/attrs/alt")
                    .and_then(Value::as_str)
                    .filter(|a| !a.is_empty())
                    .unwrap_or(&url)
                    .to_owned();
                *child = json!({ "type": "paragraph", "content": [
                    { "type": "text", "text": label, "marks": [{ "type": "link", "attrs": { "href": url } }] }] });
            } else {
                link_missing(child, media, files);
            }
        }
    }
    link_missing(doc, media, files);
    Book::resolve_imports(doc, &|key| files.get(key).cloned());
}

/// One document out of all sections, with their titles as headings. What importers take out for
/// the title and the author of a book stands at the top again. Nothing repeats the name of the note.
fn join(found: Imported, name: &str) -> Value {
    let is_name = |title: &str| title.trim().to_lowercase() == name.trim().to_lowercase();
    let single = found.sections.len() == 1;
    let is_shown = |section: &ImportedSection| !section.title.is_empty() && !(single && is_name(&section.title));
    let text = |text: String| json!([{ "type": "text", "text": text }]);
    let heading = |level: u8, title: String| json!({ "type": "heading", "attrs": { "level": level.min(4) }, "content": text(title) });

    let title = found.title.filter(|title| found.titled && !is_name(title));
    let above = u8::from(title.is_some());
    // Headings inside a section count from the level below those that begin one.
    let deepest = above + found.sections.iter().filter(|s| is_shown(s)).map(|s| s.level).max().unwrap_or(0);
    let mut content: Vec<Value> = title.map(|title| heading(1, title)).into_iter().collect();
    content.extend(found.signed.map(|author| json!({ "type": "paragraph", "content": text(author) })));
    for section in found.sections {
        if is_shown(&section) {
            content.push(heading(section.level + above, section.title));
        }
        if section.doc == huangnotes_doc::empty() {
            continue;
        }
        let mut blocks = huangnotes_doc::children(&section.doc).to_vec();
        blocks.iter_mut().for_each(|block| lower_headings(block, deepest));
        content.append(&mut blocks);
    }
    if content.is_empty() { huangnotes_doc::empty() } else { json!({ "type": "doc", "content": content }) }
}

fn lower_headings(block: &mut Value, by: u8) {
    if huangnotes_doc::kind(block) == "heading" {
        let level = huangnotes_doc::attr(block, "level").as_u64().unwrap_or(1);
        block["attrs"]["level"] = (level + u64::from(by)).min(4).into();
    } else if let Some(inner) = block.get_mut("content").and_then(Value::as_array_mut) {
        inner.iter_mut().for_each(|block| lower_headings(block, by));
    }
}

/// Returns whether anything changed.
fn link_wiki(node: &mut Value, titles: &HashMap<String, String>) -> bool {
    let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) else { return false };
    let mut changed = false;
    let mut out = Vec::with_capacity(content.len());
    for mut child in std::mem::take(content) {
        let text = child.get("text").and_then(Value::as_str).filter(|t| t.contains("[[")).map(str::to_owned);
        let Some(text) = text else {
            changed |= link_wiki(&mut child, titles);
            out.push(child);
            continue;
        };
        let piece = |text: &str, href: Option<String>| {
            let mut node = child.clone();
            node["text"] = text.into();
            if let Some(href) = href {
                let mark = json!({ "type": "link", "attrs": { "href": href } });
                match node.get_mut("marks").and_then(Value::as_array_mut) {
                    Some(marks) => marks.push(mark),
                    None => node["marks"] = json!([mark]),
                }
            }
            node
        };
        let mut rest = text.as_str();
        while let Some((start, end)) = rest.find("[[").and_then(|s| Some((s, s + rest[s..].find("]]")?))) {
            let inner = &rest[start + 2..end];
            let (target, label) = inner.split_once('|').unwrap_or((inner, inner));
            let title = target.split('#').next().unwrap_or("").rsplit('/').next().unwrap_or("").trim().to_lowercase();
            let before = &rest[..start];
            if !before.is_empty() {
                out.push(piece(before, None));
            }
            let href = titles.get(&title).map(|id| format!("note:{id}"));
            if !label.is_empty() {
                out.push(piece(label, href));
            }
            changed = true;
            rest = &rest[end + 2..];
        }
        if !rest.is_empty() {
            out.push(piece(rest, None));
        }
    }
    *content = out;
    changed
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten();
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn plain_book(book: &Book) -> String {
    let mut out = book.title.clone();
    for line in [&book.subtitle, &book.author].into_iter().flatten() {
        out.push('\n');
        out.push_str(line);
    }
    for (i, section) in book.sections.iter().enumerate() {
        out.push_str("\n\n\n");
        match &section.title {
            Some(title) => {
                out.push_str(title);
                out.push_str("\n\n");
            }
            None if i > 0 => {
                out.push_str(&book.scene_break);
                out.push_str("\n\n");
            }
            None => {}
        }
        let blocks = huangnotes_doc::children(&section.doc).iter().map(|block| match huangnotes_doc::kind(block) {
            "horizontalRule" => book.scene_break.clone(),
            _ => text::plain(block),
        });
        out.push_str(&blocks.collect::<Vec<_>>().join("\n\n"));
    }
    out.push('\n');
    out
}

/// `2026-12-24T10:00:00Z`.
pub(crate) fn iso_time(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let (days, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Howard Hinnant's days-to-civil algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", time / 3600, time / 60 % 60, time % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::*;
    use crate::{Options, ROOT, SearchOptions};

    #[test]
    fn formats_time() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_time(1_709_210_096_000), "2024-02-29T12:34:56Z");
        assert_eq!(iso_time(1_798_113_600_000), "2026-12-24T12:00:00Z");
    }

    #[test]
    fn imports_a_manuscript_as_a_book() {
        let lib = library();
        let text = "# The Salt Road\n\nFor Mai.\n\n## Chapter 1\n\nIt *began* here.\n\n## Chapter 2\n\nIt ended.\n";
        let report = lib.import_file("salt.md", text.as_bytes(), ROOT, true).unwrap();
        let book = &report.created[0];
        assert_eq!(lib.note(book).unwrap().title, "The Salt Road");
        assert_eq!(lib.titles(book), ["Front matter", "Chapter 1", "Chapter 2"]);
        let exported = lib.export(book, ExportFormat::Text).unwrap();
        assert_eq!(exported.name, "The Salt Road.txt");
        let text = String::from_utf8(exported.bytes).unwrap();
        assert!(text.contains("Chapter 1\n\nIt began here."), "{text}");
        assert!(!text.contains("Front matter"));
    }

    #[test]
    fn reads_text_files_from_before_unicode() {
        let lib = library();
        // "第一章 / 雨下了一夜，她没有睡。" as Windows wrote it in China for decades.
        let line: &[u8] = &[
            0xB5, 0xDA, 0xD2, 0xBB, 0xD5, 0xC2, 0x0A, 0xD3, 0xEA, 0xCF, 0xC2, 0xC1, 0xCB, 0xD2, 0xBB, 0xD2, 0xB9, 0xA3,
            0xAC, 0xCB, 0xFD, 0xC3, 0xBB, 0xD3, 0xD0, 0xCB, 0xAF, 0xA1, 0xA3,
        ];
        let book = lib.import_file("old.txt", line, ROOT, true).unwrap().created[0].clone();
        let chapter = &lib.children(&book).unwrap()[0];
        assert_eq!((chapter.title.as_str(), lib.text(&chapter.id).as_str()), ("第一章", "雨下了一夜，她没有睡。"));
    }

    #[test]
    fn an_exported_book_comes_back_the_same() {
        let lib = library();
        let text = "# The Salt Road\n\n## Chapter 1\n\nIt *began* here.\n\n* * *\n\nĐêm ấy trời đổ mưa.\n\n## 第二章\n\n雨下了一夜。\n";
        let book = lib.import_file("salt.md", text.as_bytes(), ROOT, true).unwrap().created[0].clone();
        let cover = lib.add_file("cover.gif", b"GIF89a not really").unwrap();
        lib.set_meta(&book, json!({"author": "Hoàng", "cover": cover.hash}).as_object().unwrap()).unwrap();
        for format in [ExportFormat::Epub, ExportFormat::Docx, ExportFormat::Html, ExportFormat::Markdown] {
            let file = lib.export(&book, format).unwrap();
            assert_eq!(lib.export_name(&book, format).unwrap(), file.name);
            if file.name.ends_with(".zip") {
                continue;
            }
            let again = lib.import_file(&file.name, &file.bytes, ROOT, true).unwrap().created[0].clone();
            assert_eq!(lib.note(&again).unwrap().title, "The Salt Road", "{format:?}");
            let read = |id: &str| -> Vec<(String, String)> {
                let rows = lib.children(id).unwrap().into_iter();
                rows.filter(|r| r.title != "Front matter").map(|r| (r.title.clone(), lib.text(&r.id))).collect()
            };
            assert_eq!(read(&again), read(&book), "{format:?}");
        }
        let epub = lib.export(&book, ExportFormat::Epub).unwrap();
        let again = lib.import_file(&epub.name, &epub.bytes, ROOT, true).unwrap().created[0].clone();
        assert_eq!(lib.note(&again).unwrap().meta["cover"], cover.hash);
    }

    /// Its headings with their levels, and its paragraphs.
    fn lines(lib: &Library, id: &str) -> Vec<String> {
        let doc = lib.note(id).unwrap().content.unwrap();
        let line = |block: &Value| match huangnotes_doc::attr(block, "level").as_u64() {
            Some(level) => format!("{level} {}", text::plain(block)),
            None => text::plain(block),
        };
        huangnotes_doc::children(&doc).iter().map(line).collect()
    }

    #[test]
    fn a_note_called_like_its_file_keeps_the_title_of_the_document() {
        let lib = library();
        let dir = tempfile::tempdir().unwrap();
        let import = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            let id = lib.import(&[path], ROOT, false, &|_| {}).unwrap().created.remove(0);
            (lib.note(&id).unwrap().title, lines(&lib, &id))
        };
        let (title, page) = import("page.html", b"<title>On ropes</title><h1>On ropes</h1><p>Forty yards.</p>");
        assert_eq!((title.as_str(), page), ("page", vec!["1 On ropes".into(), "Forty yards.".to_owned()]));

        // With chapters, the first heading is the title of a book.
        let text =
            "# The Salt Road\n\nFor Mai.\n\n## Dawn\n\nIt began.\n\n### Rain\n\nOn.\n\n#### Later\n\nOff.\n\n## Dusk\n";
        let (title, road) = import("draft 3.md", text.as_bytes());
        let want = ["1 The Salt Road", "For Mai.", "2 Dawn", "It began.", "3 Rain", "On.", "4 Later", "Off.", "2 Dusk"];
        assert_eq!((title.as_str(), road), ("draft 3", want.map(str::to_owned).to_vec()));

        // What the note is called already isn't said twice.
        assert_eq!(import("Harbour.md", b"# Harbour\n\nTar.").1, ["Tar."]);
        assert_eq!(
            import("The Salt Road.md", text.as_bytes()).1[..2],
            ["For Mai.", "2 Dawn"].map(|l| l.replace('2', "1"))
        );
        // A page says more about itself than is on it.
        assert_eq!(import("b.html", b"<title>Ropes - Example</title><p>Hemp.</p>").1, ["Hemp."]);
    }

    #[test]
    fn a_note_from_a_book_file_has_its_title_page() {
        let lib = library();
        let text = "# The Salt Road\n\n## Chapter 1\n\nIt began here.\n\n## Chapter 2\n\nIt ended.\n";
        let book = lib.import_file("salt.md", text.as_bytes(), ROOT, true).unwrap().created[0].clone();
        lib.set_meta(&book, json!({"author": "Hoàng"}).as_object().unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        for format in [ExportFormat::Epub, ExportFormat::Docx] {
            let file = lib.export(&book, format).unwrap();
            let path = dir.path().join(format!("a {}", file.name));
            fs::write(&path, &file.bytes).unwrap();
            let id = lib.import(&[path], ROOT, false, &|_| {}).unwrap().created.remove(0);
            let want = ["1 The Salt Road", "Hoàng", "2 Chapter 1", "It began here.", "2 Chapter 2", "It ended."];
            assert_eq!(lines(&lib, &id), want, "{format:?}");
            // Uploaded, it is called like the book.
            let id = lib.import_file(&file.name, &file.bytes, ROOT, false).unwrap().created.remove(0);
            assert_eq!(lib.note(&id).unwrap().title, "The Salt Road");
            assert_eq!(lines(&lib, &id)[..2], ["Hoàng", "1 Chapter 1"], "{format:?}");
        }
    }

    #[test]
    fn imports_a_folder_with_links_and_pictures() {
        let lib = library();
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("Vault");
        fs::create_dir_all(vault.join("People")).unwrap();
        fs::create_dir_all(vault.join(".obsidian")).unwrap();
        fs::write(vault.join("People/Mai.md"), "See [[Harbour|the harbour]] and [[Nobody]].").unwrap();
        fs::write(vault.join("Harbour.md"), "![A map](maps/my%20map.gif)\n\nHome of [[mai]].").unwrap();
        fs::create_dir_all(vault.join("maps")).unwrap();
        fs::write(vault.join("maps/my map.gif"), b"GIF89a").unwrap();
        fs::write(vault.join("notes 10.txt"), "ten").unwrap();
        fs::write(vault.join("notes 2.txt"), "two").unwrap();

        let report = lib.import(&[vault], ROOT, false, &|_| {}).unwrap();
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let top = &report.created[0];
        assert_eq!(lib.titles(top), ["Harbour", "maps", "notes 2", "notes 10", "People"]);
        let harbour = lib.search("home", &SearchOptions::default()).unwrap()[0].id.clone();
        let note = lib.note(&harbour).unwrap().content.unwrap();
        assert_eq!(text::files(&note).len(), 1);
        let links = lib.connections(&harbour, false).unwrap();
        assert_eq!((links.links_to[0].title.as_str(), links.linked_from[0].title.as_str()), ("Mai", "Mai"));
    }

    #[test]
    fn files_clippings_together() {
        let lib = library();
        let clip = |title: &str| {
            Clip {
            title: title.into(),
            url: "https://example.org/a".into(),
            html: "<p>Salt was <b>money</b>.</p><img src='https://example.org/s.gif' alt='Salt'><img src='https://example.org/gone.png' alt='Gone'>".into(),
            tags: vec!["Research".into()],
            images: vec![ClipImage { url: "https://example.org/s.gif".into(), data: "R0lGODlh".into() }],
        }
        };
        lib.clip(clip("One")).unwrap();
        let id = lib.clip(clip("Two")).unwrap();
        let shelf = &lib.children(ROOT).unwrap()[0].id;
        assert_eq!(lib.titles(shelf), ["Two", "One"]);
        let note = lib.note(&id).unwrap();
        assert_eq!(note.meta["url"], "https://example.org/a");
        let content = note.content.unwrap();
        assert_eq!(text::files(&content).len(), 1);
        assert!(content.to_string().contains("https://example.org/gone.png"));
    }

    #[test]
    fn backups_open_as_libraries() {
        let lib = library();
        lib.add_text(ROOT, "One", &["Kept."]);
        assert!(lib.backup_if_due(3).unwrap());
        assert!(!lib.backup_if_due(3).unwrap());
        let backup = fs::read_dir(lib.dir().join("backups")).unwrap().next().unwrap().unwrap().path();
        let copy = lib.dir.path().join("copy");
        fs::create_dir_all(&copy).unwrap();
        fs::copy(backup, copy.join("library.db")).unwrap();
        let again = Library::open(&Options { dir: copy, device_file: lib.dir.path().join("other.json") }).unwrap();
        assert_eq!(again.search("kept", &SearchOptions::default()).unwrap().len(), 1);
    }
}
