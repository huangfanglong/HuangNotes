//! The versions of a note that were kept.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, T3, numeral, ui};
use huangnotes_base::time::{clock_time, day_of, now};
use huangnotes_base::types::{Reason, Revision};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::menu::{At, Item};
use huangnotes_base::ui::{On, Plain, R2, icon_button, icon_text_button, quiet};
use huangnotes_base::words::plural;
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::{Color, El, Tx, col, row, text};
use serde_json::json;

use crate::state::library::library;
use crate::state::read::{Fault, Reading, read};
use crate::state::session::{self, Session};
use crate::state::workspace::{workspace, workspace_mut};
use crate::views::parts::{group_heading, pressable};

pub struct History {
    session: Id<Session>,
    versions: Reading<Vec<Revision>>,
}

impl History {
    pub fn new(session: Id<Session>) -> Self {
        Self { session, versions: Reading::default() }
    }
}

/// Why a version was kept, or the name that somebody gave it.
pub fn reason(version: &Revision) -> &str {
    if !version.label.is_empty() {
        return &version.label;
    }
    match version.reason {
        Reason::Auto => "Kept while writing",
        Reason::Saved => "Kept by you",
        Reason::Cut => "Before a large cut",
        Reason::Restore => "Before an older version came back",
        Reason::Replace => "Before a replacement in the book",
        Reason::Conflict => "From another device",
    }
}

/// The same with a capital letter.
pub fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

pub fn follow(w: &mut Window, id: Id<History>) {
    let Some(note) = w.get(id).and_then(|history| w.get(history.session)).map(|session| session.id.clone()) else {
        return;
    };
    let args = json!({ "id": note });
    let revision = library(w).revision;
    read(w, move |w| Some(&mut w.get_mut(id)?.versions), (note, revision), Fault::Tell, "history.list", || args);
}

/// Has the list read again after something was done with it.
async fn again(id: Id<History>) {
    with(move |w, _| {
        if let Some(history) = w.get_mut(id) {
            history.versions.stale();
        }
    })
    .await;
}

fn keep(w: &mut Window, id: Id<History>) {
    let Some(owner) = w.get(id).map(|history| history.session) else { return };
    let Some(note) = w.get(owner).map(|session| session.id.clone()) else { return };
    attempt(async move {
        let question = Question::new("Keep this version", "Keep").label("Name, if you like");
        let Some(label) = question.line("").await else { return Ok(()) };
        session::flush(owner).await;
        api::tell("history.keep", json!({ "id": note, "label": label })).await?;
        again(id).await;
        Ok(())
    });
}

fn menu(w: &mut Window, id: Id<History>, version: &Revision, tx: &mut Tx) {
    let (renamed, label) = (version.id.clone(), version.label.clone());
    let rename = Item::new(if label.is_empty() { "Give it a name" } else { "Rename" });
    let rename = rename.icon("pencil-simple").run(move |_, _| {
        let (version, now) = (renamed.clone(), label.clone());
        attempt(async move {
            let Some(label) = Question::new("Name of this version", "Save").line(&now).await else { return Ok(()) };
            api::tell("history.label", json!({ "id": version, "label": label })).await?;
            again(id).await;
            Ok(())
        });
    });
    let gone = version.id.clone();
    let delete = Item::new("Delete this version").icon("trash").danger().run(move |_, _| {
        let version = gone.clone();
        attempt(async move {
            api::tell("history.delete", json!({ "id": version })).await?;
            with(move |w, _| {
                let shown = &mut workspace_mut(w).pane_mut().version;
                if shown.as_ref().is_some_and(|shown| shown.id == version) {
                    *shown = None;
                }
            })
            .await;
            again(id).await;
            Ok(())
        });
    });
    w.open_menu(At::BelowRight(format!("version-more-{}", version.id)), vec![rename.into(), delete.into()], tx);
}

fn one(w: &Window, id: Id<History>, version: &Revision) -> El {
    let t = &w.theme;
    let current = workspace(w).pane().version.as_ref().is_some_and(|shown| shown.id == version.id);
    let words = if version.words > 0 { format!(", {}", plural(version.words, "word")) } else { String::new() };
    let weight = if version.label.is_empty() { NORMAL } else { STRONG };
    let reason_ = reason(version);
    let content = col()
        .w_full()
        .child(text(reason_.to_owned()).font(ui(T3, weight)).color(t.ink).wrap().a11y_hidden())
        .child(text(format!("{}{words}", clock_time(version.at))).font(numeral(T2, NORMAL)).color(t.ink_3));
    let shown = version.clone();
    let open = pressable(reason_)
        .key(format!("version-{}", version.id))
        .grow(1.0)
        .shrink()
        .px(8.0)
        .py(6.0)
        .child(content)
        .on_press(move |w: &mut Window| workspace_mut(w).pane_mut().version = Some(shown.clone()));
    let of_menu = version.clone();
    let more = icon_button(t, On::Page, "dots-three", "More", 16.0, false)
        .key(format!("version-more-{}", version.id))
        .on_press(move |w: &mut Window, tx: &mut Tx| menu(w, id, &of_menu, tx));
    let line = row().mx(-8.0).items_center().radius(R2).fill(if current { t.tint } else { Color::TRANSPARENT });
    let line = if current { line } else { line.hover_fill(t.well) };
    line.child(open).child(more)
}

pub fn view(w: &Window, id: Id<History>) -> El {
    let t = &w.theme;
    let keep_ = icon_text_button(t, Plain, Some("clock-counter-clockwise"), "Keep this version").key("keep-version");
    let mut all = col().w_full().child(row().child(keep_.on_press(move |w: &mut Window| keep(w, id))));
    let Some(versions) = w.get(id).and_then(|history| history.versions.value.as_ref()) else { return all };
    if versions.is_empty() {
        let words = "While you write, a version is kept every ten minutes, and before any large cut. You can also keep \
                     one yourself with Ctrl+S.";
        return all.child(quiet(t, words).font(ui(T3, NORMAL)).pt(16.0));
    }
    let now = now();
    for day in versions.chunk_by(|a, b| day_of(a.at, now) == day_of(b.at, now)) {
        let heading = group_heading(t, &capital(&day_of(day[0].at, now)));
        let lines = day.iter().map(|version| one(w, id, version));
        all = all.child(col().w_full().pt(18.0).gap(4.0).child(heading).children(lines));
    }
    all
}
