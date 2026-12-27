//! The page of a text: how it is set, drawn and written on.

mod act;
mod bars;
mod block;
mod code;
mod divide;
mod draw;
mod finding;
mod flow;
mod hand;
mod lists;
mod margin;
mod media;
mod menu;
mod moving;
mod paste;
mod peek;
mod shown;
mod text;
mod view;

pub use finding::find_bar;
pub use paste::Dragged;
pub use text::{Comment, Counted, Heading, Part, Setting, Text, Tone, Toned, blank, plain_setting};
pub use view::{Around, show, view};
