//! What every part of the interface is made of: colours, type, icons and the
//! small controls, the way to the core, and work that goes on beside the window.
//!
//! Nothing in here knows what a note or a sheet looks like.

pub mod api;
pub mod face;
pub mod fonts;
pub mod icons;
pub mod keyboard;
pub mod look;
pub mod outside;
pub mod pictures;
pub mod spelling;
pub mod tasks;
pub mod testing;
pub mod theme;
pub mod time;
pub mod types;
pub mod ui;
pub mod window;
pub mod words;

pub use api::{CallError, Core};
pub use theme::Theme;
pub use window::{Id, Window, attempt, with};
