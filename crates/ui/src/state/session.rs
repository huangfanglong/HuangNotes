//! An open note. Every page that shows it shares one session, which saves what was
//! written and takes in what other devices wrote.

use std::collections::HashMap;
use std::rc::Rc;

use futures::future::join_all;
use futures::lock::Mutex;
use huangnotes_base::api::{self, Result};
use huangnotes_base::look::{Look, OwnLook};
use huangnotes_base::spelling::Spelling;
use huangnotes_base::tasks::{Timer, ms, spawn};
use huangnotes_base::types::{Changes, Crumb, Kind, Meta, Note, Saved};
use huangnotes_base::{CallError, Id, Window, time, with};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::editors::Editor;
use crate::state::library::{self, one};
use crate::state::settings::settings;
use crate::state::workspace::workspace;

/// Seconds after the last change until it is saved, and the longest that writing without
/// a pause waits.
const QUIET: f64 = 0.7;
const LONGEST: f64 = 3.0;
const RETRY: std::time::Duration = ms(5000);
const NAMING: std::time::Duration = ms(600);

/// Where that is which still has to be saved.
#[derive(Clone, Debug)]
enum Unsaved {
    /// In an editor, which is read when it is time.
    In(Editor),
    /// Read already, because its page was closed or it comes from a draft.
    Content(Rc<Value>),
}

pub struct Session {
    pub id: String,
    pub note: Option<Rc<Note>>,
    pub title: String,
    pub meta: Meta,
    pub words: u32,
    pub chars: u32,
    pub content: Rc<Value>,
    /// Rises when the content was replaced from outside the editors.
    pub version: u64,
    /// Rises whenever the note was read.
    pub loads: u64,
    /// Why the last save failed. It is tried again.
    pub failed: Option<String>,
    pub missing: bool,
    /// Text settings that are being tried out and not chosen yet.
    pub trying: Option<OwnLook>,
    /// Pages and panels that show it.
    uses: usize,
    /// The version of the content that the library has.
    hash: Option<String>,
    unsaved: Option<Unsaved>,
    /// When the first of what is unsaved was written.
    since: f64,
    later: Timer,
    /// The title waits to be saved.
    renamed: bool,
    naming: Timer,
    /// Held while it is being saved.
    turn: Rc<Mutex<()>>,
    /// Drafts are looked for once.
    recovered: bool,
}

#[derive(Default)]
pub struct Sessions(HashMap<String, Id<Session>>);

impl Session {
    fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            note: None,
            title: String::new(),
            meta: Meta::default(),
            words: 0,
            chars: 0,
            content: Rc::new(json!({})),
            version: 0,
            loads: 0,
            failed: None,
            missing: false,
            trying: None,
            uses: 0,
            hash: None,
            unsaved: None,
            since: 0.0,
            later: Timer::default(),
            renamed: false,
            naming: Timer::default(),
            turn: Rc::default(),
            recovered: false,
        }
    }

    pub fn kind(&self) -> Option<Kind> {
        self.note.as_ref().map(|note| note.kind)
    }

    pub fn dirty(&self) -> bool {
        self.unsaved.is_some()
    }

    pub fn locked(&self) -> bool {
        self.note.as_ref().is_some_and(|note| note.locked)
    }

    pub fn trashed(&self) -> bool {
        self.note.as_ref().is_some_and(|note| note.trashed)
    }

    /// The way to it from the top, by its first place.
    pub fn path(&self) -> &[Crumb] {
        self.note.as_ref().and_then(|note| note.places.first()).map_or(&[], Vec::as_slice)
    }

    /// A chapter or scene: text in a book that isn't kept beside the manuscript.
    pub fn chapter(&self) -> bool {
        let Some(note) = self.note.as_ref().filter(|note| note.kind == Kind::Text) else { return false };
        let inside = |path: &Vec<Crumb>| path.iter().any(|c| c.kind == Kind::Book) && !path.iter().any(|c| c.outside);
        self.meta.included() && note.places.iter().any(inside)
    }

    /// The book it belongs to, or that it is itself.
    pub fn book(&self) -> Option<&str> {
        match self.kind() {
            Some(Kind::Book) => Some(&self.id),
            _ => self.path().iter().find(|crumb| crumb.kind == Kind::Book).map(|crumb| &crumb.id[..]),
        }
    }

    /// The language of the book it belongs to.
    pub fn language(&self) -> Option<&str> {
        self.path().iter().rev().find_map(|crumb| crumb.language.as_deref())
    }

    /// Where misspelled words are marked in it.
    pub fn spelling(&self, w: &Window) -> Spelling {
        Spelling { on: self.look(w).spelling, language: self.language().map(str::to_owned) }
    }

    /// The note above that decides how this one is set, where it doesn't itself.
    pub fn model(&self) -> Option<&Crumb> {
        self.path().iter().rev().find(|crumb| crumb.look.as_ref().is_some_and(|look| !look.is_null()))
    }

    /// How the text is set now. The nearest note with a say wins.
    pub fn look(&self, w: &Window) -> Look {
        let usual = settings(w).look(self.chapter() || self.kind() == Some(Kind::Book));
        let above = self.path().iter().map(|crumb| OwnLook::read(crumb.look.as_ref()));
        let look = above.fold(usual, |look, own| look.with(&own)).with(&self.meta.look());
        match &self.trying {
            Some(trying) => look.with(trying),
            None => look,
        }
    }

    fn take(&mut self, note: Note) {
        let opened = self.locked() && !note.locked;
        self.missing = false;
        self.loads += 1;
        if !self.renamed {
            self.title.clone_from(&note.title);
        }
        self.meta = note.meta.clone();
        if !self.dirty() && (note.hash != self.hash || note.locked || opened || self.version == 0) {
            self.content = Rc::new(note.content.clone().unwrap_or_else(|| json!({})));
            self.hash.clone_from(&note.hash);
            (self.words, self.chars) = (note.words, note.chars);
            self.version += 1;
        }
        self.note = Some(Rc::new(note));
    }
}

/// Opens a note, or joins those who have it open. Every call needs one of `close`.
pub fn open(w: &mut Window, id: &str) -> Id<Session> {
    if let Some(known) = w.the::<Sessions>().0.get(id).copied()
        && let Some(session) = w.get_mut(known)
    {
        session.uses += 1;
        return known;
    }
    let mut new = Session::new(id);
    new.uses = 1;
    let session = w.add(new);
    w.the_mut::<Sessions>().0.insert(id.into(), session);
    spawn(async move {
        if let Err(error) = load(session).await {
            with(move |w, _| w.fail(&error)).await;
        }
    });
    session
}

pub fn close(w: &mut Window, session: Id<Session>) {
    if let Some(session) = w.get_mut(session) {
        session.uses = session.uses.saturating_sub(1);
    }
    spawn(async move {
        flush(session).await;
        with(move |w, _| forget(w, session)).await;
    });
}

/// Lets go of a note that nobody looks at and of which everything is stored.
fn forget(w: &mut Window, id: Id<Session>) {
    if w.get(id).is_some_and(|session| session.uses == 0 && !session.dirty() && !session.renamed) {
        w.remove(id);
        w.the_mut::<Sessions>().0.retain(|_, other| *other != id);
    }
}

/// The session of a note that is open somewhere.
pub fn find<'a>(w: &'a Window, id: &str) -> Option<&'a Session> {
    w.get(*w.the::<Sessions>().0.get(id)?)
}

fn all(w: &Window) -> Vec<Id<Session>> {
    w.the::<Sessions>().0.values().copied().collect()
}

#[derive(Deserialize)]
struct Draft {
    base: Option<String>,
    content: Value,
}

pub async fn load(session: Id<Session>) -> Result<()> {
    let Some((id, first)) = with(move |w, _| {
        let session = w.get_mut(session)?;
        Some((session.id.clone(), !std::mem::replace(&mut session.recovered, true)))
    })
    .await
    else {
        return Ok(());
    };
    match api::call::<Note>("note.get", json!({ "id": id })).await {
        Ok(note) => {
            with(move |w, _| {
                if let Some(session) = w.get_mut(session) {
                    session.take(note);
                }
            })
            .await;
        }
        Err(error) if error.code == "missing" => {
            with(move |w, _| {
                if let Some(session) = w.get_mut(session) {
                    session.missing = true;
                }
            })
            .await;
            return Ok(());
        }
        Err(error) => return Err(error),
    }
    if first && let Ok(Some(draft)) = api::call::<Option<Draft>>("draft.get", json!({ "id": id })).await {
        recover(session, draft).await;
    }
    Ok(())
}

/// Takes up writing that couldn't be saved before the window closed.
async fn recover(session: Id<Session>, draft: Draft) {
    with(move |w, _| {
        if let Some(session) = w.get_mut(session) {
            let content = Rc::new(draft.content);
            session.hash = draft.base;
            session.content = content.clone();
            session.unsaved = Some(Unsaved::Content(content));
            session.version += 1;
        }
    })
    .await;
    flush(session).await;
}

/// An editor changed. It is read when it is time to save.
pub fn edited(w: &mut Window, id: Id<Session>, editor: Editor, now: f64) {
    // Another page with the same note shows it at once. Nobody must go on there with an
    // older text.
    let others = others(w, id, editor);
    if !others.is_empty()
        && let Some(content) = editor.read(w)
    {
        others.into_iter().for_each(|other| other.replace(w, &content));
    }
    let Some(session) = w.get_mut(id) else { return };
    if !session.dirty() {
        session.since = now;
    }
    session.unsaved = Some(Unsaved::In(editor));
    let wait = (session.since + LONGEST - now).clamp(0.0, QUIET);
    session.later.set(std::time::Duration::from_secs_f64(wait), flush(id));
}

/// Reads what is unsaved in an editor before that goes away.
pub fn collect(w: &mut Window, id: Id<Session>, from: Editor) {
    let waits = w.get(id).is_some_and(|session| matches!(session.unsaved, Some(Unsaved::In(editor)) if editor == from));
    let Some(content) = waits.then(|| from.read(w)).flatten().map(Rc::new) else { return };
    if let Some(session) = w.get_mut(id) {
        session.content = content.clone();
        session.unsaved = Some(Unsaved::Content(content));
    }
}

/// The editors on other pages that have the same note.
fn others(w: &Window, id: Id<Session>, from: Editor) -> Vec<Editor> {
    let panes = workspace(w).tabs().iter().flat_map(|tab| &tab.panes);
    let pages = panes.filter_map(|pane| pane.page.as_ref()).filter(|page| page.session == Some(id));
    pages.filter_map(|page| page.editor()).filter(|editor| *editor != from).collect()
}

/// Saves now. Resolves when everything written so far is stored, or is known to have
/// failed.
pub async fn flush(id: Id<Session>) {
    let Some((turn, renamed)) = with(move |w, _| {
        let session = w.get_mut(id)?;
        session.later.stop();
        Some((session.turn.clone(), session.renamed))
    })
    .await
    else {
        return;
    };
    if renamed {
        save_title(id).await;
    }
    let _held = turn.lock().await;
    save(id).await;
}

/// What goes to the library, and where it was taken from.
struct Writing {
    note: String,
    content: Rc<Value>,
    base: Option<String>,
    from: Unsaved,
    protected: bool,
}

async fn save(id: Id<Session>) {
    let writing = with(move |w, _| {
        let from = w.get_mut(id)?.unsaved.take()?;
        let content = match &from {
            Unsaved::In(editor) => editor.read(w).map(Rc::new)?,
            Unsaved::Content(content) => content.clone(),
        };
        let session = w.get_mut(id)?;
        session.content = content.clone();
        Some(Writing {
            note: session.id.clone(),
            content,
            base: session.hash.clone(),
            from,
            protected: session.note.as_ref().is_some_and(|note| note.protected),
        })
    })
    .await;
    let Some(Writing { note, content, base, from, protected }) = writing else { return };
    let args = json!({ "id": note, "content": *content, "base": base, "day": time::today() });
    match api::call::<Saved>("note.save", args).await {
        Ok(saved) => {
            let _ = api::tell("draft.remove", json!({ "id": note })).await;
            with(move |w, _| saved_now(w, id, saved)).await;
        }
        Err(error) => {
            // A draft is plain text beside the library, which a protected note must never
            // become. It stays in this window only.
            if !protected {
                let draft = json!({ "id": note, "draft": { "base": base, "content": *content } });
                let _ = api::tell("draft.set", draft).await;
            }
            with(move |w, _| {
                if let Some(session) = w.get_mut(id) {
                    // More may have been written meanwhile. That is unsaved in any case.
                    session.unsaved.get_or_insert(from);
                    session.failed = Some(error.message);
                    session.later.set(RETRY, async move {
                        flush(id).await;
                        with(move |w, _| forget(w, id)).await;
                    });
                }
            })
            .await;
        }
    }
}

fn saved_now(w: &mut Window, id: Id<Session>, saved: Saved) {
    let Some(session) = w.get_mut(id) else { return };
    session.hash = Some(saved.hash);
    session.failed = None;
    if !session.dirty() {
        (session.words, session.chars) = (saved.words, saved.chars);
    }
    if let Some(merged) = saved.merged {
        if session.dirty() {
            // More was typed meanwhile. The next save merges that on top.
            session.hash = None;
        } else {
            session.content = Rc::new(merged);
            session.version += 1;
        }
    }
    if saved.conflict {
        w.toast("Another device changed the same words. Its version is in the history.");
    }
}

/// Saves everything that is open.
pub async fn flush_all() {
    let sessions = with(|w, _| all(w)).await;
    join_all(sessions.into_iter().map(flush)).await;
}

pub fn rename(w: &mut Window, id: Id<Session>, title: String) {
    let Some(session) = w.get_mut(id) else { return };
    session.title = title;
    session.renamed = true;
    session.naming.set(NAMING, save_title(id));
}

async fn save_title(id: Id<Session>) {
    let title = with(move |w, _| {
        let session = w.get_mut(id)?;
        session.naming.stop();
        std::mem::take(&mut session.renamed).then(|| json!({ "id": session.id, "title": session.title }))
    })
    .await;
    let Some(title) = title else { return };
    if let Err(error) = api::tell("note.rename", title).await {
        with(move |w, _| w.fail(&error)).await;
    }
}

/// Changes properties of the note. Null takes one away.
pub fn set(w: &mut Window, id: Id<Session>, changes: Map<String, Value>) {
    let Some(session) = w.get_mut(id) else { return };
    for (name, value) in &changes {
        if value.is_null() {
            session.meta.0.remove(name);
        } else {
            session.meta.0.insert(name.clone(), value.clone());
        }
    }
    let note = session.id.clone();
    huangnotes_base::attempt(async move { library::set_meta(&note, changes).await });
}

/// Changes how the text is set. What is left open is as usual again.
pub fn set_look(w: &mut Window, id: Id<Session>, change: impl FnOnce(&mut OwnLook)) {
    let Some(session) = w.get(id) else { return };
    let mut own = session.meta.look();
    change(&mut own);
    set(w, id, one("look", own.write()));
}

/// Tells every open note what changed in the library.
pub fn follow(w: &mut Window, changes: &Changes) {
    for id in all(w) {
        let Some(session) = w.get(id) else { continue };
        let hash = changes.content.get(&session.id).cloned();
        let named = changes.notes.contains(&session.id);
        let above = || {
            let places = session.note.iter().flat_map(|note| note.places.iter().flatten());
            places.into_iter().any(|crumb| changes.notes.contains(&crumb.id))
        };
        if changes.everything || hash.is_some() || named || above() {
            let turn = session.turn.clone();
            spawn(async move {
                // The answer to a save that is under way tells whether this is its echo.
                drop(turn.lock().await);
                if let Err(error) = take_in(id, hash, named).await {
                    with(move |w, _| w.fail(&error)).await;
                }
            });
        }
    }
}

async fn take_in(id: Id<Session>, hash: Option<String>, named: bool) -> Result<(), CallError> {
    enum What {
        Nothing,
        Save,
        Read,
    }
    let what = with(move |w, _| {
        let Some(session) = w.get(id) else { return What::Nothing };
        match hash {
            Some(hash) if session.hash.as_ref() == Some(&hash) && !named => What::Nothing,
            Some(hash) if session.dirty() && session.hash.as_ref() != Some(&hash) => What::Save,
            _ => What::Read,
        }
    })
    .await;
    match what {
        What::Nothing => Ok(()),
        // It saves on top of what it started from, and the core merges the two.
        What::Save => {
            flush(id).await;
            Ok(())
        }
        What::Read => load(id).await,
    }
}
