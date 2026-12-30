//! The commands the interface can call, by name.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use huangnotes_core::{Error, Library, ProtectStatus};
use huangnotes_doc::{Book, ImportedMedia, ImportedSource};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::error::{CallError, Result};
use crate::{App, Event, Host};

struct Args(Map<String, Value>);

impl Args {
    /// A missing argument reads as null, so `Option` makes one optional.
    fn get<T: DeserializeOwned>(&mut self, name: &str) -> Result<T> {
        let value = self.0.remove(name).unwrap_or_default();
        serde_json::from_value(value)
            .map_err(|e| CallError { code: "call", message: format!("The request has a wrong `{name}` ({e}).") })
    }

    fn text(&mut self, name: &str) -> Result<String> {
        self.get(name)
    }

    fn flag(&mut self, name: &str) -> Result<bool> {
        Ok(self.get::<Option<bool>>(name)?.unwrap_or(false))
    }
}

fn json<T: Serialize>(value: T) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

pub async fn call(app: &Arc<App>, command: &str, args: Value) -> Result<Value> {
    let mut args = Args(match args {
        Value::Object(map) => map,
        _ => Map::new(),
    });
    if command == "file.fetch" {
        return json(crate::fetch::fetch(app, &args.text("url")?).await?);
    }
    if let Some((group @ ("sync" | "telegram"), _)) = command.split_once('.') {
        return if group == "sync" {
            sync_call(app, command, &mut args).await
        } else {
            telegram_call(app, command, &mut args).await
        };
    }
    let (app, command) = (app.clone(), command.to_owned());
    tokio::task::spawn_blocking(move || library_call(&app, &command, &mut args))
        .await
        .map_err(|e| CallError { code: "library", message: format!("The command stopped unexpectedly ({e}).") })?
}

async fn sync_call(app: &Arc<App>, command: &str, a: &mut Args) -> Result<Value> {
    let sync = &app.sync;
    match command {
        "sync.status" => return json(sync.status()?),
        "sync.now" => sync.sync_now(),
        "sync.active" => sync.set_active(a.get("active")?),
        "sync.pause" => sync.pause(a.get("id")?, a.get("paused")?)?,
        "sync.trust" => sync.trust(a.get("id")?).await?,
        "sync.remove" => sync.remove(a.get("id")?).await?,
        "sync.join" => sync.join(a.get("id")?, &a.text("passphrase")?).await?,
        "sync.apart" => sync.keep_apart(a.get("id")?)?,
        "sync.prepare" => {
            let kind = a.text("kind")?;
            if matches!(kind.as_str(), "folder" | "onedrive") {
                desktop_only(app)?;
            }
            return sync.prepare(&kind, &Value::Object(std::mem::take(&mut a.0))).await;
        }
        "sync.connect" => sync.connect(&a.text("passphrase")?, a.flag("new")?).await?,
        "sync.passphrase" => sync.change_passphrase(&a.text("old")?, &a.text("new")?).await?,
        _ => return Err(unknown(command)),
    }
    Ok(Value::Null)
}

async fn telegram_call(app: &Arc<App>, command: &str, a: &mut Args) -> Result<Value> {
    let sync = &app.sync;
    match command {
        "telegram.start" => sync.telegram_start(a.get("apiId")?, &a.text("apiHash")?).await?,
        "telegram.phone" => sync.telegram_phone(&a.text("phone")?).await?,
        "telegram.code" => return sync.telegram_code(&a.text("code")?).await,
        "telegram.password" => return sync.telegram_password(&a.text("password")?).await,
        "telegram.qr" => return sync.telegram_qr().await,
        "telegram.poll" => return sync.telegram_qr_poll().await,
        _ => return Err(unknown(command)),
    }
    Ok(Value::Null)
}

fn unknown(command: &str) -> CallError {
    CallError { code: "call", message: format!("There is no command {command}.") }
}

fn desktop_only(app: &App) -> Result<()> {
    match app.host {
        Host::Desktop => Ok(()),
        Host::Server => Err(CallError::invalid("This works in the desktop app only.")),
    }
}

/// A book for reading it through.
fn printed(book: &Book, parts: Vec<Value>) -> Value {
    json!({
        "title": book.title, "subtitle": book.subtitle, "author": book.author, "language": book.language,
        "cover": book.cover, "sceneBreak": book.scene_break, "parts": parts,
    })
}

fn library_call(app: &App, command: &str, a: &mut Args) -> Result<Value> {
    let lib = &app.lib;
    match command {
        "tree.children" => return json(lib.children(&a.text("parent")?)?),
        "tree.open" => return json(lib.children_of(&a.get::<Vec<String>>("parents")?)?),

        "note.get" => return json(lib.note(&a.text("id")?)?),
        "note.create" => return json(lib.create(a.get("note")?)?),
        "note.rename" => lib.rename(&a.text("id")?, &a.text("title")?)?,
        "note.meta" => lib.set_meta(&a.text("id")?, &a.get("changes")?)?,
        "note.save" => {
            let (id, content) = (a.text("id")?, a.get::<Value>("content")?);
            if !content.is_object() {
                return Err(CallError::invalid("The note has no content to save."));
            }
            let (base, day): (Option<String>, Option<String>) = (a.get("base")?, a.get("day")?);
            return json(lib.save(&id, content, base.as_deref(), day.as_deref())?);
        }
        "note.place" => {
            lib.place(&a.text("id")?, &a.text("parent")?, &a.get::<Option<_>>("place")?.unwrap_or_default())?
        }
        "note.move" => {
            let place = a.get::<Option<_>>("place")?.unwrap_or_default();
            lib.move_note(&a.text("id")?, &a.text("from")?, &a.text("to")?, &place)?;
        }
        "note.remove" => return json(lib.remove(&a.text("id")?, &a.text("parent")?)?),
        "note.duplicate" => return json(lib.duplicate(&a.text("id")?, &a.text("parent")?)?),
        "note.inside" => return json(lib.count_inside(&a.text("id")?)?),
        "note.connections" => return json(lib.connections(&a.text("id")?, a.flag("mentions")?)?),

        "graph.around" => {
            let (id, depth, limit): (String, u32, usize) = (a.text("id")?, a.get("depth")?, a.get("limit")?);
            return json(lib.graph(&id, depth.min(6), limit.min(2000), a.flag("tree")?)?);
        }
        "graph.of" => return json(lib.graph_of(&a.get::<Vec<String>>("notes")?)?),
        "relation.add" => return json(lib.relate(&a.text("from")?, &a.text("to")?, &a.text("label")?)?),
        "relation.rename" => lib.relabel(&a.text("id")?, &a.text("label")?)?,
        "relation.remove" => lib.unrelate(&a.text("id")?)?,
        "relation.labels" => return json(lib.relation_labels()?),

        "trash.list" => return json(lib.trash()?),
        "trash.restore" => lib.restore(&a.text("id")?)?,
        "trash.purge" => lib.purge(&a.text("id")?)?,
        "trash.empty" => lib.empty_trash()?,

        "history.list" => return json(lib.revisions(&a.text("id")?)?),
        "history.get" => return json(lib.revision(&a.text("id")?)?),
        "history.compare" => return json(lib.compare(&a.text("id")?)?),
        "history.keep" => lib.keep(&a.text("id")?, &a.get::<Option<String>>("label")?.unwrap_or_default())?,
        "history.label" => lib.label_revision(&a.text("id")?, &a.text("label")?)?,
        "history.delete" => lib.delete_revision(&a.text("id")?)?,
        "history.restore" => lib.restore_revision(&a.text("id")?)?,

        "search.text" => {
            let options = a.get::<Option<_>>("options")?.unwrap_or_default();
            return json(lib.search(&a.text("query")?, &options)?);
        }
        "search.titles" => {
            let limit = a.get::<Option<u32>>("limit")?.unwrap_or(30);
            return json(lib.quick(&a.text("query")?, limit.min(200))?);
        }
        "search.tags" => return json(lib.tags()?),

        "book.outline" => return json(lib.outline(&a.text("id")?)?),
        "book.words" => return json(lib.manuscript_words(&a.text("id")?)?),
        "book.underway" => return json(lib.underway_in(&a.text("id")?)?),
        "book.read" => {
            // The interface knows the addresses of files; it fills them in.
            let url = |hash: &str, _: &str| Some(format!("media:{hash}"));
            let (book, parts) = lib.read_through(&a.text("id")?, &url)?;
            return Ok(printed(&book, parts.iter().map(|part| json!(part)).collect()));
        }
        "book.texts" => {
            let (book, parts) = lib.read_texts(&a.text("id")?)?;
            // The texts move into the answer. A whole novel is a lot to copy.
            let parts = parts.into_iter().map(|part| {
                let mut out = json!({ "id": part.id, "title": part.title, "level": part.level });
                out["doc"] = part.doc;
                if !part.look.is_empty() {
                    out["look"] = Value::Object(part.look);
                }
                if let Some(title) = part.underway {
                    out["underway"] = title.into();
                }
                out
            });
            return Ok(printed(&book, parts.collect()));
        }
        "book.find" => return json(lib.find(&a.text("id")?, &a.get("query")?)?),
        "book.replace" => {
            return json(lib.replace(&a.get("notes")?, &a.get("query")?, &a.text("with")?)?);
        }

        "writing.days" => return json(lib.writing_days(&a.text("from")?, &a.text("to")?)?),

        "file.info" => return json(lib.file(&a.text("hash")?)?),
        "file.add" => {
            desktop_only(app)?;
            let paths: Vec<PathBuf> = a.get("paths")?;
            let added = paths.iter().map(|p| lib.add_file_from(p)).collect::<Result<Vec<_>, Error>>()?;
            return json(added);
        }

        // The fonts of this computer, and those that already travel with notes.
        "font.list" => {
            desktop_only(app)?;
            return json(crate::fonts::list());
        }
        "font.take" => {
            desktop_only(app)?;
            let name = a.text("name")?;
            return json(lib.add_font(&name, &crate::fonts::styles(&name))?);
        }
        "font.used" => return json(lib.fonts()?),

        "convert.markdown" => {
            // Pasted text. Pictures it names stay out unless they are web addresses.
            let (mut doc, media) = huangnotes_doc::markdown::parse(&a.text("text")?);
            fetch_later(&mut doc, &media);
            return Ok(doc);
        }
        "note.markdown" => {
            let note = lib.note(&a.text("id")?)?;
            let doc = note.content.ok_or(Error::Locked)?;
            return json(huangnotes_doc::markdown::render(&doc, &|_| None, &|_| None));
        }

        "import.paths" => {
            desktop_only(app)?;
            let (paths, parent, as_book): (Vec<PathBuf>, String, bool) =
                (a.get("paths")?, a.text("parent")?, a.flag("asBook")?);
            let report = lib.import(&paths, &parent, as_book, &|notes| app.emit(Event::Import { notes }))?;
            return json(report);
        }
        "export.path" => {
            desktop_only(app)?;
            let exported = lib.export(&a.text("id")?, a.get("format")?)?;
            let path: PathBuf = a.get("path")?;
            std::fs::write(&path, exported.bytes)?;
        }
        "export.name" => return json(lib.export_name(&a.text("id")?, a.get("format")?)?),
        // Sheets and mind maps are drawn by the interface, so it writes them too.
        "export.text" => {
            desktop_only(app)?;
            let path: PathBuf = a.get("path")?;
            if !path.extension().is_some_and(|e| e == "csv" || e == "svg") {
                return Err(CallError::invalid("The name has to end in .csv or .svg."));
            }
            std::fs::write(&path, a.text("text")?)?;
        }

        "library.info" => return info(app, lib),
        "license.text" => return Ok(crate::license::text(a.flag("parts")?)),
        "library.backup" => {
            desktop_only(app)?;
            lib.backup(&a.get::<PathBuf>("path")?)?;
        }
        "setting.get" => return Ok(lib.setting(&a.text("key")?)?.unwrap_or_default()),
        "setting.list" => {
            let begin = a.text("begin")?;
            if !begin.ends_with(':') || begin.starts_with("protection") {
                return Err(unknown(command));
            }
            let all = lib.settings_with(&begin)?.into_iter();
            return json(all.map(|(key, value)| json!({ "key": key, "value": value })).collect::<Vec<_>>());
        }
        "setting.set" => {
            let key = a.text("key")?;
            if key.starts_with("protection") {
                return Err(unknown(command));
            }
            lib.set_setting(&key, &a.get("value")?)?;
        }
        "local.get" => return Ok(lib.local(&a.text("key")?)?.unwrap_or_default()),
        "local.set" => lib.set_local(&a.text("key")?, &a.get("value")?)?,

        "protect.status" => return json(lib.protection()?),
        "protect.touch" => *app.last_use.lock() = Instant::now(),
        "protect.set" | "protect.unlock" | "protect.change" | "protect.lock" => {
            match command {
                "protect.set" => lib.set_password(&a.text("password")?)?,
                "protect.unlock" => lib.unlock(&a.text("password")?)?,
                "protect.change" => lib.change_password(&a.text("old")?, &a.text("new")?)?,
                _ => lib.lock()?,
            }
            *app.last_use.lock() = Instant::now();
            let status = lib.protection()?;
            app.emit(Event::Protection { status });
            if status == ProtectStatus::Unlocked {
                // Both may have been waiting for that.
                app.settle_files();
                app.sync.sync_now();
            }
            return json(status);
        }
        "protect.note" => lib.protect(&a.text("id")?, a.get("on")?, a.flag("inside")?)?,
        "protect.seal" => return json(lib.seal_draft(&a.text("id")?, &a.text("text")?)?),
        "protect.open" => return json(lib.open_draft(&a.text("id")?, &a.text("sealed")?)?),

        _ => return Err(unknown(command)),
    }
    Ok(Value::Null)
}

/// Marks pictures on the web the way the editor does, which then fetches them.
fn fetch_later(node: &mut Value, media: &[ImportedMedia]) {
    if let Some(key) = node.pointer("/attrs/file").and_then(Value::as_str).and_then(|f| f.strip_prefix("import:")) {
        let url = media.iter().find(|m| m.key == key).and_then(|m| match &m.source {
            ImportedSource::Url(url) if url.starts_with("http") => Some(format!("fetch:{url}")),
            _ => None,
        });
        node["attrs"]["file"] = url.unwrap_or_default().into();
    }
    if let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) {
        content.iter_mut().for_each(|child| fetch_later(child, media));
        content.retain(|child| child["type"] != "figure" || child["attrs"]["file"] != "");
    }
}

fn info(app: &App, lib: &Library) -> Result<Value> {
    let totals = lib.totals()?;
    json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "host": app.host,
        "folder": lib.dir(),
        "notes": totals.notes,
        "words": totals.words,
        "files": totals.files,
        "fileBytes": totals.file_bytes,
        "keychain": app.secrets.in_keychain,
        "protection": lib.protection()?,
    }))
}
