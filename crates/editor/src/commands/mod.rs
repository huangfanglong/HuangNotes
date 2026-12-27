//! What can be done to a text. Every command changes an edit and says whether there was
//! something to do. If there wasn't, the edit is as it was before.
//!
//! A port of prosemirror-commands and prosemirror-schema-list (MIT licence, by Marijn
//! Haverbeke and others) and of the commands of TipTap (MIT licence, by überdosis).

mod base;
mod blocks;
mod lists;
mod marks;

pub use base::*;
pub use blocks::*;
pub use lists::*;
pub use marks::*;
