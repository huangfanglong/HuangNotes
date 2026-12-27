use huangnotes_base::types::Protection;
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::{Plain, Solid, button, icon_text_button, labelled};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::{El, Tx};
use serde_json::json;

use super::{SettingsPage, buttons, prose, rows};
use crate::commands::lock_notes;
use crate::state::library::library;
use crate::state::read::{Fault, Reading, read};
use crate::views::dialogs;
use crate::views::parts::select;

#[derive(Default)]
pub struct State(Reading<Option<u32>>);

const TIMES: [(u32, &str); 5] = [
    (5, "After 5 minutes without use"),
    (10, "After 10 minutes without use"),
    (30, "After half an hour without use"),
    (120, "After two hours without use"),
    (0, "Only when I lock or close HuangNotes"),
];

pub fn follow(w: &mut Window, id: Id<SettingsPage>) {
    read(
        w,
        move |w| Some(&mut w.get_mut(id)?.protection.0),
        (),
        Fault::Ignore,
        "local.get",
        || json!({ "key": "lockAfter" }),
    );
}

fn change(_: &mut Window, _: &mut Tx) {
    attempt(async {
        let Some(old) = Question::new("Present password", "Next").secret().line("").await else { return Ok(()) };
        let Some(new) = Question::new("New password", "Change it").secret().line("").await else { return Ok(()) };
        api::tell("protect.change", json!({ "old": old, "new": new })).await?;
        with(|w, _| w.toast("The password was changed.")).await;
        Ok(())
    });
}

pub fn view(w: &Window, id: Id<SettingsPage>) -> El {
    let t = &w.theme;
    let status = library(w).protection;
    let ask = |w: &mut Window, _: &mut Tx| dialogs::unlock(w, |_, _| {});
    let solid = |icon, label, key: &'static str| icon_text_button(t, Solid, Some(icon), label).key(key);
    let first = match status {
        Protection::Unset => solid("lock-simple", "Choose a password", "choose-password").on_press(ask),
        Protection::Locked => solid("lock-simple-open", "Unlock", "unlock-notes").on_press(ask),
        Protection::Unlocked => solid("lock-simple", "Lock now", "lock-notes").on_press(lock_notes),
    };
    let new = button(t, Plain, "Change the password").key("change-password").on_press(change);
    let after = w.get(id).and_then(|page| page.protection.0.value).flatten().unwrap_or(10);
    let times = TIMES.map(|(minutes, name)| (minutes, name.to_owned()));
    let after = select(t, "lock-after", "Lock by itself", times, &after, move |w, minutes, _| {
        if let Some(page) = w.get_mut(id) {
            page.protection.0.value = Some(Some(minutes));
        }
        attempt(async move { api::tell("local.set", json!({ "key": "lockAfter", "value": minutes })).await });
    });
    let about = "A protected note is encrypted on this device: its title, text, history, pictures. One password opens \
                 all of them for a while. You protect a note from its menu in the tree.";
    rows()
        .child(prose(w, about))
        .child(prose(w, "Nobody can recover the password. Without it, protected notes are lost."))
        .child(buttons([Some(first), (status != Protection::Unset).then_some(new)].into_iter().flatten()))
        .child(labelled(t, "Lock by itself", after, None, None))
}
