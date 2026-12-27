//! The document: a tree of nodes that never change, positions in it, and what may
//! stand where. A port of the parts of ProseMirror (MIT licence, by Marijn Haverbeke
//! and others) that the notes were written with, so that the same edits lead to the
//! same documents.
//!
//! A position counts what lies before it: a byte of text as one, and the beginning
//! and the end of every other node as one each.

mod content;
mod json;
mod kind;
mod mark;
mod node;
mod pos;
mod slice;

pub use content::Match;
pub use json::Unknown;
pub use kind::{Kind, MarkKind};
pub use mark::{Mark, Marks};
pub use node::{Attrs, Fragment, Node};
pub use pos::{NodeRange, Pos};
pub use slice::{Slice, Wrong};
