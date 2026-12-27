//! How the text of one note or book is set, below the button Aa.

use huangnotes_base::fonts::T4;
use huangnotes_base::types::Kind;
use huangnotes_base::ui::bars::within;
use huangnotes_base::ui::{Plain, button, floating, heading, off};
use huangnotes_base::{Id, Window};
use rune::{Align, Cx, El, Side, Tx, col, row};
use serde_json::Value;

use crate::rowmenu;
use crate::state::library::{library, one};
use crate::state::session::{self, Session};
use crate::state::workspace::{View, workspace, workspace_mut};
use crate::views::look_fields::{self, Fields, Target, note, set, try_out};
use crate::views::parts::{link, toggle};
use crate::views::settings::Section;
use crate::views::shell::page_width;
use crate::views::{face_field, prose};

const WIDTH: f32 = 348.0;

/// The panel while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextPanel {
    pane: u64,
    session: Id<Session>,
}

#[derive(Default)]
pub struct Panels(Option<TextPanel>);

pub fn open(w: &mut Window, pane: u64, session: Id<Session>, tx: &mut Tx) {
    w.the_mut::<Panels>().0 = Some(TextPanel { pane, session });
    // It takes the focus, so that the keys work in it at once.
    tx.focus_when_shown("text-panel", false);
}

pub fn is_open(w: &Window) -> bool {
    w.the::<Panels>().0.is_some()
}

/// For the active pane.
pub fn open_here(w: &mut Window, tx: &mut Tx) {
    let pane = workspace(w).pane();
    let number = pane.number;
    if let Some(session) = pane.page.as_ref().and_then(|page| page.session) {
        open(w, number, session, tx);
    }
}

fn close(w: &mut Window, tx: &mut Tx) {
    if let Some(panel) = w.the_mut::<Panels>().0.take() {
        try_out(w, Target::Note(panel.session), None);
        tx.focus(format!("text-{}", panel.pane), false);
    }
}

/// It goes with its page.
pub fn follow(w: &mut Window, tx: &mut Tx) {
    let Some(panel) = w.the::<Panels>().0 else { return };
    let page = workspace(w).tab().panes.iter().find(|pane| pane.number == panel.pane);
    let there = page.and_then(|pane| pane.page.as_ref()).is_some_and(|page| page.session == Some(panel.session));
    if !there {
        close(w, tx);
    }
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> Vec<El> {
    let faces = face_field::popup(w, cx);
    let panel = w.the::<Panels>().0.and_then(|panel| Some((panel, w.get(panel.session)?)));
    let Some((TextPanel { pane, session: id }, session)) = panel else { return faces.into_iter().collect() };
    let t = &w.theme;
    let book = session.kind() == Some(Kind::Book);
    let own = session.meta.look();
    let target = Target::Note(id);
    // Nothing on the page of a book shows what a change does, so the panel does.
    let sample = book && workspace(w).find(pane).is_some_and(|pane| pane.view.is_note());
    let width = WIDTH.min(cx.window_width() - 16.0);
    let fields = Fields { target, page: page_width(w), width: width - 36.0, drawing: sample, paragraphs: None };
    let inside = (library(w).holds(&session.id) && !book).then(|| {
        let on = own.inside.unwrap_or(false);
        toggle(t, on, "Also for the notes inside", None)
            .key("look-inside")
            .on_press(move |w: &mut Window| set(w, target, move |own| own.inside = (!on).then_some(true)))
    });
    let words = match session.model() {
        _ if book => "Every note in the book follows this where it has no settings of its own.".into(),
        Some(model) => {
            format!("What you don't change here follows “{}”.", rowmenu::name(&model.title, false))
        }
        None => "What you don't change here follows the defaults for all notes.".into(),
    };
    let reset = off(button(t, Plain, "Back to the defaults"), own.is_empty()).key("look-reset");
    let reset = reset.on_press(move |w: &mut Window| session::set(w, id, one("look", Value::Null)));
    let defaults =
        link(t, "Change the defaults").key("look-defaults").self_center().on_press(|w: &mut Window, tx: &mut Tx| {
            close(w, tx);
            workspace_mut(w).visit(View::Settings(Some(Section::Text)));
        });
    let title = if book { "Texts in this book" } else { "Text of this note" };
    let content = col()
        .w_full()
        .px(18.0)
        .pt(16.0)
        .pb(18.0)
        .gap(16.0)
        .child(heading(t, title, T4))
        .children(sample.then(|| prose::sample(w, &session.look(w), true)))
        .child(look_fields::view(w, fields))
        .children(inside)
        .child(note(w, &words))
        .child(row().w_full().gap(12.0).items_center().justify_between().child(reset).child(defaults));
    let place = col().key("text-panel").role("dialog").label("Text").w(width);
    let panel = floating(t, within(t, "text-panel-body", place, content))
        .focusable(true)
        .no_focus_ring()
        .modal_tx(true, close)
        .anchored_fit(format!("text-{pane}"), Side::Bottom, Align::End, 6.0);
    [Some(panel), faces].into_iter().flatten().collect()
}
