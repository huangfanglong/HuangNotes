//! The window: tree, tabs, notes, panels, books, settings and dialogs.
//!
//! What it knows is in `state`, how it looks in `views`. `follow` does what follows from
//! a change, such as reading what a page needs that has just been opened. `start` puts it
//! all into a window and opens the library that `api::connect` was given.

pub mod commands;
pub mod editors;
pub mod embeds;
pub mod export;
pub mod files;
mod follow;
pub mod icons;
pub mod looks;
pub mod print;
pub mod qr;
pub mod reader;
pub mod rowmenu;
mod start;
pub mod state;
pub mod sync;
mod underway;
pub mod views;

pub use start::{Events, Stage, Start, Themed, leave, root, stage, start};
