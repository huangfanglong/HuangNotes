//! Shapes the core sends. Names follow the structs in crates/core and crates/app.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::look::OwnLook;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Root,
    #[default]
    Text,
    Book,
    Sheet,
    Mindmap,
    Sketch,
    Map,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::Text => "text",
            Self::Book => "book",
            Self::Sheet => "sheet",
            Self::Mindmap => "mindmap",
            Self::Sketch => "sketch",
            Self::Map => "map",
        }
    }
}

/// How finished a chapter is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Idea,
    Draft,
    Revised,
    Final,
}

impl Status {
    pub const ALL: [(Self, &'static str); 4] =
        [(Self::Idea, "Idea"), (Self::Draft, "First draft"), (Self::Revised, "Revised"), (Self::Final, "Final")];

    pub fn label(status: Option<Self>) -> &'static str {
        Self::ALL.iter().find(|(s, _)| Some(*s) == status).map_or("No status", |(_, label)| label)
    }
}

/// A line of the tree.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Row {
    pub id: String,
    pub parent: String,
    pub title: String,
    pub kind: Kind,
    pub has_children: bool,
    pub places: u32,
    pub protected: bool,
    pub locked: bool,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub status: Option<Status>,
    pub outside: bool,
    pub words: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Crumb {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub has_children: bool,
    pub icon: Option<String>,
    pub color: Option<String>,
    /// Kept out of the manuscript, together with everything below it.
    pub outside: bool,
    /// How texts inside this note are set, if it decides that for them.
    pub look: Option<Value>,
    /// The language that a book is written in, if it says so.
    pub language: Option<String>,
}

/// The properties of a note. Those this version doesn't know are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Meta(pub Map<String, Value>);

impl Meta {
    pub fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.as_str().filter(|text| !text.is_empty())
    }
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.0.get(name)?.as_bool()
    }
    pub fn number(&self, name: &str) -> Option<f64> {
        self.0.get(name)?.as_f64()
    }
    pub fn list(&self, name: &str) -> Vec<String> {
        let all = self.0.get(name).and_then(Value::as_array);
        all.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    }
    pub fn icon(&self) -> Option<&str> {
        self.text("icon")
    }
    pub fn status(&self) -> Option<Status> {
        serde_json::from_value(self.0.get("status")?.clone()).ok()
    }
    /// False keeps the note and everything inside it out of the manuscript.
    pub fn included(&self) -> bool {
        self.flag("include") != Some(false)
    }
    pub fn look(&self) -> OwnLook {
        OwnLook::read(self.0.get("look"))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub meta: Meta,
    pub created_at: i64,
    pub edited_at: i64,
    pub words: u32,
    pub chars: u32,
    pub protected: bool,
    pub locked: bool,
    pub trashed: bool,
    /// When it leaves the trash by itself.
    pub goes_at: Option<i64>,
    pub places: Vec<Vec<Crumb>>,
    pub content: Option<Value>,
    pub hash: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub hash: String,
    pub words: u32,
    pub chars: u32,
    pub edited_at: i64,
    pub merged: Option<Value>,
    /// Names what was sent, if it was merged with another text. Who has gone on writing
    /// meanwhile saves on top of that.
    #[serde(default)]
    pub sent: Option<String>,
    pub conflict: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    First,
    #[default]
    Last,
    After(String),
    Before(String),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutlineRow {
    pub id: String,
    pub parent: String,
    pub depth: u32,
    pub title: String,
    pub kind: Kind,
    pub words: u32,
    pub status: Option<Status>,
    pub synopsis: Option<String>,
    pub goal: Option<u32>,
    pub point_of_view: Option<String>,
    pub story_time: Option<String>,
    pub locked: bool,
    pub outside: bool,
    pub untitled: bool,
    pub has_children: bool,
    pub edited_at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    #[default]
    Auto,
    Saved,
    Cut,
    Restore,
    Replace,
    Conflict,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Revision {
    pub id: String,
    pub at: i64,
    pub reason: Reason,
    pub label: String,
    pub title: String,
    pub words: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub text: String,
    pub hit: bool,
}

/// A note that a search found, or that another one is connected with.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Found {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub has_children: bool,
    pub icon: Option<String>,
    pub words: u32,
    pub edited_at: i64,
    pub path: Vec<Crumb>,
    pub excerpt: Vec<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Relation {
    pub id: String,
    pub label: String,
    pub outgoing: bool,
    pub note: Found,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Connections {
    pub links_to: Vec<Found>,
    pub linked_from: Vec<Found>,
    pub relations: Vec<Relation>,
    pub mentions: Vec<Found>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub cover: Option<String>,
    pub words: u32,
    pub locked: bool,
    pub depth: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    #[default]
    Link,
    Relation,
    Inside,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct GraphEdge {
    pub id: Option<String>,
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Hit {
    pub before: String,
    pub text: String,
    pub after: String,
}

/// Where a word stands in one chapter of a book.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct FindResult {
    pub id: String,
    pub title: String,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileInfo {
    pub hash: String,
    pub size: u64,
    pub mime: String,
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub animated: bool,
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Trashed {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub locked: bool,
    pub trashed_at: i64,
    /// When it is deleted for good.
    pub goes_at: i64,
    pub inside: u32,
    pub words: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct WritingDay {
    pub day: String,
    pub book: String,
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ImportReport {
    pub created: Vec<String>,
    pub notes: u32,
    pub words: u32,
    pub skipped: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protection {
    #[default]
    Unset,
    Locked,
    Unlocked,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteKind {
    #[default]
    Folder,
    OneDrive,
    Telegram,
    Mail,
    Server,
    Hub,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteState {
    #[default]
    Idle,
    Syncing,
    Offline,
    Attention,
    Paused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    #[default]
    Receiving,
    Sending,
    SendingFiles,
    ReceivingFiles,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub step: Step,
    pub done: u64,
    pub total: u64,
}

/// What OneDrive or a program like it hasn't uploaded yet.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Uploading {
    pub files: u64,
    pub bytes: u64,
    pub since: Option<i64>,
}

/// Another computer stores a library of its own there.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Other {
    pub id: String,
    pub created_at: i64,
    /// Then this one can join it. Otherwise that has to be done there.
    pub older: bool,
    /// Someone said that it should stay that way.
    pub apart: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncStatus {
    pub id: i64,
    pub kind: RemoteKind,
    pub name: String,
    pub state: RemoteState,
    pub message: Option<String>,
    pub progress: Option<Progress>,
    pub synced_at: Option<i64>,
    pub waiting: u64,
    /// Bytes that the library takes up there.
    pub stored: u64,
    /// Nothing where that can't be told.
    pub uploading: Option<Uploading>,
    pub other: Option<Other>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryInfo {
    pub version: String,
    pub host: String,
    pub folder: String,
    pub notes: u32,
    pub words: u64,
    pub files: u32,
    pub file_bytes: u64,
    pub keychain: bool,
    pub protection: Protection,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Changes {
    /// Notes whose title, properties or state changed.
    pub notes: Vec<String>,
    /// Notes whose content changed, and the hash of what they hold now.
    pub content: HashMap<String, String>,
    pub parents: Vec<String>,
    pub settings: Vec<String>,
    /// Too much to list it.
    pub everything: bool,
    /// It came from another device.
    pub synced: bool,
}

/// What the core tells without being asked.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Changes(Changes),
    Sync { remotes: Vec<SyncStatus> },
    Merged { conflicts: Vec<String>, recovered: Vec<String>, rescued: Vec<String> },
    Protection { status: Protection },
    Import { notes: u32 },
}
