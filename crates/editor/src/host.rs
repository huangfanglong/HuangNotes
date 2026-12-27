//! What a text needs from the app around it. The app puts a [`Host`] into its window;
//! without one, texts can be written, but nothing leads out of them.

use std::future::Future;
use std::pin::Pin;

use huangnotes_base::Window;
use huangnotes_base::types::{FileInfo, Found, Kind};
use rune::{El, Tx, el};

pub type Later<T> = Pin<Box<dyn Future<Output = T>>>;

/// Where a new note goes that is made while writing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Inside the one being written, to be shown in its text.
    Inside,
    /// With the notes about people and places of the same book, or beside the one being
    /// written.
    Shelf,
}

#[derive(Clone, Copy)]
pub struct Host {
    /// Opens a note, in this place or beside it.
    pub open: fn(&mut Window, note: &str, beside: bool, tx: &mut Tx),
    /// Makes a note that isn't part of the manuscript. Nothing if that failed, which has
    /// been said then.
    pub create: fn(own: &str, place: Place, kind: Kind, title: &str) -> Later<Option<String>>,
    /// Asks for pictures, videos or sound and stores them.
    pub choose: fn(several: bool) -> Later<Vec<FileInfo>>,
    /// The sign of a note in a list.
    pub icon: fn(&Found) -> String,
    /// How a note looks inside a text, and how high it is there.
    pub show: fn(&Window, note: &str, width: f32) -> El,
    pub height: fn(&Window, note: &str, width: f32) -> f32,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            open: |_, _, _, _| {},
            create: |_, _, _, _| Box::pin(async { None }),
            choose: |_| Box::pin(async { Vec::new() }),
            icon: |_| "file-text".into(),
            show: |_, _, _| el(),
            height: |_, _, _| 38.0,
        }
    }
}

pub fn host(w: &Window) -> Host {
    if w.has::<Host>() { *w.the::<Host>() } else { Host::default() }
}
