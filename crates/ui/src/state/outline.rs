//! Outlines of books that are on screen, read again when the book changes.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::tasks::{Timer, ms, spawn};
use huangnotes_base::types::{Changes, Kind, OutlineRow};
use huangnotes_base::{Window, api, with};
use serde_json::json;

#[derive(Default)]
pub struct Outline {
    pub rows: Rc<[OutlineRow]>,
    pub loaded: bool,
    later: Timer,
}

impl Outline {
    /// The manuscript: text, in reading order.
    pub fn manuscript(&self) -> impl Iterator<Item = &OutlineRow> {
        self.rows.iter().filter(|row| !row.outside && row.kind == Kind::Text)
    }

    pub fn words(&self) -> u32 {
        self.manuscript().map(|row| row.words).sum()
    }
}

#[derive(Default)]
pub struct Outlines(HashMap<String, Outline>);

/// The outline of a book, once somebody has asked for it with `keep`.
pub fn outline<'a>(w: &'a Window, book: &str) -> Option<&'a Outline> {
    w.the::<Outlines>().0.get(book)
}

/// Reads the outlines of these books, and lets go of all others.
pub fn keep(w: &mut Window, books: &HashSet<String>) {
    let all = &mut w.the_mut::<Outlines>().0;
    all.retain(|id, _| books.contains(id));
    for id in books {
        if !all.contains_key(id) {
            all.insert(id.clone(), Outline::default());
            spawn(load(id.clone()));
        }
    }
}

/// Reads one again now. After changes from elsewhere that happens by itself, a moment later.
pub async fn load(id: String) {
    let rows: Vec<OutlineRow> = api::call("book.outline", json!({ "id": id })).await.unwrap_or_default();
    with(move |w, _| {
        if let Some(outline) = w.the_mut::<Outlines>().0.get_mut(&id) {
            outline.rows = rows.into();
            outline.loaded = true;
        }
    })
    .await;
}

pub fn follow(w: &mut Window, changes: &Changes) {
    for (id, outline) in &w.the::<Outlines>().0 {
        let inside = |note: &String| note == id || outline.rows.iter().any(|row| row.id == *note);
        let mut touched = changes.notes.iter().chain(changes.content.keys()).chain(&changes.parents);
        if changes.everything || touched.any(inside) {
            outline.later.set(ms(250), load(id.clone()));
        }
    }
}
