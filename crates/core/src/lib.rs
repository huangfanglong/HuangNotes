//! The library: notes, their tree, history, search, files, encryption and sync.
//! Everything here is synchronous except the sync engine.

mod book;
mod content;
mod crypto;
mod db;
mod error;
mod files;
mod fonts;
mod history;
mod ids;
mod library;
mod links;
mod notes;
mod order;
mod protect;
mod search;
pub mod sync;
mod transfer;
mod trash;
mod writing;

pub use book::{FindResult, OutlineRow, ReadingPart, TextPart};
pub use content::Saved;
pub use crypto::{Key, WrappedKey};
pub use error::{Error, Result};
pub use files::{FileInfo, OpenFile, Upload};
pub use fonts::{FontFile, FontSource};
pub use history::Revision;
pub use library::{Changes, Library, Options, Place, Totals};
pub use links::{Backlink, Connections, Graph, Relation};
pub use notes::{Crumb, NewNote, Note, Removed, Row, Trashed};
pub use protect::ProtectStatus;
pub use search::{Found, SearchOptions};
pub use transfer::{Clip, ExportFormat, Exported, ImportReport};
pub use writing::Day;

/// The note everything hangs from. It exists on every device and never syncs.
pub const ROOT: &str = "root";
