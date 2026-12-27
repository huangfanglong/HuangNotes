//! What was deleted, for 15 days.

use huangnotes_base::fonts::{NORMAL, T2, T3, T6, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::time::{ago, left, now};
use huangnotes_base::types::{RemoteState, Trashed};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::{Danger, Plain, button, heading, quiet};
use huangnotes_base::words::plural;
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::{El, Tx, col, el, row, text};
use serde_json::json;

use crate::icons::trashed_icon;
use crate::rowmenu;
use crate::state::library::library;
use crate::state::read::{Fault, Reading, read};
use crate::state::workspace::{Open, open};
use crate::views::parts::{middle, scroller, title_link};

#[derive(Default)]
pub struct TrashPage(Reading<Vec<Trashed>>);

pub fn follow(w: &mut Window, id: Id<TrashPage>) {
    let revision = library(w).revision;
    read(w, move |w| Some(&mut w.get_mut(id)?.0), revision, Fault::Tell, "trash.list", || json!({}));
}

fn restore(note: &Trashed) {
    let (id, name) = (note.id.clone(), rowmenu::name(&note.title, note.locked).to_owned());
    attempt(async move {
        api::tell("trash.restore", json!({ "id": id })).await?;
        with(move |w, _| {
            w.offer(format!("“{name}” is back."), "Open it", move |w, _| open(w, &id, Open::default()))
        })
        .await;
        Ok(())
    });
}

fn purge(note: &Trashed) {
    let name = rowmenu::name(&note.title, note.locked);
    let goes = match note.inside {
        0 => "It goes with".into(),
        inside => format!("It goes with {} inside it and", plural(inside, "note")),
    };
    let question = Question::new(format!("Delete “{name}” for good?"), "Delete for good")
        .text(format!("{goes} its whole history, on all your devices. This can't be undone."))
        .danger();
    let args = json!({ "id": note.id });
    attempt(async move { if question.confirm().await { api::tell("trash.purge", args).await } else { Ok(()) } });
}

fn empty(notes: &[Trashed]) {
    let count: u32 = notes.iter().map(|note| 1 + note.inside).sum();
    let text = format!(
        "{} and their whole history will be deleted on all your devices. This can't be undone.",
        plural(count, "note")
    );
    let question = Question::new("Empty the trash?", "Empty the trash").text(text).danger();
    attempt(async move { if question.confirm().await { api::tell("trash.empty", json!({})).await } else { Ok(()) } });
}

fn one(w: &Window, note: &Trashed, narrow: bool) -> El {
    let t = &w.theme;
    let name = rowmenu::name(&note.title, note.locked);
    let id = note.id.clone();
    let title = title_link(name, ui(T3, 560.0), t.ink)
        .key(format!("trashed-{id}"))
        .on_press(move |w: &mut Window| open(w, &id, Open::default()));
    let inside = if note.inside > 0 { format!(", with {} inside", plural(note.inside, "note")) } else { String::new() };
    let words = if note.words > 0 { format!(", {}", plural(note.words, "word")) } else { String::new() };
    let about = quiet(t, &format!("Deleted {}{inside}{words}", ago(note.trashed_at, now())));
    let about = col().grow(1.0).shrink().items_start().child(title).child(about);
    // What is overdue waits until it is sure that no other device took it out.
    let waits = library(w).remotes.iter().any(|r| !matches!(r.state, RemoteState::Idle | RemoteState::Syncing));
    let soon = if waits { "Goes after the next sync" } else { "Goes soon" };
    let goes = text(left(note.goes_at, now()).unwrap_or(soon.into())).font(ui(T2, NORMAL)).color(t.ink_3);
    let (back, gone) = (note.clone(), note.clone());
    let back = button(t, Plain, "Take it out")
        .key(format!("restore-{}", note.id))
        .on_press(move |_: &mut Window, _: &mut Tx| restore(&back));
    let gone = button(t, Danger, "Delete for good")
        .key(format!("purge-{}", note.id))
        .on_press(move |_: &mut Window, _: &mut Tx| purge(&gone));
    let sign = glyph(&trashed_icon(note), 18.0, t.ink);
    let line = if narrow {
        let below = row().w_full().pl(28.0).gap(10.0).items_center().child(goes.grow(1.0)).child(back).child(gone);
        let above = row().w_full().gap(10.0).items_center().child(sign).child(about);
        col().gap(8.0).child(above).child(below)
    } else {
        row().gap(10.0).items_center().child(sign).child(about).child(goes.mr(6.0)).child(back).child(gone)
    };
    line.w_full().py(10.0).border_sides([0.0, 0.0, 1.0, 0.0], t.line)
}

pub fn view(w: &Window, id: Id<TrashPage>, width: f32) -> El {
    let t = &w.theme;
    let notes = w.get(id).and_then(|page| page.0.value.as_deref());
    let all = notes.unwrap_or_default();
    let head = row().w_full().min_h(34.0).mb(14.0).items_center().justify_between().child(heading(t, "Trash", T6));
    let clear = (!all.is_empty()).then(|| {
        let notes = all.to_vec();
        let clear = button(t, Plain, "Empty the trash").key("empty-trash");
        clear.on_press(move |_: &mut Window, _: &mut Tx| empty(&notes))
    });
    let about = notes.map(|notes| {
        let first = if notes.is_empty() { "The trash is empty. " } else { "" };
        let rest = "Notes you delete stay here for 15 days. Then they are deleted for good, on all your devices.";
        quiet(t, &format!("{first}{rest}")).font(ui(T3, NORMAL)).mb(8.0)
    });
    let list = col().role("list").w_full().children(all.iter().map(|note| one(w, note, width <= 560.0)));
    let content = col().w_full().px(32.0).pt(32.0).pb(80.0).child(head.children(clear)).children(about).child(list);
    el().w_full().grow(1.0).min_h(0.0).child(scroller(
        &w.theme,
        format!("trash-{}", id.number()),
        middle(800.0, content),
    ))
}
