//! The text editor: a document as a tree of nodes, edits of it that can be undone, and
//! a page that draws it and takes keys.

pub mod change;
pub mod clip;
pub mod commands;
pub mod edit;
pub mod find;
mod history;
pub mod host;
pub mod keys;
pub mod model;
pub mod page;
pub mod select;
pub mod state;
pub mod table;
pub mod typing;
