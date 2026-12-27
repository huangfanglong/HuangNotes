//! The way from the window to the core, and what only a program can do for a window.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use huangnotes_app::App;
use huangnotes_base::api::{self, Core, Done};
use huangnotes_base::types::FileInfo;
use huangnotes_base::{CallError, Window};
use huangnotes_core::OpenFile;
use rune::{AppHandle, ByteStream, MediaStream, Tx};
use serde_json::Value;
use tokio::runtime::Handle;

use crate::clipper::Clipper;
use crate::print;
use crate::scrap::Scraps;

/// How long the last sync may take once the window is gone.
const LAST_SYNC: Duration = Duration::from_secs(15);

/// The window is gone, and only the last sync is left.
static ENDING: AtomicBool = AtomicBool::new(false);
/// The program was started once more meanwhile.
static AGAIN: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
pub struct Desktop {
    runtime: Handle,
    app: Arc<App>,
    clipper: Arc<Clipper>,
    /// Texts that couldn't be saved.
    drafts: Scraps,
    /// Pages that are being printed.
    prints: Scraps,
    window: AppHandle<Window>,
}

/// The program was started a second time. Its window comes to the front, but not one that is
/// about to go for good. Then the program begins anew as soon as it has ended.
pub fn on_reopen(_: &mut Window, _: bool, _: &mut Tx) -> bool {
    let ending = ENDING.load(Ordering::SeqCst);
    AGAIN.fetch_or(ending, Ordering::SeqCst);
    ending
}

fn failure(error: huangnotes_app::CallError) -> CallError {
    CallError::new(error.code, error.message)
}

fn text<'a>(args: &'a Value, name: &str) -> Result<&'a str, CallError> {
    args.get(name).and_then(Value::as_str).ok_or_else(|| CallError::new("call", format!("“{name}” is missing.")))
}

impl Desktop {
    pub fn start(runtime: Handle, app: Arc<App>, data: PathBuf, window: AppHandle<Window>) -> Self {
        let prints = Scraps::new(data.join("print"), "html");
        // Whatever was printed last time has been read by now.
        prints.clear();
        Self {
            clipper: Clipper::start(&runtime, app.clone()),
            drafts: Scraps::new(data.join("drafts"), "json"),
            prints,
            runtime,
            app,
            window,
        }
    }

    async fn answer(&self, command: &str, args: Value) -> Result<Value, CallError> {
        let written = |e: std::io::Error| CallError::new("disk", format!("The file couldn't be written ({e})."));
        match command {
            "draft.get" => {
                let draft = self.drafts.read(text(&args, "id")?);
                Ok(draft.and_then(|draft| serde_json::from_str(&draft).ok()).unwrap_or_default())
            }
            "draft.set" => {
                self.drafts.write(text(&args, "id")?, &args["draft"].to_string()).map_err(written)?;
                Ok(Value::Null)
            }
            "draft.remove" => {
                self.drafts.remove(text(&args, "id")?);
                Ok(Value::Null)
            }
            "print.page" => {
                let (name, html) = (format!("page{}", huangnotes_base::time::now()), text(&args, "html")?);
                let title = args["title"].as_str().unwrap_or_default().to_owned();
                let page = print::Page { title, html: html.to_owned(), folder: self.prints.folder().join(&name) };
                match print::show(page).await {
                    Ok(()) => return Ok(Value::Null),
                    Err(error) => tracing::warn!("a browser has to print: {error}"),
                }
                let path = self.prints.write(&name, html).map_err(written)?;
                Ok(path.display().to_string().into())
            }
            "clipper.status" => Ok(self.clipper.status().await),
            "clipper.set" => self.clipper.set(args["on"] == true).await.map_err(failure),
            "app.close" => {
                self.end().await;
                Ok(Value::Null)
            }
            _ => self.app.call(command, args).await.map_err(failure),
        }
    }

    /// Ends the program once what was written is synced, if that is possible.
    async fn end(&self) {
        if ENDING.swap(true, Ordering::SeqCst) {
            return;
        }
        // The window goes at once; the last sync needs nobody to watch it.
        self.window.hide();
        self.app.close(LAST_SYNC).await;
        self.prints.clear();
        if AGAIN.load(Ordering::SeqCst) {
            self.window.relaunch();
        } else {
            self.window.quit();
        }
        // In case the window doesn't let go.
        tokio::time::sleep(Duration::from_secs(3)).await;
        std::process::exit(0);
    }
}

/// A stored video or sound that a player reads piece by piece.
struct Stored {
    file: Mutex<OpenFile>,
    size: u64,
    mime: String,
}

impl ByteStream for Stored {
    fn len(&self) -> u64 {
        self.size
    }

    fn mime(&self) -> &str {
        &self.mime
    }

    fn ext(&self) -> &str {
        api::ending(&self.mime)
    }

    fn read_at(&self, offset: u64, to: &mut [u8]) -> std::io::Result<usize> {
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let bytes = file.read(offset, to.len()).map_err(std::io::Error::other)?;
        to[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}

impl Core for Desktop {
    fn call(&self, command: &str, args: Value, done: Done<Value>) {
        let (this, command) = (self.clone(), command.to_owned());
        self.runtime.spawn(async move {
            let asked = Instant::now();
            let answer = this.answer(&command, args).await;
            tracing::debug!("{command} took {:?}", asked.elapsed());
            done.send(answer);
        });
    }

    fn file(&self, hash: &str, width: Option<u32>, done: Done<Vec<u8>>) {
        let (app, hash) = (self.app.clone(), hash.to_owned());
        self.runtime.spawn(async move {
            let response = app.media(&hash, width, None).await;
            let found = response.status().is_success();
            done.send(if found {
                Ok(response.into_body())
            } else {
                Err(CallError::new("missing", "This file isn't on this device yet."))
            });
        });
    }

    fn stream(&self, file: &FileInfo) -> Option<MediaStream> {
        let open = self.app.lib.open_file(&file.hash).ok()?;
        let stored = Stored { file: Mutex::new(open), size: file.size, mime: file.mime.clone() };
        Some(MediaStream::new(Arc::new(stored)))
    }

    fn store(&self, name: &str, bytes: Vec<u8>, done: Done<FileInfo>) {
        let (app, name) = (self.app.clone(), name.to_owned());
        self.runtime.spawn_blocking(move || {
            let stored = app.begin_upload(&name).and_then(|id| {
                app.write_upload(id, &bytes).inspect_err(|_| app.cancel_upload(id))?;
                app.finish_upload(id)
            });
            let info = stored.map_err(failure).and_then(|info| {
                let info = serde_json::to_value(info).and_then(serde_json::from_value);
                info.map_err(|e| CallError::new("call", e.to_string()))
            });
            done.send(info);
        });
    }
}
