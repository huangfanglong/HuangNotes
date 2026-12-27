//! The tree as far as it has been unfolded, kept in step with the library.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::rc::Rc;

use huangnotes_base::api::{self, Result};
use huangnotes_base::tasks::{ms, sleep, spawn};
use huangnotes_base::types::{Changes, Found, Kind, Meta, Note, Place, Protection, Row, SyncStatus};
use huangnotes_base::{Window, with};
use serde_json::{Map, Value, json};

use crate::embeds;
use crate::state::settings::{change, settings};
use crate::state::{outline, session, workspace};

/// The note everything hangs from.
pub const ROOT: &str = "root";

/// A visible line of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The ids from the top down. A note with two places has two keys.
    pub key: String,
    pub row: Row,
    pub depth: usize,
    pub open: bool,
}

type Lines = (u64, String, Rc<[Line]>);
/// By the hash of its id, below which note a row is, and as which one.
type Places = (u64, HashMap<u64, (Rc<str>, usize)>);

#[derive(Default)]
pub struct Library {
    /// Children by parent id, for every parent that was unfolded.
    children: HashMap<String, Rc<[Row]>>,
    unfolded: HashSet<String>,
    /// The note the tree is narrowed to.
    pub top: Option<Note>,
    pub protection: Protection,
    pub remotes: Vec<SyncStatus>,
    /// Rises with every change, for what shows more than the tree.
    pub revision: u64,
    /// Notes that an import has brought in so far.
    pub importing: u32,
    /// Rises when lines may have changed.
    stamp: u64,
    lines: RefCell<Option<Lines>>,
    places: RefCell<Option<Places>>,
    /// Only text changed, and lists beside it wait a moment.
    waiting: bool,
}

/// The last id of a line of the tree.
pub fn last(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

/// The id above the last one.
pub fn parent_of(key: &str) -> Option<&str> {
    key.rsplit('/').nth(1)
}

impl Library {
    pub fn children(&self, parent: &str) -> Option<&Rc<[Row]>> {
        self.children.get(parent)
    }

    /// Whether this note is known to hold others.
    pub fn holds(&self, id: &str) -> bool {
        self.children.get(id).is_some_and(|rows| !rows.is_empty())
    }

    pub fn has(&self, parent: &str) -> bool {
        self.children.contains_key(parent)
    }

    /// The note whose children the tree begins with.
    pub fn shelf(&self) -> &str {
        self.top.as_ref().map_or(ROOT, |note| &note.id)
    }

    pub(crate) fn put(&mut self, loaded: HashMap<String, Vec<Row>>) {
        self.children.extend(loaded.into_iter().map(|(parent, rows)| (parent, rows.into())));
        self.stamp += 1;
    }

    /// Differs whenever the lines of the tree may do.
    pub fn version(&self) -> (u64, &str) {
        (self.stamp, self.shelf())
    }

    /// The visible lines below `top`.
    pub fn lines(&self, top: &str) -> Rc<[Line]> {
        let mut kept = self.lines.borrow_mut();
        if let Some((stamp, of, lines)) = &*kept
            && *stamp == self.stamp
            && of == top
        {
            return lines.clone();
        }
        let mut out = Vec::new();
        self.walk(top, top, 0, &mut out);
        let lines: Rc<[Line]> = out.into();
        *kept = Some((self.stamp, top.to_owned(), lines.clone()));
        lines
    }

    fn walk(&self, parent: &str, prefix: &str, depth: usize, out: &mut Vec<Line>) {
        for row in self.children.get(parent).into_iter().flat_map(|rows| rows.iter()) {
            let key = format!("{prefix}/{}", row.id);
            // A note can turn up inside itself only while a sync is settling.
            let open =
                row.has_children && self.unfolded.contains(&key) && !prefix.split('/').any(|above| above == row.id);
            out.push(Line { key: key.clone(), row: row.clone(), depth, open });
            if open {
                self.walk(&row.id, &key, depth + 1, out);
            }
        }
    }

    /// Whether the note on this line is inside a book.
    pub fn in_book(&self, key: &str) -> bool {
        let beyond = self.top.iter().flat_map(|top| {
            let above = top.places.first().into_iter().flatten().map(|crumb| crumb.kind);
            above.chain([top.kind])
        });
        let mut ids: Vec<&str> = key.split('/').collect();
        ids.pop();
        let above = ids.into_iter().filter_map(|id| self.find(id)).map(|row| row.kind);
        beyond.chain(above).any(|kind| kind == Kind::Book)
    }

    /// Any line of the tree that shows this note.
    pub fn find(&self, id: &str) -> Option<&Row> {
        let hash = |id: &str| BuildHasherDefault::<DefaultHasher>::default().hash_one(id);
        let mut places = self.places.borrow_mut();
        if places.as_ref().is_none_or(|(stamp, _)| *stamp != self.stamp) {
            // There can be tens of thousands, and every line on screen asks for those above it.
            let mut all = HashMap::new();
            for (parent, rows) in &self.children {
                let parent: Rc<str> = parent.as_str().into();
                all.extend(rows.iter().enumerate().map(|(at, row)| (hash(&row.id), (parent.clone(), at))));
            }
            *places = Some((self.stamp, all));
        }
        let (parent, at) = places.as_ref()?.1.get(&hash(id))?;
        self.children.get(&**parent)?.get(*at).filter(|row| row.id == id)
    }

    fn keep_unfolded(&self) -> Vec<String> {
        let mut all: Vec<String> = self.unfolded.iter().cloned().collect();
        all.sort_unstable();
        all
    }
}

pub fn library(w: &Window) -> &Library {
    w.the::<Library>()
}

fn unfolded(w: &mut Window, work: impl FnOnce(&mut HashSet<String>)) {
    let library = w.the_mut::<Library>();
    work(&mut library.unfolded);
    library.stamp += 1;
    let all = library.keep_unfolded();
    change(w, |settings| settings.unfolded = all);
}

pub async fn start() -> Result<()> {
    let (saved, shelf) = with(|w, _| {
        let (saved, shelf) = (settings(w).unfolded.clone(), settings(w).shelf.clone());
        let library = w.the_mut::<Library>();
        library.unfolded = saved.iter().cloned().collect();
        library.stamp += 1;
        (saved, shelf)
    })
    .await;
    let mut parents = vec![ROOT.to_owned()];
    parents.extend(saved.iter().map(|key| last(key).to_owned()));
    parents.sort_unstable();
    parents.dedup();
    load(parents).await?;
    if shelf != ROOT && narrow(&shelf).await.is_err() {
        narrow(ROOT).await?;
    }
    let protection = api::call("protect.status", json!({})).await?;
    let remotes = api::call("sync.status", json!({})).await?;
    with(move |w, _| {
        let library = w.the_mut::<Library>();
        library.protection = protection;
        library.remotes = remotes;
    })
    .await;
    Ok(())
}

pub async fn load(parents: Vec<String>) -> Result<()> {
    if parents.is_empty() {
        return Ok(());
    }
    let loaded: HashMap<String, Vec<Row>> = api::call("tree.open", json!({ "parents": parents })).await?;
    with(move |w, _| w.the_mut::<Library>().put(loaded)).await;
    Ok(())
}

/// Loads those whose children aren't known yet.
pub async fn load_missing(mut parents: Vec<String>) -> Result<()> {
    let missing = with(move |w, _| {
        parents.retain(|id| !library(w).has(id));
        parents
    })
    .await;
    load(missing).await
}

/// Shows only what is inside a note, or everything again for the root.
pub async fn narrow(id: &str) -> Result<()> {
    let note = if id == ROOT { None } else { Some(api::call::<Note>("note.get", json!({ "id": id })).await?) };
    let top = note.filter(|note| !note.trashed);
    load(vec![top.as_ref().map_or(ROOT, |note| &note.id).to_owned()]).await?;
    with(move |w, _| {
        w.the_mut::<Library>().top = top;
        let shelf = library(w).shelf().to_owned();
        change(w, |settings| settings.shelf = shelf);
    })
    .await;
    Ok(())
}

pub async fn unfold(key: &str, open: bool) -> Result<()> {
    if open {
        load_missing(vec![last(key).to_owned()]).await?;
    }
    let key = key.to_owned();
    with(move |w, _| {
        unfolded(w, |all| {
            if open {
                all.insert(key);
            } else {
                let below = format!("{key}/");
                all.retain(|other| *other != key && !other.starts_with(&below));
            }
        });
    })
    .await;
    Ok(())
}

/// Unfolds the way to a note and returns its key under `top`.
pub async fn reveal(ids: &[String], top: &str) -> Result<String> {
    let start = if top == ROOT { 0 } else { ids.iter().position(|id| id == top).map_or(0, |at| at + 1) };
    let inside = &ids[start..];
    let above = &inside[..inside.len().saturating_sub(1)];
    load_missing([top.to_owned()].into_iter().chain(above.iter().cloned()).collect()).await?;
    let mut key = top.to_owned();
    let mut way = Vec::new();
    for id in inside {
        key = format!("{key}/{id}");
        way.push(key.clone());
    }
    way.pop();
    with(move |w, _| {
        if way.iter().any(|key| !library(w).unfolded.contains(key)) {
            unfolded(w, |all| all.extend(way));
        }
    })
    .await;
    Ok(key)
}

/// Takes in what has changed in the library.
pub async fn apply(changes: Changes) -> Result<()> {
    let changes = Rc::new(changes);
    let for_window = changes.clone();
    let (stale, top) = with(move |w, _| {
        let changes = &*for_window;
        let library = library(w);
        let shown = |row: &Row| changes.notes.contains(&row.id);
        // A line shows whether its note has children, so its own parent is stale too when
        // that may have changed. Lines show nothing that writing changes, so an autosave
        // costs nothing here.
        let above = |row: &Row| !changes.notes.is_empty() && changes.parents.contains(&row.id);
        let stale: Vec<String> = library
            .children
            .iter()
            .filter(|(parent, rows)| {
                changes.everything
                    || changes.parents.contains(parent)
                    || rows.iter().any(|row| shown(row) || above(row))
            })
            .map(|(parent, _)| parent.clone())
            .collect();
        let top = library.top.as_ref().filter(|top| changes.everything || changes.notes.contains(&top.id));
        let top = top.map(|top| top.id.clone());
        session::follow(w, changes);
        embeds::follow(w, changes);
        workspace::tell_editors(w, changes);
        outline::follow(w, changes);
        workspace::follow(w, changes);
        (stale, top)
    })
    .await;
    if let Some(top) = top
        && narrow(&top).await.is_err()
    {
        narrow(ROOT).await?;
    }
    let lists = !stale.is_empty() || !changes.notes.is_empty() || !changes.settings.is_empty();
    load(stale).await?;
    with(move |w, _| {
        let library = w.the_mut::<Library>();
        if lists {
            library.revision += 1;
        } else if !std::mem::replace(&mut library.waiting, true) {
            // Only text changed, perhaps every second. Lists beside it can wait.
            spawn(async {
                sleep(ms(1500)).await;
                with(|w, _| {
                    let library = w.the_mut::<Library>();
                    library.waiting = false;
                    library.revision += 1;
                })
                .await;
            });
        }
    })
    .await;
    Ok(())
}

/// Notes by their title, the best match first. Without words, those that were changed last.
pub async fn titles(words: &str, limit: usize) -> Result<Vec<Found>> {
    api::call("search.titles", json!({ "query": words, "limit": limit })).await
}

/// The end of a note's list; in a book, the end of the manuscript.
pub async fn end_of(parent: &str) -> Result<Place> {
    load_missing(vec![parent.to_owned()]).await?;
    let parent = parent.to_owned();
    Ok(with(move |w, _| {
        let rows = library(w).children(&parent).cloned().unwrap_or_default();
        match rows.iter().rposition(|row| !row.outside) {
            Some(at) if at + 1 < rows.len() => Place::After(rows[at].id.clone()),
            _ => Place::Last,
        }
    })
    .await)
}

/// A note that is to be made.
#[derive(Clone, Debug, Default)]
pub struct NewNote {
    pub parent: String,
    pub kind: Kind,
    pub title: String,
    pub place: Place,
    pub meta: Meta,
}

impl NewNote {
    pub fn new(parent: &str, kind: Kind, title: impl Into<String>) -> Self {
        Self { parent: parent.into(), kind, title: title.into(), ..Self::default() }
    }

    pub fn at(self, place: Place) -> Self {
        Self { place, ..self }
    }

    pub fn meta(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.meta.0.insert(name.into(), value.into());
        self
    }

    pub async fn create(self) -> Result<String> {
        let Self { parent, kind, title, place, meta } = self;
        let note = json!({ "parent": parent, "kind": kind, "title": title, "place": place, "meta": meta });
        api::call("note.create", json!({ "note": note })).await
    }
}

/// Changes properties of a note. Null takes one away.
pub async fn set_meta(id: &str, changes: Map<String, Value>) -> Result<()> {
    api::tell("note.meta", json!({ "id": id, "changes": changes })).await
}

/// One property, for `set_meta`.
pub fn one(name: &str, value: impl Into<Value>) -> Map<String, Value> {
    Map::from_iter([(name.to_owned(), value.into())])
}
