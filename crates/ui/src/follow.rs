//! What follows from the state of the window, looked at before every frame.

use std::collections::HashSet;

use huangnotes_base::tasks::spawn;
use huangnotes_base::types::Protection;
use huangnotes_base::{Window, api};
use rune::Tx;
use serde_json::json;

use crate::looks;
use crate::reader;
use crate::rowmenu;
use crate::start::{Stage, stage};
use crate::state::library::library;
use crate::state::settings::{change, settings};
use crate::state::workspace::{self, workspace, workspace_mut};
use crate::state::{outline, session};
use crate::views::{aside, dialogs, pane, shell, sidebar, status, switcher, tabs, text_panel, tree};

/// What was told to others last.
#[derive(Default)]
pub struct Told {
    title: String,
    /// The tab in front, whose focus is kept while another one is.
    tab: u64,
    /// When the protected notes were used last, by the clock of the window.
    touched: Option<f64>,
    /// The question that has the keyboard.
    question: Option<String>,
}

pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = looks::follow(w, tx);
    if *stage(w) != Stage::Ready {
        return changed;
    }
    ask(w, tx);
    changed |= pane::follow(w, tx);
    changed |= shell::follow(w, tx);
    changed |= aside::follow(w);
    changed |= sidebar::follow(w, tx);
    changed |= tree::follow(w, tx);
    changed |= reader::follow(w, tx);
    changed |= switcher::follow(w, tx);
    changed |= dialogs::follow(w, tx);
    text_panel::follow(w, tx);
    tabs::follow(w, tx);
    status::follow(w);
    keep_outlines(w);
    workspace::name_tabs(w);
    keep_tabs(w);
    keep_focus(w, tx);
    name_window(w, tx);
    changed
}

/// A question may follow right after another one, in the same place on screen. The caret
/// has to go into its field again.
fn ask(w: &mut Window, tx: &mut Tx) {
    let title = w.question.as_ref().filter(|question| question.value.is_some()).map(|question| question.title.clone());
    let told = w.the_mut::<Told>();
    if told.question != title {
        if title.is_some() {
            tx.focus_when_shown("question-line", false);
        }
        told.question = title;
    }
}

/// The outlines of all books on tabs that somebody has looked at.
fn keep_outlines(w: &mut Window) {
    let seen = workspace(w).tabs().iter().filter(|tab| tab.seen).flat_map(|tab| &tab.panes);
    let sessions = seen.filter_map(|pane| w.get(pane.page.as_ref()?.session?));
    let books: HashSet<String> = sessions.filter_map(session::Session::book).map(str::to_owned).collect();
    outline::keep(w, &books);
}

/// The next start opens the same notes.
fn keep_tabs(w: &mut Window) {
    let (tabs, front) = workspace(w).notes();
    let now = settings(w);
    if (&now.tabs, now.tab) != (&tabs, front) {
        change(w, |all| (all.tabs, all.tab) = (tabs, front));
    }
}

/// The page and the element with the keyboard, if that is in this tab.
fn place(path: &str, tab: u64) -> Option<(String, String)> {
    let (_, inside) = path.split_once(&format!("/tab-page-{tab}/"))?;
    let pane = inside.split('/').find(|part| part.starts_with("pane-"))?;
    let key = inside.rsplit('/').find(|part| !part.starts_with('#'))?;
    Some((pane.to_owned(), key.to_owned()))
}

/// The caret waits in the tab where it was left.
fn keep_focus(w: &mut Window, tx: &mut Tx) {
    let front = workspace(w).tab().number;
    let came = std::mem::replace(&mut w.the_mut::<Told>().tab, front) != front;
    let tab = workspace_mut(w).tab_mut();
    if !came {
        let place = tx.focused_path().and_then(|path| place(path, tab.number));
        tab.focus = place.or(tab.focus.take());
    } else if let Some((pane, key)) = &tab.focus
        // The tabs themselves can be gone through with the arrow keys.
        && !tx.focus_within("tabs")
    {
        tx.focus_when_shown_in(pane, key, false);
    }
}

fn name_window(w: &mut Window, tx: &mut Tx) {
    let pane = workspace(w).pane();
    let (name, _) = pane.view.face();
    let title = if pane.view.id().is_some() { rowmenu::name(&pane.title, false) } else { name };
    let title = format!("{title} – HuangNotes");
    if w.the::<Told>().title != title {
        tx.set_title(&title);
        w.the_mut::<Told>().title = title;
    }
}

/// Protected notes lock themselves after a while without use.
pub fn touch(w: &mut Window, tx: &mut Tx) {
    let now = tx.clock();
    let told = w.the::<Told>().touched;
    if library(w).protection != Protection::Unlocked || told.is_some_and(|at| now - at < 60.0) {
        return;
    }
    w.the_mut::<Told>().touched = Some(now);
    spawn(async {
        // Nobody asked for this, so nothing is said if it fails.
        let _ = api::tell("protect.touch", json!({})).await;
    });
}
