//! A remote is a dumb store of immutable objects. HuangNotes encrypts every
//! object before it gets here, so a remote sees names, sizes and times only.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

mod folder;
mod memory;

pub use folder::{Carrier, FolderRemote};
pub use memory::MemoryRemote;

/// One object as the remote knows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteObject {
    /// Chosen by the writer. See [`valid_name`].
    pub name: String,
    /// Whatever the remote needs to find the object again: a message id, a UID, a path.
    pub locator: String,
    pub size: u64,
}

/// Objects found by [`Remote::list`].
#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// Oldest first where the remote has an order.
    pub objects: Vec<RemoteObject>,
    /// Pass to the next `list` call to skip what was already returned. A remote
    /// without a usable order returns `None` and lists everything each time.
    pub cursor: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Largest object `put` accepts, in bytes.
    pub max_object: usize,
    /// Shortest sensible pause between two automatic pushes, in seconds.
    pub push_interval: u64,
    /// Pause between two checks for changes made elsewhere, in seconds.
    pub poll_interval: u64,
    /// How long something stays after it was replaced, in seconds. Where another
    /// program carries the files, they may arrive in any order.
    pub settle: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    /// No connection right now. Trying again later is enough.
    #[error("Can't reach {0}.")]
    Offline(String),
    /// The remote asked for a pause.
    #[error("The service asked to wait {0} seconds.")]
    Wait(u64),
    /// The user has to sign in again.
    #[error("{0}")]
    SignedOut(String),
    /// The object is gone.
    #[error("{0} is no longer stored on the remote.")]
    Missing(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T, E = RemoteError> = std::result::Result<T, E>;

#[async_trait]
pub trait Remote: Send + Sync {
    fn limits(&self) -> Limits;

    /// Lists objects added since `cursor`, or all of them for `None`. Objects
    /// that aren't ours are left out.
    async fn list(&self, cursor: Option<&str>) -> Result<Listing>;

    /// Stores an object. It must be complete and visible to `list` on return.
    /// Storing the same name twice may leave two copies; readers cope.
    async fn put(&self, name: &str, body: Vec<u8>) -> Result<RemoteObject>;

    async fn get(&self, object: &RemoteObject) -> Result<Vec<u8>>;

    /// Deletes objects. One that is already gone is not an error.
    async fn delete(&self, objects: &[RemoteObject]) -> Result<()>;

    /// Which of these objects have gone on from here, where another program
    /// carries the files. `None` if nobody does or it can't be told.
    async fn carried(&self, _objects: &[RemoteObject]) -> Option<Vec<bool>> {
        None
    }
}

/// Object names travel as file names, message captions and mail subjects, so
/// they stay within lowercase ASCII letters, digits, `-` and `.`, start with
/// `hn1-` and hold at most 120 characters.
pub fn valid_name(name: &str) -> bool {
    name.len() <= 120
        && name.starts_with("hn1-")
        && name.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.'))
        && !name.contains("..")
}
