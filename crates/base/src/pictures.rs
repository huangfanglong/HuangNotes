//! Pictures of the library. A view asks for one by its name, and shows it once it is
//! there.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use rune::{El, Image, ImageCache, SurfaceFit, el};

use crate::api;
use crate::tasks::{self, spawn};
use crate::window::{Window, with};

/// How many stay in memory, also when nobody looks at them any more.
const MOST: usize = 80;

enum State {
    Asked,
    /// It may come with a later sync.
    Missing,
    Here(Image),
}

struct Entry {
    state: State,
    /// Its size was known when a view asked last.
    sized: Cell<bool>,
    used: Cell<u64>,
}

type Key = (String, u32);

/// How far a picture is that was asked for.
#[derive(Clone)]
pub enum Picture {
    /// On its way.
    Asked,
    /// Not on this device.
    Missing,
    /// It is here but can't be shown.
    Broken,
    Here(Image),
}

pub struct Pictures {
    cache: ImageCache,
    all: RefCell<HashMap<Key, Entry>>,
    turn: Cell<u64>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self { cache: ImageCache::new(tasks::waker()), all: RefCell::default(), turn: Cell::new(0) }
    }
}

fn load(key: Key) {
    spawn(async move {
        let bytes = api::file(&key.0, Some(key.1)).await;
        with(move |w, _| {
            let state = match bytes {
                Ok(bytes) => State::Here(w.pictures.cache.load(bytes)),
                Err(_) => State::Missing,
            };
            if let Some(entry) = w.pictures.all.get_mut().get_mut(&key) {
                entry.state = state;
            }
        })
        .await;
    });
}

/// How far a stored picture is, in a copy that isn't wider than this many pixels.
pub fn state(w: &Window, hash: &str, width: u32) -> Picture {
    let key = (hash.to_owned(), width);
    let mut all = w.pictures.all.borrow_mut();
    let entry = all.entry(key.clone()).or_insert_with(|| {
        load(key);
        Entry { state: State::Asked, sized: Cell::new(false), used: Cell::new(0) }
    });
    entry.used.set(w.pictures.turn.get());
    match &entry.state {
        State::Asked => Picture::Asked,
        State::Missing => Picture::Missing,
        State::Here(image) => {
            entry.sized.set(image.size().is_some());
            if image.error().is_some() { Picture::Broken } else { Picture::Here(image.clone()) }
        }
    }
}

/// A stored picture, not wider than this many pixels. Nothing until it is there.
pub fn picture(w: &Window, hash: &str, width: u32) -> Option<Image> {
    match state(w, hash, width) {
        Picture::Here(image) => Some(image),
        _ => None,
    }
}

/// Notices pictures whose size is known now, and lets go of those that were used longest
/// ago.
pub(crate) fn follow(w: &mut Window) -> bool {
    let pictures = &mut w.pictures;
    pictures.turn.set(pictures.turn.get() + 1);
    let all = pictures.all.get_mut();
    let ready =
        |entry: &Entry| matches!(&entry.state, State::Here(image) if image.size().is_some() || image.error().is_some());
    let changed = all.values().any(|entry| !entry.sized.get() && ready(entry));
    all.values().filter(|entry| ready(entry)).for_each(|entry| entry.sized.set(true));
    if all.len() > MOST {
        let mut used: Vec<u64> = all.values().map(|entry| entry.used.get()).collect();
        used.sort_unstable();
        let limit = used[all.len() - MOST];
        let now = pictures.turn.get();
        all.retain(|_, entry| entry.used.get() >= limit || now - entry.used.get() < 3);
    }
    changed
}

/// Asks once more for pictures that weren't on this device yet.
pub fn retry(w: &mut Window) {
    w.pictures.all.get_mut().retain(|_, entry| !matches!(entry.state, State::Missing));
}

/// A picture that fills its place and is cut where it doesn't fit.
pub fn filling(w: &Window, hash: &str, width: u32) -> El {
    match picture(w, hash, width) {
        Some(image) => el().pixels_fit(image.pixels(), SurfaceFit::Fill),
        None => el(),
    }
}
