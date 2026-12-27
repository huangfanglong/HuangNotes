use huangnotes_base::fonts::{NORMAL, T3, numeral, ui};
use huangnotes_base::types::LibraryInfo;
use huangnotes_base::ui::{Plain, icon_text_button, labelled};
use huangnotes_base::words::{bytes, number};
use huangnotes_base::{CallError, Id, Window, api, attempt, with};
use rune::{El, Tx, col, row, text};
use serde_json::json;

use super::{SettingsPage, buttons, prose, rows, title};
use crate::files;
use crate::state::library::{ROOT, library};
use crate::state::read::{Fault, Reading, read};
use crate::views::dialogs;
use crate::views::parts::select;

#[derive(Default)]
pub struct State {
    info: Reading<LibraryInfo>,
    backups: Reading<Option<u32>>,
}

pub fn follow(w: &mut Window, id: Id<SettingsPage>) {
    let revision = library(w).revision;
    read(w, move |w| Some(&mut w.get_mut(id)?.library.info), revision, Fault::Tell, "library.info", || json!({}));
    read(
        w,
        move |w| Some(&mut w.get_mut(id)?.library.backups),
        (),
        Fault::Tell,
        "local.get",
        || json!({ "key": "backups" }),
    );
}

fn save_copy(_: &mut Window, _: &mut Tx) {
    attempt(async {
        if files::save_backup().await? {
            with(|w, _| w.toast("The backup is written.")).await;
        }
        Ok(())
    });
}

pub fn view(w: &Window, id: Id<SettingsPage>) -> El {
    let t = &w.theme;
    let Some((state, info)) = w.get(id).and_then(|page| Some((&page.library, page.library.info.value.as_ref()?)))
    else {
        return rows();
    };
    let fact = |name: &'static str, value: El| {
        let name = text(name).font(ui(T3, NORMAL)).color(t.ink_3).w(178.0);
        row().w_full().gap(24.0).items_start().child(name).child(value.grow(1.0).shrink())
    };
    let count = |words: String| text(words).font(numeral(T3, NORMAL)).color(t.ink).wrap();
    let facts = col()
        .w_full()
        .gap(7.0)
        .child(fact("Notes", count(number(info.notes))))
        .child(fact("Words", count(number(info.words))))
        .child(fact("Pictures, video and sound", count(format!("{}, {}", number(info.files), bytes(info.file_bytes)))))
        .child(fact("Folder", count(info.folder.clone()).wrap_anywhere().selectable(true)))
        .child(fact("Version", count(info.version.clone())));
    let folder = info.folder.clone();
    let open = icon_text_button(t, Plain, Some("folder-open"), "Open the folder").key("open-folder");
    let open = open.on_press(move |w: &mut Window, tx: &mut Tx| {
        if let Err(error) = tx.open_path(&folder) {
            w.fail(&CallError::new("open", format!("The folder can't be opened ({error}).")));
        }
    });
    let import = icon_text_button(t, Plain, Some("download-simple"), "Import").key("settings-import");
    let import = import.on_press(|w: &mut Window| dialogs::import(w, ROOT));
    let kept = state.backups.value.flatten().unwrap_or(7);
    let choices = [(3, "3"), (7, "7"), (30, "30"), (0, "None")].map(|(count, name)| (count, name.to_owned()));
    let keep = select(t, "backups", "Daily copies to keep", choices, &kept, move |w, count, _| {
        if let Some(page) = w.get_mut(id) {
            page.library.backups.value = Some(Some(count));
        }
        attempt(async move { api::tell("local.set", json!({ "key": "backups", "value": count })).await });
    });
    let about = "Once a day a copy of all notes and their history goes to the backups folder inside the library folder. \
                 Pictures and videos aren't copied, but those that no note shows any more stay in the library folder \
                 for another 30 days.";
    let copy = icon_text_button(t, Plain, Some("download-simple"), "Save a copy elsewhere").key("save-backup");
    let no_store = "This system has no credential store that HuangNotes can use. Sign-ins are encrypted, but their key is \
                    in a file next to them.";
    let desktop = api::core().desktop();
    rows()
        .child(facts)
        .children(desktop.then(|| buttons([open, import])))
        .child(title(w, "Backups"))
        .child(prose(w, about))
        .child(labelled(t, "Daily copies to keep", keep, None, None))
        .children(desktop.then(|| buttons([copy.on_press(save_copy)])))
        .children((!info.keychain).then(|| prose(w, no_store)))
}
