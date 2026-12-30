//! What is on screen: tabs with one page or two side by side, and the way back.

use std::cell::Cell;

use futures::future::join_all;
use huangnotes_base::api::{self, Result};
use huangnotes_base::tasks::spawn;
use huangnotes_base::types::{Changes, Kind, Note, Place, Revision, Row};
use huangnotes_base::{Window, with};
use rune::Mods;
use serde::Deserialize;
use serde_json::json;

use crate::editors::Editor;
use crate::icons::note_icon;
use crate::state::library::{self, NewNote, ROOT, library};
use crate::views::pane::{Body, Page};
use crate::views::read;
use crate::views::settings::Section;

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Note(String),
    Read(String),
    Graph(String),
    Find(String),
    Trash,
    Settings(Option<Section>),
    Recent,
}

impl View {
    /// The note it is about.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Note(id) | Self::Read(id) | Self::Graph(id) | Self::Find(id) => Some(id),
            _ => None,
        }
    }

    /// What it is called and its icon. A note has its own.
    pub fn face(&self) -> (&'static str, &'static str) {
        match self {
            Self::Note(_) => ("", "file-text"),
            Self::Read(_) => ("Read", "book-open-text"),
            Self::Graph(_) => ("Connections", "graph"),
            Self::Find(_) => ("Find and replace", "arrows-clockwise"),
            Self::Trash => ("Trash", "trash"),
            Self::Settings(_) => ("Settings", "gear-six"),
            Self::Recent => ("Recent notes", "clock"),
        }
    }

    pub fn is_note(&self) -> bool {
        matches!(self, Self::Note(_))
    }

    fn same_kind(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    pub fn same(&self, other: &Self) -> bool {
        self.same_kind(other) && self.id() == other.id()
    }
}

/// Where a note opens: on this page, on a second one beside it, or in a tab in front
/// or behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Where {
    #[default]
    Here,
    Beside,
    Tab,
    Behind,
}

impl Where {
    /// What the keys held during a click ask for, the same as in a browser.
    pub fn of(mods: Mods) -> Self {
        match (mods.cmd, mods.shift) {
            (false, _) => Self::Here,
            (true, true) => Self::Tab,
            (true, false) => Self::Behind,
        }
    }

    /// The same for the middle button.
    pub fn of_middle(mods: Mods) -> Self {
        if mods.shift { Self::Tab } else { Self::Behind }
    }
}

/// How a note is to be opened.
#[derive(Clone, Debug, Default)]
pub struct Open {
    pub place: Where,
    /// The line of the tree it comes from.
    pub key: Option<String>,
    /// Words to go to once its text is there, and which time they occur.
    pub jump: Option<String>,
}

impl Open {
    pub fn at(place: Where) -> Self {
        Self { place, ..Self::default() }
    }

    pub fn from(key: impl Into<String>, place: Where) -> Self {
        Self { place, key: Some(key.into()), jump: None }
    }

    pub fn jump(self, to: Option<String>) -> Self {
        Self { jump: to, ..self }
    }
}

/// A place in a text to go to once its note opens.
#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    pub id: String,
    pub text: String,
}

pub struct Pane {
    pub number: u64,
    pub view: View,
    /// Title and icon of the note, for the tab.
    pub title: String,
    pub icon: Option<String>,
    /// Line of the tree that stands for the note. A note with two places has two.
    pub key: Option<String>,
    /// An earlier version shown in place of the note.
    pub version: Option<Revision>,
    pub back: Vec<View>,
    pub forward: Vec<View>,
    /// What is built for the view, once somebody has looked at it.
    pub page: Option<Page>,
    /// Where it is in the window.
    pub area: Cell<[f32; 4]>,
    /// Title and icon have been asked for.
    labelled: bool,
}

impl Pane {
    fn new(number: u64, view: View) -> Self {
        Self {
            number,
            view,
            title: String::new(),
            icon: None,
            key: None,
            version: None,
            back: Vec::new(),
            forward: Vec::new(),
            page: None,
            area: Cell::default(),
            labelled: false,
        }
    }

    pub fn go(&mut self, view: View, key: Option<String>) {
        if view.same(&self.view) {
            self.key = key.or(self.key.take());
            return;
        }
        if self.view != View::Recent {
            let extra = self.back.len().saturating_sub(60);
            self.back.drain(..extra);
            self.back.push(self.view.clone());
        }
        self.forward.clear();
        self.take(view, key);
    }

    pub fn step_back(&mut self) {
        if let Some(view) = self.back.pop() {
            self.forward.push(self.view.clone());
            self.take(view, None);
        }
    }

    pub fn step_forward(&mut self) {
        if let Some(view) = self.forward.pop() {
            self.back.push(self.view.clone());
            self.take(view, None);
        }
    }

    /// Forgets a note that is in the trash now.
    fn leave(&mut self, id: &str, instead: View) {
        self.back.retain(|view| view.id() != Some(id));
        self.forward.retain(|view| view.id() != Some(id));
        if self.view.id() == Some(id) {
            let view = self.back.pop().unwrap_or(instead);
            self.take(view, None);
        }
    }

    fn take(&mut self, view: View, key: Option<String>) {
        self.version = None;
        self.key = key;
        self.view = view;
    }

    /// What the tab says while the page itself isn't built yet.
    pub fn label(&mut self, note: &Note) {
        self.title = if note.locked { "Protected note".into() } else { note.title.clone() };
        self.icon = note_icon(note.kind, note.meta.icon());
        self.labelled = true;
    }
}

pub struct Tab {
    pub number: u64,
    pub panes: Vec<Pane>,
    pub active: usize,
    /// Pages are built when their tab is first looked at. From then on they stay as
    /// they are.
    pub seen: bool,
    /// What had the focus in it last: a page, and an element on it.
    pub focus: Option<(String, String)>,
}

impl Tab {
    pub fn pane(&self) -> &Pane {
        self.panes.get(self.active).unwrap_or(&self.panes[0])
    }

    pub fn pane_mut(&mut self) -> &mut Pane {
        let at = if self.active < self.panes.len() { self.active } else { 0 };
        &mut self.panes[at]
    }

    /// The note this tab is about.
    pub fn note(&self) -> Option<&str> {
        self.pane().view.id()
    }
}

pub struct Workspace {
    tabs: Vec<Tab>,
    front: u64,
    /// The one that was in front when `turned` was asked last.
    looked: u64,
    next: u64,
    /// Only the page is on screen.
    pub focus: bool,
    /// The book around the note in the active pane.
    pub book: Option<String>,
    /// The note whose title should be ready for typing once it opens.
    pub name_next: Option<String>,
    /// Rises whenever a note is asked for, even if it is there already.
    pub asked: u64,
    pub jump: Option<Jump>,
    /// The tab that was opened behind this one last. The next one goes after it.
    behind: Option<u64>,
    closed: Vec<View>,
    /// Pages of tabs that are gone.
    left: Vec<Page>,
}

impl Default for Workspace {
    fn default() -> Self {
        let mut new = Self {
            tabs: Vec::new(),
            front: 0,
            looked: 0,
            next: 1,
            focus: false,
            book: None,
            name_next: None,
            asked: 0,
            jump: None,
            behind: None,
            closed: Vec::new(),
            left: Vec::new(),
        };
        new.add();
        new
    }
}

impl Workspace {
    fn number(&mut self) -> u64 {
        self.next += 1;
        self.next - 1
    }

    fn make(&mut self, view: View) -> Tab {
        let pane = Pane::new(self.number(), view);
        Tab { number: self.number(), panes: vec![pane], active: 0, seen: false, focus: None }
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn tabs_mut(&mut self) -> &mut [Tab] {
        &mut self.tabs
    }

    pub fn position(&self, tab: u64) -> Option<usize> {
        self.tabs.iter().position(|other| other.number == tab)
    }

    fn at(&self) -> usize {
        self.position(self.front).unwrap_or(0)
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.at()]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        let at = self.at();
        &mut self.tabs[at]
    }

    /// The active pane of the tab in front.
    pub fn pane(&self) -> &Pane {
        self.tab().pane()
    }

    pub fn pane_mut(&mut self) -> &mut Pane {
        self.tab_mut().pane_mut()
    }

    pub fn find(&self, pane: u64) -> Option<&Pane> {
        self.tabs.iter().flat_map(|tab| &tab.panes).find(|other| other.number == pane)
    }

    pub fn find_mut(&mut self, pane: u64) -> Option<&mut Pane> {
        self.tabs.iter_mut().flat_map(|tab| &mut tab.panes).find(|other| other.number == pane)
    }

    /// The note the active pane is about.
    pub fn note(&self) -> Option<&str> {
        self.tab().note()
    }

    /// Line of the tree that stands for the note in the active pane.
    pub fn selected(&self) -> Option<&str> {
        self.pane().key.as_deref()
    }

    pub fn reopens(&self) -> bool {
        !self.closed.is_empty()
    }

    /// Makes the pane with this number the active one of its tab.
    pub fn enter(&mut self, pane: u64) {
        for tab in &mut self.tabs {
            if let Some(at) = tab.panes.iter().position(|other| other.number == pane) {
                tab.active = at;
            }
        }
    }

    pub fn open(&mut self, id: &str, how: Open) {
        if how.place != Where::Behind {
            self.jump = how.jump.map(|text| Jump { id: id.into(), text });
        }
        self.asked += 1;
        self.show(View::Note(id.into()), how.place, how.key);
    }

    /// Brings a note to the front, in a new tab if no page shows it.
    pub fn bring(&mut self, id: &str) {
        let shows = |pane: &Pane| matches!(&pane.view, View::Note(note) if note == id);
        match self.tabs.iter().find(|tab| tab.panes.iter().any(shows)).map(|tab| tab.number) {
            Some(tab) => self.go(tab),
            None => self.open(id, Open::at(Where::Tab)),
        }
    }

    pub fn show(&mut self, view: View, place: Where, key: Option<String>) {
        match place {
            Where::Tab | Where::Behind => {
                let mut tab = self.make(view);
                tab.pane_mut().key = key;
                let number = tab.number;
                let after = self.behind.and_then(|behind| self.position(behind)).unwrap_or(self.at());
                self.tabs.insert(after + 1, tab);
                if place == Where::Tab {
                    self.go(number);
                } else {
                    self.behind = Some(number);
                }
                return;
            }
            Where::Beside => {
                if self.tab().panes.len() == 1 {
                    let pane = Pane::new(self.number(), View::Recent);
                    self.tab_mut().panes.push(pane);
                }
                let tab = self.tab_mut();
                tab.active = tab.panes.len() - 1;
            }
            Where::Here => {}
        }
        self.pane_mut().go(view, key);
    }

    /// Shows what isn't a note in a tab of its own, so that the note stays as it is.
    pub fn visit(&mut self, view: View) {
        let there = self.tabs.iter_mut().find(|tab| tab.panes.len() == 1 && tab.pane().view.same_kind(&view));
        if let Some(tab) = there {
            tab.pane_mut().view = view;
            let number = tab.number;
            self.go(number);
        } else {
            let place = if self.pane().view == View::Recent { Where::Here } else { Where::Tab };
            self.show(view, place, None);
        }
    }

    /// Closes one of two pages side by side.
    pub fn close(&mut self, pane: u64) {
        let tab = self.tab_mut();
        let Some(at) = tab.panes.iter().position(|other| other.number == pane) else { return };
        if tab.panes.len() > 1 {
            let gone = tab.panes.remove(at);
            tab.active = 0;
            self.left.extend(gone.page);
        }
    }

    /// Brings a tab to the front.
    pub fn go(&mut self, tab: u64) {
        let Some(at) = self.position(tab) else { return };
        self.tabs[at].seen = true;
        self.behind = None;
        self.front = tab;
    }

    /// Whether another tab came to the front since this was asked last.
    pub fn turned(&mut self) -> bool {
        std::mem::replace(&mut self.looked, self.front) != self.front
    }

    /// An empty tab at the end.
    pub fn add(&mut self) {
        let tab = self.make(View::Recent);
        let number = tab.number;
        self.tabs.push(tab);
        self.go(number);
    }

    /// Closes a tab. The last one stays, empty.
    pub fn shut(&mut self, tab: u64) {
        let Some(at) = self.position(tab) else { return };
        let gone = self.tabs.remove(at);
        if gone.pane().view != View::Recent {
            let extra = self.closed.len().saturating_sub(30);
            self.closed.drain(..extra);
            self.closed.push(gone.pane().view.clone());
        }
        self.left.extend(gone.panes.into_iter().filter_map(|pane| pane.page));
        if self.behind == Some(tab) {
            self.behind = None;
        }
        if self.tabs.is_empty() {
            self.add();
        } else if tab == self.front {
            let next = self.tabs[at.min(self.tabs.len() - 1)].number;
            self.go(next);
        }
    }

    /// Closes the one in front.
    pub fn shut_front(&mut self) {
        self.shut(self.front);
    }

    pub fn reopen(&mut self) {
        if let Some(view) = self.closed.pop() {
            self.show(view, Where::Tab, None);
        }
    }

    /// The tab `by` places further, and round again at the end.
    pub fn cycle(&mut self, by: isize) {
        let count = self.tabs.len() as isize;
        let to = (self.at() as isize + by).rem_euclid(count) as usize;
        self.go(self.tabs[to].number);
    }

    pub fn shift(&mut self, tab: u64, to: usize) {
        if let Some(at) = self.position(tab) {
            let tab = self.tabs.remove(at);
            self.tabs.insert(to.min(self.tabs.len()), tab);
        }
    }

    /// Pages that nobody can see any more.
    pub fn take_left(&mut self) -> Vec<Page> {
        std::mem::take(&mut self.left)
    }

    /// Tabs that nobody has looked at yet and that don't know the title of their note.
    fn take_nameless(&mut self) -> Vec<(u64, String)> {
        let panes = self.tabs.iter_mut().filter(|tab| !tab.seen).flat_map(|tab| &mut tab.panes);
        let nameless = panes.filter(|pane| !pane.labelled && pane.view.id().is_some());
        nameless
            .filter_map(|pane| {
                pane.labelled = true;
                Some((pane.number, pane.view.id()?.to_owned()))
            })
            .collect()
    }

    /// For the settings: the notes in the tabs, and which of them is in front.
    pub fn notes(&self) -> (Vec<String>, usize) {
        let with_note: Vec<&Tab> = self.tabs.iter().filter(|tab| tab.note().is_some()).collect();
        let front = with_note.iter().position(|tab| tab.number == self.front).unwrap_or(0);
        (with_note.iter().filter_map(|tab| tab.note()).map(str::to_owned).collect(), front)
    }
}

pub fn workspace(w: &Window) -> &Workspace {
    w.the::<Workspace>()
}

pub fn workspace_mut(w: &mut Window) -> &mut Workspace {
    w.the_mut::<Workspace>()
}

pub fn open(w: &mut Window, id: &str, how: Open) {
    workspace_mut(w).open(id, how);
}

/// Opens the tabs of last time. Notes that are gone since are left out.
pub async fn restore(ids: Vec<String>, front: usize) {
    let notes = join_all(ids.iter().map(|id| api::call::<Note>("note.get", json!({ "id": id })))).await;
    with(move |w, _| {
        let workspace = workspace_mut(w);
        let mut tabs = Vec::new();
        let mut first = None;
        for (at, note) in notes.into_iter().enumerate() {
            let Some(note) = note.ok().filter(|note| !note.trashed) else { continue };
            let mut tab = workspace.make(View::Note(note.id.clone()));
            tab.pane_mut().label(&note);
            if at == front || first.is_none() {
                first = Some(tab.number);
            }
            tabs.push(tab);
        }
        if let Some(front) = first {
            let before = std::mem::replace(&mut workspace.tabs, tabs);
            workspace.left.extend(before.into_iter().flat_map(|tab| tab.panes).filter_map(|pane| pane.page));
            workspace.go(front);
        }
    })
    .await;
}

/// Asks for the titles of tabs that were opened behind the one in front.
pub fn name_tabs(w: &mut Window) {
    for (pane, id) in workspace_mut(w).take_nameless() {
        spawn(async move {
            let Ok(note) = api::call::<Note>("note.get", json!({ "id": id })).await else { return };
            with(move |w, _| {
                if let Some(pane) = workspace_mut(w).find_mut(pane) {
                    pane.label(&note);
                }
            })
            .await;
        });
    }
}

/// Pages that were built follow their notes by themselves.
pub fn follow(w: &mut Window, changes: &Changes) {
    for tab in workspace_mut(w).tabs.iter_mut().filter(|tab| !tab.seen) {
        for pane in &mut tab.panes {
            if changes.everything || pane.view.id().is_some_and(|id| changes.notes.iter().any(|note| note == id)) {
                pane.labelled = false;
            }
        }
    }
}

/// Tells the editors that show other notes what changed in the library.
pub fn tell_editors(w: &mut Window, changes: &Changes) {
    let pages = workspace(w).tabs().iter().flat_map(|tab| &tab.panes).filter_map(|pane| pane.page.as_ref());
    let pages: Vec<(Option<Editor>, Body)> = pages.map(|page| (page.editor(), page.body())).collect();
    for (editor, body) in pages {
        if let Some(editor) = editor {
            editor.changed(w, changes);
        }
        match body {
            Body::Graph(graph) => graph.changed(w, changes),
            Body::Read(page) => read::changed(w, page, changes),
            _ => {}
        }
    }
}

/// Finds the line of the tree for the note in the active pane, once the note is known.
pub async fn locate(pane: u64, note: std::rc::Rc<Note>) -> Result<()> {
    let path: Vec<String> = note.places.first().into_iter().flatten().map(|crumb| crumb.id.clone()).collect();
    let (id, above) = (note.id.clone(), path.clone());
    let shelf = with(move |w, _| library(w).shelf().to_owned()).await;
    let shelf = if shelf != ROOT && id != shelf && !above.contains(&shelf) {
        library::narrow(ROOT).await?;
        ROOT.to_owned()
    } else {
        shelf
    };
    let (end, on_shelf, number) = (format!("/{id}"), id == shelf, id.clone());
    let there = with(move |w, _| {
        let pane = workspace(w).find(pane).filter(|pane| pane.view.id() == Some(&number))?;
        Some(!on_shelf && pane.key.as_ref().is_some_and(|key| key.ends_with(&end)))
    })
    .await;
    if there != Some(false) {
        return Ok(());
    }
    let mut ids = path;
    ids.push(id.clone());
    let key = if on_shelf { id.clone() } else { library::reveal(&ids, &shelf).await? };
    with(move |w, _| {
        // Another note may have been opened meanwhile.
        if let Some(pane) = workspace_mut(w).find_mut(pane)
            && pane.view.id() == Some(&id)
        {
            pane.key = Some(key);
        }
    })
    .await;
    Ok(())
}

/// Makes a note next to or inside another and opens it for naming.
pub async fn create(parent: String, kind: Kind, after: Option<String>) -> Result<String> {
    let title = match kind {
        Kind::Root | Kind::Text => "",
        Kind::Book => "Untitled book",
        Kind::Sheet => "Untitled sheet",
        Kind::Mindmap => "Untitled mind map",
        Kind::Sketch => "Untitled sketch",
        Kind::Map => "Untitled map",
    };
    let place = match after {
        Some(after) => Place::After(after),
        None => library::end_of(&parent).await?,
    };
    let id = NewNote::new(&parent, kind, title).at(place).create().await?;
    let new = id.clone();
    with(move |w, _| {
        workspace_mut(w).name_next = Some(new.clone());
        open(w, &new, Open::default());
    })
    .await;
    Ok(id)
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Removed {
    pub trashed: bool,
    pub inside: u32,
}

/// Takes a note out of a place in the tree. What was removed can come back.
pub async fn remove(row: &Row) -> Result<Removed> {
    let (id, parent) = (row.id.clone(), row.parent.clone());
    let removed: Removed = api::call("note.remove", json!({ "id": id, "parent": parent })).await?;
    if removed.trashed {
        with(move |w, _| {
            let workspace = workspace_mut(w);
            // In a tab behind nobody would see where the note went.
            let front = workspace.front;
            let behind = workspace.tabs.iter().filter(|tab| tab.number != front && tab.note() == Some(&id));
            for tab in behind.map(|tab| tab.number).collect::<Vec<_>>() {
                workspace.shut(tab);
            }
            let instead = if parent == ROOT { View::Recent } else { View::Note(parent) };
            for pane in workspace.tabs.iter_mut().flat_map(|tab| &mut tab.panes) {
                pane.leave(&id, instead.clone());
            }
        })
        .await;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(w: &Workspace) -> Vec<Option<&str>> {
        w.tabs().iter().map(Tab::note).collect()
    }

    fn behind() -> Open {
        Open::at(Where::Behind)
    }

    #[test]
    fn a_note_opens_here_in_front_or_behind_as_in_a_browser() {
        let held = |cmd, shift| Mods { cmd, shift, ..Mods::default() };
        assert_eq!(
            [held(false, false), held(true, false), held(true, true)].map(Where::of),
            [Where::Here, Where::Behind, Where::Tab]
        );
        assert_eq!(Where::of_middle(held(false, false)), Where::Behind);

        let mut w = Workspace::default();
        w.open("a", Open::default());
        assert_eq!(shown(&w), [Some("a")]);
        // One after the other, in the order they were opened, and the page stays.
        w.open("b", behind());
        w.open("c", behind());
        assert_eq!((shown(&w), w.note()), (vec![Some("a"), Some("b"), Some("c")], Some("a")));
        w.open("d", Open::at(Where::Tab));
        assert_eq!(w.note(), Some("d"));
    }

    #[test]
    fn a_page_is_built_only_when_it_is_looked_at() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.open("b", behind());
        let seen = |w: &Workspace| w.tabs().iter().map(|tab| tab.seen).collect::<Vec<_>>();
        assert_eq!(seen(&w), [true, false]);
        w.cycle(1);
        assert_eq!(seen(&w), [true, true]);
        w.cycle(1);
        assert_eq!(w.note(), Some("a"));
    }

    #[test]
    fn tabs_close_and_come_back_in_turn() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.open("b", Open::at(Where::Tab));
        w.open("c", Open::at(Where::Tab));
        w.go(w.tabs()[1].number);
        w.shut_front();
        assert_eq!(w.note(), Some("c"));
        w.shut_front();
        assert_eq!(w.note(), Some("a"));
        w.shut_front();
        assert_eq!(shown(&w), [None]);
        w.reopen();
        assert_eq!(w.note(), Some("a"));
        w.reopen();
        assert_eq!(w.note(), Some("c"));
    }

    #[test]
    fn tabs_keep_the_way_back_to_themselves() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.open("b", Open::default());
        w.open("c", Open::at(Where::Tab));
        w.pane_mut().step_back();
        assert_eq!(w.note(), Some("c"));
        w.cycle(-1);
        w.pane_mut().step_back();
        assert_eq!(w.note(), Some("a"));
        w.pane_mut().step_forward();
        assert_eq!(w.note(), Some("b"));
    }

    #[test]
    fn settings_show_beside_the_note_and_only_once() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.visit(View::Settings(None));
        w.visit(View::Settings(Some(Section::Sync)));
        assert_eq!((w.tabs().len(), &w.pane().view), (2, &View::Settings(Some(Section::Sync))));
        assert_eq!(w.tabs()[0].note(), Some("a"));
    }

    #[test]
    fn tabs_move_to_another_place() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.open("b", behind());
        w.open("c", behind());
        w.shift(w.tabs()[0].number, 2);
        assert_eq!((shown(&w), w.note()), (vec![Some("b"), Some("c"), Some("a")], Some("a")));
    }

    #[test]
    fn pages_remember_which_line_of_the_tree_they_came_from() {
        let mut w = Workspace::default();
        w.open("a", Open::from("root/x/a", Where::Here));
        w.open("a", Open::from("root/y/a", Where::Tab));
        assert_eq!(w.selected(), Some("root/y/a"));
        w.cycle(1);
        assert_eq!(w.selected(), Some("root/x/a"));
    }

    #[test]
    fn a_second_page_opens_beside_and_closes_again() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.open("b", Open::at(Where::Beside));
        assert_eq!((w.tab().panes.len(), w.note()), (2, Some("b")));
        w.open("c", Open::at(Where::Beside));
        assert_eq!((w.tab().panes.len(), w.note()), (2, Some("c")));
        w.close(w.pane().number);
        assert_eq!((w.tab().panes.len(), w.note()), (1, Some("a")));
        // The last page stays.
        w.close(w.pane().number);
        assert_eq!(w.note(), Some("a"));
    }

    #[test]
    fn a_note_in_the_trash_is_forgotten() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.open("b", Open::default());
        w.pane_mut().leave("b", View::Recent);
        assert_eq!(w.note(), Some("a"));
        w.pane_mut().leave("a", View::Note("above".into()));
        assert_eq!((w.note(), w.pane().back.len()), (Some("above"), 0));
    }

    #[test]
    fn the_notes_in_the_tabs_are_for_the_next_start() {
        let mut w = Workspace::default();
        w.open("a", Open::default());
        w.visit(View::Trash);
        w.open("b", Open::at(Where::Tab));
        assert_eq!(w.notes(), (vec!["a".into(), "b".into()], 1));
        w.visit(View::Trash);
        assert_eq!(w.notes(), (vec!["a".into(), "b".into()], 0));
    }
}
