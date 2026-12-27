//! The pictures in sketches. Their files are in the library, like those of all notes, and
//! are fetched and decoded once for all sketches that show them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use huangnotes_base::{api, tasks};
use rune::{Image, ImageCache, ImageLimits};
use serde_json::{Map, Value, json};

use crate::element::Name;

/// A file of the library that shows in a sketch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// Empty as long as the file is being stored.
    pub hash: String,
    pub mime: String,
}

/// The pictures of a sketch, by the name that its elements have for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pictures(pub HashMap<Name, Picture>);

#[derive(Clone)]
pub enum State {
    /// On its way.
    Asked,
    /// Not on this device, or not a picture that can be read.
    Missing,
    Here(Image),
}

struct Store {
    cache: ImageCache,
    all: HashMap<String, State>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store {
        // Whoever waits for a picture wakes the window, see `decode`.
        cache: ImageCache::new(Arc::new(|| {})).with_default_limits(ImageLimits::new().with_first_frame_only(true)),
        all: HashMap::new(),
    });
}

/// Decodes a picture beside the window.
async fn decode(bytes: Vec<u8>) -> State {
    let image = STORE.with_borrow(|store| store.cache.load(bytes));
    let (reply, answer) = tasks::answer();
    let waiting = image.clone();
    let work = move || reply.send(waiting.wait().is_ok());
    if rune::task::spawn("picture", work).is_err() {
        return State::Missing;
    }
    if answer.await == Some(true) { State::Here(image) } else { State::Missing }
}

/// What a picture is called here until the library has given it a name.
fn new_name(id: &str) -> String {
    format!("new {id}")
}

/// Shows a picture that was just added, while it is being stored.
pub fn show_new(id: &str, image: Image) {
    STORE.with_borrow_mut(|store| store.all.insert(new_name(id), State::Here(image)));
}

/// It is stored, and needn't be fetched again.
pub fn stored(id: &str, hash: &str) {
    STORE.with_borrow_mut(|store| {
        if let Some(state) = store.all.remove(&new_name(id)) {
            store.all.insert(hash.into(), state);
        }
    });
}

/// How large a picture is by itself.
pub fn size_of(image: &Image) -> Option<[u32; 2]> {
    let size = image.size()?;
    let size = image.intrinsic_size().map_or(size, |[w, h]| [w.round() as u32, h.round() as u32]);
    (size[0] > 0 && size[1] > 0).then_some(size)
}

/// Decodes a picture without keeping it, to see whether it is one and how large.
pub async fn look_at(bytes: Vec<u8>) -> Option<(Image, [u32; 2])> {
    let State::Here(image) = decode(bytes).await else { return None };
    let size = size_of(&image)?;
    Some((image, size))
}

async fn fetch(hash: String) {
    let state = match api::file(&hash, None).await {
        Ok(bytes) => decode(bytes).await,
        Err(_) => State::Missing,
    };
    STORE.with_borrow_mut(|store| store.all.insert(hash, state));
}

/// A picture of the library. It is fetched the first time that somebody wants to see it.
pub fn get(hash: &str) -> State {
    if let Some(state) = STORE.with_borrow(|store| store.all.get(hash).cloned()) {
        return state;
    }
    STORE.with_borrow_mut(|store| store.all.insert(hash.into(), State::Asked));
    tasks::spawn(fetch(hash.to_owned()));
    State::Asked
}

/// Waits until a picture can be drawn, or it turned out that it can't.
pub async fn ready(hash: &str) {
    let here = |state: Option<&State>| matches!(state, Some(State::Here(_) | State::Missing));
    if !hash.is_empty() && !STORE.with_borrow(|store| here(store.all.get(hash))) {
        fetch(hash.to_owned()).await;
    }
}

/// Asks once more for files that weren't on this device yet.
pub fn retry() {
    STORE.with_borrow_mut(|store| store.all.retain(|_, state| !matches!(state, State::Missing)));
}

impl Pictures {
    pub fn read(value: Option<&Value>) -> Self {
        let text = |one: &Value, name: &str| one.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let all = value.and_then(Value::as_object).into_iter().flatten();
        Self(
            all.map(|(id, one)| (id.as_str().into(), Picture { hash: text(one, "hash"), mime: text(one, "mime") }))
                .collect(),
        )
    }

    /// Those with these names, as the note stores them.
    pub fn write(&self, used: impl Fn(&str) -> bool) -> Value {
        let mut out = Map::new();
        for (id, picture) in self.0.iter().filter(|(id, _)| used(id)) {
            out.insert(id.to_string(), json!({ "hash": picture.hash, "mime": picture.mime }));
        }
        Value::Object(out)
    }

    pub fn state(&self, file: Option<&Name>) -> State {
        match file.and_then(|file| Some((file, self.0.get(file)?))) {
            Some((file, picture)) if picture.hash.is_empty() => {
                let new = STORE.with_borrow(|store| store.all.get(&new_name(file)).cloned());
                new.unwrap_or(State::Missing)
            }
            Some((_, picture)) => get(&picture.hash),
            None => State::Missing,
        }
    }
}
