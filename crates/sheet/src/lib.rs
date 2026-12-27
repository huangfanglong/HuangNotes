//! Spreadsheets: cells with formulas, dates and looks, and the grid they are edited in.
//!
//! [`Sheet`] is one that is open, [`view()`] shows it. [`preview`] is the small table that
//! notes show, and [`to_csv`] writes what other programs read.

mod address;
mod calculator;
mod clipboard;
mod collate;
mod commands;
mod content;
mod dates;
mod edits;
mod entry;
mod evaluate;
mod fill;
mod format;
mod formula;
mod functions;
mod geometry;
mod html;
mod keys;
mod lexer;
mod line;
mod lookup;
mod measure;
mod numbers;
mod pointer;
mod preview;
mod references;
mod selection;
mod sheet;
mod table;
mod totals;
mod transfer;
mod typing;
mod users;
mod values;
mod view;

pub use preview::to_csv;
pub use sheet::Sheet;
pub use view::{Spelling, enter, preview, preview_rows, view};
