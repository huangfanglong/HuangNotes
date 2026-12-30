//! Files on the disk: choosing them, and where to save one.

use std::path::PathBuf;

use futures::channel::oneshot;
use huangnotes_base::api::{self, Result};
use huangnotes_base::types::{FileInfo, ImportReport};
use huangnotes_base::{CallError, Window, time, with};
use rune::{FileDialogOptions, Tx};
use serde_json::json;

use crate::underway;

/// Files that go together, by the ends of their names.
pub struct FileKind {
    name: &'static str,
    ends: &'static [&'static str],
}

/// What a text can show.
pub const MEDIA: FileKind = FileKind {
    name: "Pictures, video and sound",
    ends: &[
        "png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "mp4", "m4v", "mov", "webm", "mp3", "m4a", "ogg", "wav",
        "flac",
    ],
};

pub const PICTURES: FileKind = FileKind { name: "Pictures", ends: &["png", "jpg", "jpeg", "gif", "webp", "avif"] };

pub const DOCUMENTS: FileKind =
    FileKind { name: "Documents", ends: &["docx", "epub", "md", "markdown", "html", "htm", "txt"] };

type Send<T> = oneshot::Sender<Result<Option<T>, rune::FileDialogError>>;

/// Shows a dialog of the system and waits for its answer. Nothing if the user backed out.
async fn show<T: 'static>(open: impl FnOnce(&mut Tx, Send<T>) + 'static) -> Result<Option<T>> {
    let (send, receive) = oneshot::channel();
    with(move |_, tx| open(tx, send)).await;
    match receive.await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(error)) => Err(CallError::new("dialog", format!("The files couldn't be shown ({error})."))),
        Err(_) => Ok(None),
    }
}

pub async fn choose(kind: &'static FileKind, several: bool) -> Result<Vec<PathBuf>> {
    let options = FileDialogOptions::new().filter(kind.name, kind.ends);
    let chosen = if several {
        show(move |tx, send| {
            tx.open_files(options, move |_: &mut Window, answer, _| drop(send.send(answer)));
        })
        .await?
    } else {
        show(move |tx, send| {
            tx.open_file(options, move |_: &mut Window, answer, _| {
                drop(send.send(answer.map(|path| path.map(|path| vec![path]))));
            });
        })
        .await?
    };
    Ok(chosen.unwrap_or_default())
}

pub async fn choose_folder() -> Result<Option<PathBuf>> {
    show(|tx, send| {
        tx.open_folder(FileDialogOptions::new(), move |_: &mut Window, answer, _| drop(send.send(answer)));
    })
    .await
}

/// Asks where to save a file.
pub async fn choose_path(name: &str) -> Result<Option<PathBuf>> {
    let end = name.rsplit('.').next().unwrap_or_default().to_owned();
    let options = FileDialogOptions { file_name: Some(name.into()), ..FileDialogOptions::new() }
        .filter(end.to_uppercase(), &[&end]);
    let path = show(move |tx, send| {
        tx.save_file(options, move |_: &mut Window, answer, _| drop(send.send(answer)));
    })
    .await?;
    // Not every system adds the end by itself.
    Ok(path.map(|path| if path.extension().is_some() { path } else { path.with_extension(end) }))
}

/// Lets the user choose files and stores them in the library. Empty if they backed out.
pub async fn add_media(kind: &'static FileKind, several: bool) -> Result<Vec<FileInfo>> {
    let paths = choose(kind, several).await?;
    if paths.is_empty() { Ok(Vec::new()) } else { api::call("file.add", json!({ "paths": paths })).await }
}

pub async fn add_picture() -> Result<Option<FileInfo>> {
    Ok(add_media(&PICTURES, false).await?.into_iter().next())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Files,
    Folder,
}

/// Lets the user choose documents or a folder, and imports them. Nothing if they backed
/// out.
pub async fn import(source: Source, parent: String, as_book: bool) -> Result<Option<ImportReport>> {
    let paths = match source {
        Source::Files => choose(&DOCUMENTS, true).await?,
        Source::Folder => choose_folder().await?.into_iter().collect(),
    };
    if paths.is_empty() {
        return Ok(None);
    }
    api::call("import.paths", json!({ "paths": paths, "parent": parent, "asBook": as_book })).await.map(Some)
}

/// Saves a text where the user wants it. False if they backed out.
pub async fn save_text(name: &str, text: String) -> Result<bool> {
    let Some(path) = choose_path(name).await? else { return Ok(false) };
    api::tell("export.text", json!({ "path": path, "text": text })).await?;
    Ok(true)
}

/// Exports a note or a book. False if the user backed out.
pub async fn export(id: &str, format: &str) -> Result<bool> {
    let name: String = api::call("export.name", json!({ "id": id, "format": format })).await?;
    if !underway::agreed(id, "Export").await? {
        return Ok(false);
    }
    let Some(path) = choose_path(&name).await? else { return Ok(false) };
    api::tell("export.path", json!({ "id": id, "format": format, "path": path })).await?;
    Ok(true)
}

pub async fn save_backup() -> Result<bool> {
    let Some(path) = choose_path(&format!("HuangNotes {}.db", time::today())).await? else { return Ok(false) };
    api::tell("library.backup", json!({ "path": path })).await?;
    Ok(true)
}

/// Opens a web address in the user's browser. Other addresses are left alone.
pub fn open_outside(address: &str, w: &mut Window, tx: &mut Tx) {
    let start = address.to_lowercase();
    let known = ["http:", "https:", "mailto:"].iter().any(|scheme| start.starts_with(scheme));
    if known && let Err(error) = tx.open_url(address) {
        w.fail(&CallError::new("open", format!("The address couldn't be opened ({error}).")));
    }
}
