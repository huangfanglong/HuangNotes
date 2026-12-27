//! The one way to the core. A desktop app has it in the same process, a page in a
//! browser reaches it through the HuangNotes server that served the page.

use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::tasks::{Reply, answer};
use crate::types::FileInfo;

/// Why something didn't work, in a sentence to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallError {
    pub code: String,
    pub message: String,
}

impl CallError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CallError {}

pub type Result<T, E = CallError> = std::result::Result<T, E>;
pub type Done<T> = Reply<Result<T>>;

/// What the interface needs from around it. Answers may come from any thread.
pub trait Core: Send + Sync + 'static {
    /// One of the commands in crates/app.
    fn call(&self, command: &str, args: Value, done: Done<Value>);

    /// The bytes of a stored file; `width` asks for a smaller copy of a picture.
    fn file(&self, hash: &str, width: Option<u32>, done: Done<Vec<u8>>);

    /// Stores a file in the library.
    fn store(&self, name: &str, bytes: Vec<u8>, done: Done<FileInfo>);

    /// A stored video or sound, to be read piece by piece while it plays. Without this the
    /// whole file is fetched first.
    fn stream(&self, _file: &FileInfo) -> Option<rune::MediaStream> {
        None
    }

    /// Whether this is the desktop app, which can reach the disk.
    fn desktop(&self) -> bool {
        true
    }
}

thread_local! {
    static CORE: RefCell<Option<Arc<dyn Core>>> = const { RefCell::new(None) };
}

/// The core for everything on this thread.
pub fn connect(core: Arc<dyn Core>) {
    CORE.set(Some(core));
}

pub fn core() -> Arc<dyn Core> {
    CORE.with_borrow(|core| core.clone()).expect("the interface is connected to a core")
}

fn gone() -> CallError {
    CallError::new("call", "The library didn't answer.")
}

pub async fn call<T: DeserializeOwned>(command: &str, args: impl Serialize) -> Result<T> {
    let wrong = |e: serde_json::Error| CallError::new("call", format!("The answer to {command} can't be read ({e})."));
    let args = serde_json::to_value(args).map_err(wrong)?;
    let (reply, answer) = answer();
    core().call(command, args, reply);
    serde_json::from_value(answer.await.unwrap_or_else(|| Err(gone()))?).map_err(wrong)
}

/// A command that answers nothing of interest.
pub async fn tell(command: &str, args: impl Serialize) -> Result<()> {
    call::<Value>(command, args).await.map(|_| ())
}

pub async fn file(hash: &str, width: Option<u32>) -> Result<Vec<u8>> {
    let (reply, answer) = answer();
    core().file(hash, width, reply);
    answer.await.unwrap_or_else(|| Err(gone()))
}

/// A stored video or sound, ready to be played.
pub async fn stream(hash: &str) -> Result<rune::MediaStream> {
    let info: Option<FileInfo> = call("file.info", serde_json::json!({ "hash": hash })).await?;
    let info = info
        .filter(|info| info.here)
        .ok_or_else(|| CallError::new("missing", "This file isn’t on this device yet."))?;
    if let Some(stream) = core().stream(&info) {
        return Ok(stream);
    }
    let bytes = file(hash, None).await?;
    let ending = ending(&info.mime);
    Ok(rune::MediaStream::from_bytes(bytes.into(), info.mime, ending))
}

/// How the name of such a file usually ends. A player goes by that.
pub fn ending(mime: &str) -> &'static str {
    match mime {
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "audio/flac" => "flac",
        "video/quicktime" => "mov",
        "video/webm" => "webm",
        _ => "mp4",
    }
}

pub async fn store(name: &str, bytes: Vec<u8>) -> Result<FileInfo> {
    let (reply, answer) = answer();
    core().store(name, bytes, reply);
    answer.await.unwrap_or_else(|| Err(gone()))
}
