//! The places where the notes of several devices meet, and how they are getting on.

use huangnotes_base::fonts::{NORMAL, STRONG, T3, ui};
use huangnotes_base::time::{day_of, now};
use huangnotes_base::types::{RemoteKind, RemoteState, SyncStatus};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::{Plain, Solid, button, icon_text_button, labelled, quiet, words};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::{El, Tx, col, row, text};
use serde_json::{Value, json};

use super::setup::{self, Setup, place};
use super::{SettingsPage, buttons, prose, rows};
use crate::commands::sync_now;
use crate::state::library::library;
use crate::state::read::{Fault, Reading, read};
use crate::sync::describe;
use crate::views::parts::{busy, select};

#[derive(Default)]
pub struct Sync {
    pub adding: bool,
    /// Which files of other devices come by themselves.
    fetch: Reading<Option<String>>,
    pub setup: Setup,
}

const FETCH: [(&str, &str); 3] = [
    ("small", "Get those up to 64 MB, larger ones when I open them"),
    ("all", "Get all of them"),
    ("opened", "Get each one when I open it"),
];

pub fn follow(w: &mut Window, id: Id<SettingsPage>, tx: &mut Tx) {
    read(
        w,
        move |w| Some(&mut w.get_mut(id)?.sync.fetch),
        (),
        Fault::Ignore,
        "local.get",
        || json!({ "key": "fetchFiles" }),
    );
    setup::follow(w, id, tx);
}

fn tell(command: &'static str, args: Value) -> impl Fn(&mut Window, &mut Tx) + 'static {
    move |_, _| {
        let args = args.clone();
        attempt(async move { api::tell(command, args).await });
    }
}

fn disconnect(id: i64, name: &'static str) {
    let question = Question::new(format!("Disconnect {name}?"), "Disconnect")
        .text("This device stops syncing with it. Your notes stay here, and what is stored there stays too.")
        .danger();
    attempt(async move {
        if question.confirm().await { api::tell("sync.remove", json!({ "id": id })).await } else { Ok(()) }
    });
}

fn join(id: i64) {
    let question = Question::new("Bring the notes together", "Bring together").secret().text(
        "Enter the sync passphrase you chose on the other computer. The notes of both are kept, and from then on that \
         passphrase counts for all.",
    );
    attempt(async move {
        let Some(passphrase) = question.line("").await else { return Ok(()) };
        api::tell("sync.join", json!({ "id": id, "passphrase": passphrase })).await?;
        with(|w, _| w.toast("The notes of both computers are coming together.")).await;
        Ok(())
    });
}

fn change_passphrase(_: &mut Window, _: &mut Tx) {
    attempt(async {
        let Some(old) = Question::new("Present sync passphrase", "Next").secret().line("").await else { return Ok(()) };
        let new = Question::new("New sync passphrase", "Change it")
            .secret()
            .text("Only new devices will be asked for it. The ones you use now stay connected.");
        let Some(new) = new.line("").await else { return Ok(()) };
        api::tell("sync.passphrase", json!({ "old": old, "new": new })).await?;
        with(|w, _| w.toast("The passphrase was changed.")).await;
        Ok(())
    });
}

fn other(w: &Window, remote: &SyncStatus) -> Option<El> {
    let t = &w.theme;
    let other = remote.other.as_ref()?;
    let there = if other.older { "" } else { " To bring them together, open the sync settings there." };
    let about = format!(
        "Another computer has stored notes here since {}, but separately. Neither of the two shows the notes of the \
         other.{there}",
        day_of(other.created_at, now())
    );
    let id = remote.id;
    let together = button(t, if other.apart { Plain } else { Solid }, "Bring them together").key(format!("join-{id}"));
    let together = together.on_press(move |_: &mut Window, _: &mut Tx| join(id));
    let apart = button(t, Plain, "Keep them apart").key(format!("apart-{id}"));
    let apart = apart.on_press(tell("sync.apart", json!({ "id": id })));
    let choice = other.older.then(|| buttons([Some(together), (!other.apart).then_some(apart)].into_iter().flatten()));
    let all = col().w_full().gap(12.0).child(prose(w, &about)).children(choice);
    let loud = other.older && !other.apart;
    Some(if loud { all.px(16.0).py(14.0).radius(8.0).fill(t.panel) } else { all })
}

fn one(w: &Window, remote: &SyncStatus) -> El {
    let t = &w.theme;
    let (id, state) = (remote.id, remote.state);
    let name = place(remote.kind).label;
    let own = (remote.name != name).then(|| quiet(t, &remote.name).font(ui(T3, NORMAL)));
    let title = text(name).role("heading").font(ui(T3, STRONG)).color(t.ink);
    let bad = state == RemoteState::Attention;
    let about = words(t, &describe(remote, now())).color(if bad { t.bad } else { t.ink_2 }).pt(2.0);
    let head = row().flex_wrap().gap(8.0).items_center().child(title).children(own);
    let paused = state == RemoteState::Paused;
    let sync = busy(button(t, Plain, "Sync now").key(format!("sync-now-{id}")), state == RemoteState::Syncing);
    let changed = remote.kind == RemoteKind::Mail && remote.message.as_ref().is_some_and(|m| m.contains("certificate"));
    let trust = button(t, Plain, "Accept the new certificate").key(format!("trust-{id}"));
    let pause = button(t, Plain, if paused { "Resume" } else { "Pause" }).key(format!("pause-{id}"));
    let leave = button(t, Plain, "Disconnect").key(format!("disconnect-{id}"));
    let all = [
        (!paused).then(|| sync.on_press(sync_now)),
        changed.then(|| trust.on_press(tell("sync.trust", json!({ "id": id })))),
        Some(pause.on_press(tell("sync.pause", json!({ "id": id, "paused": !paused })))),
        Some(leave.on_press(move |_: &mut Window, _: &mut Tx| disconnect(id, name))),
    ];
    col()
        .key(format!("remote-{id}"))
        .w_full()
        .gap(12.0)
        .pb(18.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.line)
        .child(col().w_full().child(head).child(about))
        .child(buttons(all.into_iter().flatten()))
        .children(other(w, remote))
}

pub fn view(w: &Window, id: Id<SettingsPage>) -> El {
    let t = &w.theme;
    let Some(sync) = w.get(id).map(|page| &page.sync) else { return rows() };
    let remotes = &library(w).remotes;
    let all = rows().children(remotes.iter().map(|remote| one(w, remote)));
    if sync.adding || remotes.is_empty() {
        return all.child(setup::view(w, id, !remotes.is_empty()));
    }
    let add = icon_text_button(t, Plain, Some("plus"), "Add another place").key("add-place");
    let add = add.on_press(move |w: &mut Window| {
        if let Some(page) = w.get_mut(id) {
            page.sync.adding = true;
        }
    });
    let new = button(t, Plain, "Change the passphrase").key("change-passphrase").on_press(change_passphrase);
    let fetch = sync.fetch.value.clone().flatten().unwrap_or("small".into());
    let choices = FETCH.map(|(value, name)| (value.to_owned(), name.to_owned()));
    let label = "Pictures and videos from other devices";
    let fetch = select(t, "fetch-files", label, choices, &fetch, move |w, value, _| {
        if let Some(page) = w.get_mut(id) {
            page.sync.fetch.value = Some(Some(value.clone()));
        }
        attempt(async move { api::tell("local.set", json!({ "key": "fetchFiles", "value": value })).await });
    });
    let gone = "What is deleted for good, by you or after 15 days in the trash, is deleted in all these places too, with \
                its pictures and videos. You never have to tidy up there.";
    let both = "Two devices that change the same note while apart are brought together paragraph by paragraph. If both \
                changed the same words, the later version stays in the text and the other one goes to the note's \
                history.";
    let more = rows().key("sync-more").child(buttons([add, new])).child(labelled(t, label, fetch, None, None));
    all.child(more.child(prose(w, gone)).child(prose(w, both)))
}
