//! What can be done from the keyboard, the bar at the side and the switcher.

use huangnotes_base::types::{Kind, Protection};
use huangnotes_base::ui::keys;
use huangnotes_base::ui::menu::Item;
use huangnotes_base::{Window, api, attempt, with};
use rune::{KeyEvent, Tx};
use serde_json::json;

use crate::looks;
use crate::state::library::{ROOT, library, parent_of};
use crate::state::session;
use crate::state::settings::{AsideTab, change};
use crate::state::workspace::{self, View, Where, workspace, workspace_mut};
use crate::views::{dialogs, shell, switcher, text_panel};

pub struct Command {
    pub label: &'static str,
    pub icon: &'static str,
    pub shortcut: Option<&'static str>,
    /// Other words people may look for.
    pub words: &'static str,
    pub when: fn(&Window) -> bool,
    pub run: fn(&mut Window, &mut Tx),
}

impl Command {
    const fn new(label: &'static str, icon: &'static str, run: fn(&mut Window, &mut Tx)) -> Self {
        Self { label, icon, shortcut: None, words: "", when: |_| true, run }
    }
    const fn keys(self, shortcut: &'static str) -> Self {
        Self { shortcut: Some(shortcut), ..self }
    }
    const fn words(self, words: &'static str) -> Self {
        Self { words, ..self }
    }
    const fn when(self, when: fn(&Window) -> bool) -> Self {
        Self { when, ..self }
    }

    /// As an entry of a menu.
    pub fn item(&'static self) -> Item {
        Item::new(self.label).icon(self.icon).shortcut(self.shortcut).run(self.run)
    }
}

/// Where a new note goes: into a note that holds others, otherwise next to it.
fn target(w: &Window) -> (String, Option<String>) {
    let Some(id) = workspace(w).note().map(str::to_owned) else { return (library(w).shelf().into(), None) };
    let session = session::find(w, &id);
    let is_book = session.is_some_and(|session| session.kind() == Some(Kind::Book));
    let chapter = session.is_some_and(|session| session.chapter());
    // After a chapter comes the next one, even if it has scenes.
    if is_book || (!chapter && library(w).find(&id).is_some_and(|row| row.has_children)) {
        return (id, None);
    }
    let by_line = workspace(w).selected().and_then(parent_of);
    let by_place = || session?.path().last().map(|crumb| &crumb.id[..]);
    let parent = by_line.or_else(by_place).unwrap_or(ROOT).to_owned();
    (parent, Some(id))
}

fn make(w: &mut Window, kind: Kind) {
    let (parent, after) = target(w);
    create(parent, kind, after);
}

/// Makes a note and opens it, and says so if that fails.
pub fn create(parent: String, kind: Kind, after: Option<String>) {
    attempt(async move { workspace::create(parent, kind, after).await.map(drop) });
}

fn new_inside(w: &mut Window, _: &mut Tx) {
    let parent = workspace(w).note().unwrap_or(library(w).shelf()).to_owned();
    create(parent, Kind::Text, None);
}

/// Stores the text as it is now as a version of its own.
fn keep_version(w: &mut Window, _: &mut Tx) {
    let Some(id) = workspace(w).note().map(str::to_owned) else { return };
    attempt(async move {
        session::flush_all().await;
        api::tell("history.keep", json!({ "id": id })).await?;
        with(|w, _| w.offer("Version kept.", "Name it", |w, _| show_aside(w, AsideTab::History))).await;
        Ok(())
    });
}

pub fn show_aside(w: &mut Window, tab: AsideTab) {
    change(w, |all| {
        all.aside = true;
        all.aside_tab = tab;
    });
}

/// What is still unsaved has to be encrypted before the key goes.
pub fn lock_notes(_: &mut Window, _: &mut Tx) {
    attempt(async {
        session::flush_all().await;
        let unsaved = with(|w, _| session::unsaved_protected(w)).await;
        api::tell("protect.lock", json!({})).await?;
        if let Some((name, why)) = unsaved.into_iter().next() {
            let text = format!("{name} isn't saved yet. {why} It will be once you unlock your notes again.");
            with(move |w, _| w.toast(text)).await;
        }
        Ok(())
    });
}

pub fn sync_now(_: &mut Window, _: &mut Tx) {
    attempt(async { api::tell("sync.now", json!({})).await });
}

fn in_book(w: &Window) -> bool {
    workspace(w).book.is_some()
}

fn on_note(w: &Window) -> bool {
    workspace(w).pane().view.is_note()
}

fn kind_here(w: &Window) -> Option<Kind> {
    let id = workspace(w).note().filter(|_| on_note(w))?;
    session::find(w, id)?.kind()
}

fn of_book(w: &mut Window, view: fn(String) -> View) {
    if let Some(book) = workspace(w).book.clone() {
        workspace_mut(w).show(view(book), Where::Here, None);
    }
}

macro_rules! commands {
    ($($name:ident = $command:expr;)*) => {
        $(pub static $name: Command = $command;)*
        /// All of them, in the order in which lists show them.
        pub static ALL: &[&Command] = &[$(&$name),*];
    };
}

commands! {
    NEW_NOTE = Command::new("New note", "note-pencil", |w, _| make(w, Kind::Text))
        .keys("Mod+N").words("create page chapter scene");
    NEW_INSIDE = Command::new("New note inside this one", "plus", new_inside).keys("Mod+Shift+N").words("child create");
    NEW_SHEET = Command::new("New spreadsheet", "table", |w, _| make(w, Kind::Sheet)).words("table create");
    NEW_MINDMAP = Command::new("New mind map", "tree-structure", |w, _| make(w, Kind::Mindmap)).words("create");
    NEW_SKETCH = Command::new("New sketch", "scribble-loop", |w, _| make(w, Kind::Sketch)).words("drawing diagram create");
    NEW_MAP = Command::new("New relation map", "graph", |w, _| make(w, Kind::Map)).words("connections characters create");
    NEW_BOOK = Command::new("New book", "book", |w, _| dialogs::new_book(w, ROOT, None)).words("novel manuscript create");
    IMPORT = Command::new("Import", "download-simple", |w, _| dialogs::import(w, ROOT))
        .words("files folder word docx epub markdown html manuscript");
    GO_TO = Command::new("Go to a note", "paper-plane-tilt", |w, _| switcher::open(w)).keys("Mod+K").words("open jump");
    SEARCH = Command::new("Search all text", "magnifying-glass", |w, _| dialogs::search(w)).keys("Mod+Shift+F").words("find");
    RECENT = Command::new("Recent notes", "clock", |w, _| workspace_mut(w).visit(View::Recent))
        .words("start home last edited");
    NEW_TAB = Command::new("New tab", "tabs", |w, _| workspace_mut(w).add()).keys("Mod+T");
    CLOSE_TAB = Command::new("Close this tab", "x", |w, _| workspace_mut(w).shut_front()).keys("Mod+W");
    REOPEN_TAB = Command::new("Open the closed tab again", "arrow-u-up-left", |w, _| workspace_mut(w).reopen())
        .keys("Mod+Shift+T").when(|w| workspace(w).reopens());
    NEXT_TAB = Command::new("Next tab", "arrow-right", |w, _| workspace_mut(w).cycle(1))
        .keys("Mod+Tab").when(|w| workspace(w).tabs().len() > 1);
    LAST_TAB = Command::new("Previous tab", "arrow-left", |w, _| workspace_mut(w).cycle(-1))
        .keys("Mod+Shift+Tab").when(|w| workspace(w).tabs().len() > 1);
    BACK = Command::new("Back", "arrow-left", |w, _| workspace_mut(w).pane_mut().step_back()).keys("Alt+ArrowLeft");
    FORWARD = Command::new("Forward", "arrow-right", |w, _| workspace_mut(w).pane_mut().step_forward())
        .keys("Alt+ArrowRight");
    REPLACE = Command::new("Find and replace in this book", "arrows-clockwise", |w, _| of_book(w, View::Find))
        .keys("Mod+Shift+R").words("rename character").when(in_book);
    READ = Command::new("Read this book", "book-open-text", |w, _| of_book(w, View::Read))
        .keys("Mod+Shift+E").words("preview").when(in_book);
    EXPORT_BOOK = Command::new("Export this book", "export", |w, _| {
        if let Some(book) = workspace(w).book.clone() {
            dialogs::export(w, &book);
        }
    }).words("epub word pdf print").when(in_book);
    EXPORT_NOTE = Command::new("Export this note", "export", |w, _| {
        if let Some(note) = workspace(w).note().map(str::to_owned) {
            dialogs::export(w, &note);
        }
    }).words("word markdown html pdf print").when(|w| kind_here(w) == Some(Kind::Text));
    CONNECTIONS = Command::new("Show connections", "graph", |w, _| {
        if let Some(note) = workspace(w).note().map(str::to_owned) {
            workspace_mut(w).show(View::Graph(note), Where::Here, None);
        }
    }).words("map graph relations links").when(on_note);
    KEEP = Command::new("Keep a version", "clock-counter-clockwise", keep_version)
        .keys("Mod+S").words("save history snapshot").when(on_note);
    TEXT = Command::new("Typeface, size and page width of this note", "text-aa", text_panel::open_here)
        .words("font text look wide full lines spacing paragraphs")
        .when(|w| !workspace(w).focus && matches!(kind_here(w), Some(Kind::Text | Kind::Book)));
    FOCUS = Command::new("Focus mode", "corners-out", |w, _| {
        let workspace = workspace_mut(w);
        workspace.focus = !workspace.focus;
    }).keys("F11").words("only the page full screen distraction").when(on_note);
    DIM = Command::new("Dim other paragraphs", "article", |w, _| change(w, |all| all.dim = !all.dim)).words("focus");
    TYPEWRITER = Command::new("Typewriter scrolling", "arrows-in-line-vertical", |w, _| {
        change(w, |all| all.typewriter = !all.typewriter);
    }).words("hold the line in place");
    TREE = Command::new("Show or hide the tree", "sidebar-simple", |w, _| shell::toggle_tree(w))
        .keys("Mod+B").words("sidebar");
    ASIDE = Command::new("Show or hide the side panel", "info", |w, _| change(w, |all| all.aside = !all.aside))
        .keys("Mod+Alt+B").words("details history links comments");
    DARK = Command::new("Dark mode", "moon", |w, _| looks::toggle(w)).words("theme night colours").when(|w| !w.theme.dark);
    LIGHT = Command::new("Light mode", "sun", |w, _| looks::toggle(w)).words("theme day colours").when(|w| w.theme.dark);
    SYNC = Command::new("Sync now", "arrows-clockwise", sync_now).when(|w| !library(w).remotes.is_empty());
    LOCK = Command::new("Lock protected notes", "lock-simple", lock_notes)
        .when(|w| library(w).protection == Protection::Unlocked);
    UNLOCK = Command::new("Unlock protected notes", "lock-simple-open", |w, _| dialogs::unlock(w, |_, _| {}))
        .when(|w| library(w).protection == Protection::Locked);
    TRASH = Command::new("Trash", "trash", |w, _| workspace_mut(w).visit(View::Trash));
    SETTINGS = Command::new("Settings", "gear-six", |w, _| workspace_mut(w).visit(View::Settings(None)))
        .keys("Mod+,").words("preferences sync telegram proton fonts");
}

/// Runs the command that belongs to a key, if there is one.
pub fn press(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let fits = |command: &&&Command| command.shortcut.is_some_and(|keys| keys::matches(event, keys));
    let Some(command) = ALL.iter().filter(fits).find(|command| (command.when)(w)) else { return false };
    (command.run)(w, tx);
    true
}
