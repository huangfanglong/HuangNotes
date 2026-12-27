//! The settings, and setting up sync. No test looks at accounts of whoever runs it: all
//! that would do so gets a prepared answer.
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::*;
use huangnotes_base::CallError;
use huangnotes_base::look::Measure;
use huangnotes_base::theme::Accent;
use huangnotes_base::types::{Event, RemoteKind, RemoteState, SyncStatus};
use huangnotes_ui::state::settings::{Indent, Quotes, Scheme, settings};
use serde_json::{Value, json};

fn desk(section: &str) -> Desk {
    let mut desk = Desk::sized((1320.0, 1500.0), |core| drop(core.text("root", "Harbour", &["Some words."])));
    desk.click("settings");
    desk.click(&format!("section-{section}"));
    desk
}

fn local(desk: &Desk, key: &str) -> Value {
    desk.core.run("local.get", json!({ "key": key })).unwrap()
}

#[test]
fn colours_are_chosen() {
    let mut desk = desk("appearance");
    desk.click("theme-dark");
    assert!(desk.state().theme.dark);
    desk.click("theme-system");
    assert!(!desk.state().theme.dark);
    desk.click("accent-mulberry");
    assert_eq!((settings(desk.state()).accent, desk.state().theme.accent_name), (Accent::Mulberry, Accent::Mulberry));
    desk.wait(0.5);
    let kept = local(&desk, "interface");
    assert_eq!((&kept["theme"], &kept["accent"]), (&json!("system"), &json!("mulberry")));
    assert_eq!(settings(desk.state()).theme, Scheme::System);
}

#[test]
fn how_texts_are_set_is_chosen_for_all() {
    let mut desk = desk("text");
    desk.rt.focus_by_role("slider", "Size");
    desk.press("ArrowRight");
    desk.rt.focus_by_role("slider", "Space between lines");
    desk.press("ArrowLeft");
    desk.rt.focus_by_role("slider", "Page width");
    desk.press("End");
    desk.click("default-justify");
    let all = settings(desk.state());
    assert_eq!((all.size, all.leading, all.measure, all.justify), (20.0, 1.65, Measure::Full, true));
    desk.menu("indent", &["First line indented everywhere"]);
    desk.menu("quotes", &["„German“ and ‚inside‘"]);
    // The arrows change a choice without its menu.
    desk.rt.focus_by_role("combobox", "Quotation marks");
    desk.press("ArrowDown");
    let all = settings(desk.state());
    assert_eq!((all.indent, all.quotes), (Indent::Everywhere, Quotes::French));
    for key in ["dashes", "spelling", "dim", "typewriter"] {
        desk.click(key);
    }
    let all = settings(desk.state());
    assert_eq!((all.dashes, all.spelling, all.dim, all.typewriter), (false, false, true, true));
    desk.click("daily-goal");
    desk.write("500");
    desk.press("Tab");
    assert_eq!(settings(desk.state()).daily_goal, 500);
    desk.press("Mod+W");
    let id = desk.core.run("tree.children", json!({ "parent": "root" })).unwrap()[0]["id"].as_str().unwrap().to_owned();
    desk.open(&id);
    assert!(desk.shows("Today 2") && desk.shows(" / 500"), "{}", desk.words());
}

#[test]
fn a_slider_is_dragged_and_shows_what_it_would_do() {
    let mut desk = desk("text");
    let slider = desk.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("default-size")).unwrap();
    let [x, y, w, h] = slider.rect;
    let (from, to) = ((x + w * 0.32, y + h / 2.0), (x + w - 8.0, y + h / 2.0));
    desk.rt.pointer_move(from.0, from.1);
    desk.rt.pointer_down(from.0, from.1);
    desk.rt.pointer_move(to.0, to.1);
    desk.rt.frame(0.02);
    desk.rt.frame(0.02);
    // On the way it only shows. Letting go is the choice.
    assert!(desk.shows("32") && settings(desk.state()).size == 19.0, "{}", desk.words());
    desk.rt.pointer_up(to.0, to.1);
    desk.settle();
    assert_eq!(settings(desk.state()).size, 32.0);
}

#[test]
fn protected_notes_get_a_password_and_another_one() {
    let mut desk = desk("protection");
    desk.click("choose-password");
    desk.write("eight letters");
    desk.press("Tab");
    desk.write("eight letters");
    desk.press("Enter");
    assert!(desk.has("lock-notes"), "{}", desk.words());
    desk.click("change-password");
    desk.write("eight letters");
    desk.press("Enter");
    desk.write("nine letters");
    desk.press("Enter");
    assert!(desk.shows("The password was changed."), "{}", desk.words());
    desk.click("lock-notes");
    desk.click("unlock-notes");
    desk.write("nine letters");
    desk.press("Enter");
    assert!(desk.has("lock-notes"));
    desk.menu("lock-after", &["After half an hour without use"]);
    assert_eq!(local(&desk, "lockAfter"), 30);
}

#[test]
fn the_library_says_what_is_in_it() {
    let mut desk = desk("library");
    assert!(
        desk.shows("Version") && desk.shows(&desk.dir.path().join("library").display().to_string()),
        "{}",
        desk.words()
    );
    desk.click("open-folder");
    assert_eq!(desk.rt.take_path_requests().len(), 1);
    desk.menu("backups", &["30"]);
    assert_eq!(local(&desk, "backups"), 30);
    desk.click("save-backup");
    let path = desk.dir.path().join("copy.db");
    desk.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    desk.settle();
    assert!(desk.shows("The backup is written.") && path.exists());
    desk.click("settings-import");
    assert!(desk.has("import"));
}

#[test]
fn the_clipper_is_turned_on_and_its_code_copied() {
    let on = Arc::new(AtomicBool::new(false));
    let mut desk = Desk::new(|core| {
        let status = |on: bool| json!({ "on": on, "address": "", "code": on.then_some("a-b-c"), "problem": null });
        let (is, set) = (on.clone(), on.clone());
        core.answer("clipper.status", move |_| Ok(status(is.load(Ordering::SeqCst))));
        core.answer("clipper.set", move |args| {
            set.store(args["on"] == true, Ordering::SeqCst);
            Ok(status(args["on"] == true))
        });
    });
    desk.click("settings");
    desk.click("section-clipper");
    assert!(!desk.has("copy-code"));
    desk.click("clipper");
    assert!(on.load(Ordering::SeqCst) && desk.shows("a-b-c"), "{}", desk.words());
    desk.click("copy-code");
    // This is the clipboard of a window that nobody sees.
    assert!(desk.shows("Copied.") && desk.rt.take_copy_request().is_some());
    desk.click("clipper");
    assert!(!desk.has("copy-code"));
}

#[test]
fn all_shortcuts_are_listed() {
    let desk = desk("shortcuts");
    assert!(
        ["Ctrl+Shift+F", "Search all text", "Bold", "Ctrl+B", "Link another note"]
            .iter()
            .all(|words| desk.shows(words)),
        "{}",
        desk.words()
    );
}

#[test]
fn the_license_and_the_parts_by_others_can_be_read() {
    let mut desk = desk("license");
    let (license, parts) = ("GNU AFFERO GENERAL PUBLIC LICENSE", "Gentium Book Plus");
    assert!(desk.shows("Copyright © 2026") && desk.shows(license) && !desk.shows(parts), "{}", desk.words());
    desk.click("read-parts");
    assert!(desk.shows(parts) && !desk.shows(license), "{}", desk.words());
    // It can be read to its last line, over all that is only set when it comes into sight.
    let last = "OTHER DEALINGS IN THE FONT SOFTWARE.";
    for _ in 0..400 {
        if desk.shows(last) {
            break;
        }
        desk.rt.wheel(900.0, 700.0, -900.0);
        desk.settle();
    }
    assert!(desk.shows(last), "{}", desk.words());
    desk.click("section-shortcuts");
    assert!(!desk.shows(parts));
    desk.click("section-license");
    desk.click("read-license");
    assert!(desk.shows(license) && !desk.shows(parts), "{}", desk.words());
}

fn place(other: Value) -> SyncStatus {
    let now = huangnotes_base::time::now();
    let mut there = json!({ "id": "x", "createdAt": now, "older": true, "apart": false });
    there.as_object_mut().unwrap().extend(other.as_object().unwrap().clone());
    let place = json!({ "id": 7, "kind": "onedrive", "name": "mai@example.com", "state": "idle", "syncedAt": now, "stored": 1000, "other": there });
    serde_json::from_value(place).unwrap()
}

fn synced(other: Value) -> Desk {
    let mut desk = desk("sync");
    for command in ["sync.join", "sync.apart", "sync.pause", "sync.remove", "sync.now", "sync.passphrase"] {
        desk.core.answer(command, |_| Ok(Value::Null));
    }
    desk.core.tell(Event::Sync { remotes: vec![place(other)] });
    desk.settle();
    desk
}

#[test]
fn the_notes_of_two_computers_come_together() {
    let mut desk = synced(json!({}));
    assert!(desk.shows("Another computer has stored notes here since today, but separately."), "{}", desk.words());
    desk.click("join-7");
    desk.write("a few scratch words");
    desk.press("Enter");
    assert_eq!(desk.core.calls("sync.join"), [json!({ "id": 7, "passphrase": "a few scratch words" })]);
    assert!(desk.shows("The notes of both computers are coming together."));
}

#[test]
fn they_stay_apart_on_request_and_that_can_still_change() {
    let mut desk = synced(json!({}));
    desk.click("apart-7");
    assert_eq!(desk.core.calls("sync.apart"), [json!({ "id": 7 })]);
    desk.core.tell(Event::Sync { remotes: vec![place(json!({ "apart": true }))] });
    desk.settle();
    assert!(!desk.has("apart-7") && desk.has("join-7"));
}

#[test]
fn the_other_computer_has_to_move_if_it_came_later() {
    let desk = synced(json!({ "older": false }));
    assert!(
        desk.shows("To bring them together, open the sync settings there.") && !desk.has("join-7"),
        "{}",
        desk.words()
    );
}

#[test]
fn a_place_is_paused_left_and_its_passphrase_changed() {
    let mut desk = synced(json!({}));
    assert!(desk.shows("OneDrive") && desk.shows("mai@example.com"));
    desk.click("sync-now-7");
    desk.click("pause-7");
    assert_eq!(desk.core.calls("sync.pause"), [json!({ "id": 7, "paused": true })]);
    desk.click("disconnect-7");
    assert!(desk.shows("Disconnect OneDrive?"));
    desk.click("question-yes");
    assert_eq!((desk.core.calls("sync.remove").len(), desk.core.calls("sync.now").len()), (1, 1));
    desk.click("change-passphrase");
    desk.write("the old words");
    desk.press("Enter");
    desk.write("some new words");
    desk.press("Enter");
    assert_eq!(desk.core.calls("sync.passphrase"), [json!({ "old": "the old words", "new": "some new words" })]);
    desk.menu("fetch-files", &["Get all of them"]);
    assert_eq!(local(&desk, "fetchFiles"), "all");
    // OneDrive is there already, so another place is offered without it.
    desk.click("add-place");
    assert!(desk.has("place-telegram") && !desk.has("place-onedrive"));
    desk.click("setup-cancel");
    assert!(desk.has("add-place"));
}

#[test]
fn a_changed_certificate_is_accepted_only_by_hand() {
    let mut desk = synced(json!({}));
    desk.core.answer("sync.trust", |_| Ok(Value::Null));
    let mut bridge = place(json!({}));
    bridge.kind = RemoteKind::Mail;
    bridge.state = RemoteState::Attention;
    bridge.message = Some("The certificate of the mail server has changed.".into());
    assert!(!desk.has("trust-7"));
    desk.core.tell(Event::Sync { remotes: vec![bridge] });
    desk.settle();
    desk.click("trust-7");
    assert_eq!(desk.core.calls("sync.trust"), [json!({ "id": 7 })]);
}

fn found(more: Value) -> Value {
    let mut found = json!({ "libraries": [], "known": false, "name": "mai@example.com", "folder": "C:\\OneDrive\\HuangNotes", "waits": null });
    found.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    found
}

#[test]
fn one_of_two_onedrives_is_chosen_and_connected() {
    let mut desk = desk("sync");
    desk.core.answer("sync.prepare", |args| {
        let accounts = json!([{ "name": "mai@example.com", "path": "C:\\OneDrive" }, { "name": "C:\\OneDrive - Contoso", "path": "C:\\OneDrive - Contoso" }]);
        Ok(if args.get("path").is_some() { found(json!({ "waits": "OneDrive isn't running." })) } else { json!({ "accounts": accounts }) })
    });
    desk.core.answer("sync.connect", |_| Ok(Value::Null));
    desk.click("place-onedrive");
    assert!(desk.shows("Which OneDrive should your notes go to?"));
    desk.click("account-0");
    assert_eq!(desk.core.calls("sync.prepare")[1], json!({ "kind": "onedrive", "path": "C:\\OneDrive" }));
    assert!(
        desk.shows("Is this your first computer that syncs with it?") && desk.shows("OneDrive isn't running."),
        "{}",
        desk.words()
    );
    desk.click("first-yes");
    assert!(
        desk.shows("Your notes will be stored in C:\\OneDrive\\HuangNotes.") && desk.shows("Choose a passphrase."),
        "{}",
        desk.words()
    );
    desk.write("too short");
    desk.press("Tab");
    desk.write("too short");
    desk.press("Enter");
    assert!(desk.shows("The passphrase needs at least 10 characters.") && desk.core.calls("sync.connect").is_empty());
    for (key, words) in [("passphrase", "a few scratch words"), ("passphrase-again", "a few other words")] {
        desk.click(key);
        desk.press("Mod+A");
        desk.write(words);
    }
    desk.click("setup-connect");
    assert!(desk.shows("The two passphrases differ."));
    desk.click("passphrase-again");
    desk.press("Mod+A");
    desk.write("a few scratch words");
    desk.click("setup-connect");
    assert_eq!(desk.core.calls("sync.connect"), [json!({ "passphrase": "a few scratch words", "new": true })]);
    assert!(desk.shows("Connected. The first sync has begun."));
}

#[test]
fn the_files_of_another_computer_are_waited_for() {
    let there = Arc::new(AtomicBool::new(false));
    let mut desk = desk("sync");
    let arrived = there.clone();
    desk.core.answer("sync.prepare", move |_| {
        let now = huangnotes_base::time::now();
        Ok(found(json!({ "libraries": if arrived.load(Ordering::SeqCst) { vec![now] } else { vec![] } })))
    });
    desk.click("place-onedrive");
    desk.click("first-no");
    assert!(
        desk.shows("Waiting for the files of your other computer.")
            && desk.shows("with the same OneDrive as here: mai@example.com"),
        "{}",
        desk.words()
    );
    desk.wait(6.0);
    assert!(desk.shows("Waiting for the files") && desk.core.calls("sync.prepare").len() == 3);
    there.store(true, Ordering::SeqCst);
    desk.wait(3.0);
    assert!(
        desk.shows("There is a HuangNotes library here, stored since today.") && !desk.shows("Type it again"),
        "{}",
        desk.words()
    );
    let asked = desk.core.calls("sync.prepare").len();
    desk.wait(6.0);
    assert_eq!(desk.core.calls("sync.prepare").len(), asked);
    // It can still be stored beside the one that is there.
    desk.click("setup-fresh");
    assert!(desk.shows("Type it again"));
}

#[test]
fn a_place_that_is_not_there_says_so_and_leads_back() {
    let mut desk = desk("sync");
    desk.core.fail("sync.prepare", "OneDrive isn't set up on this computer.");
    desk.click("place-onedrive");
    assert!(desk.shows("OneDrive isn't set up on this computer."));
    desk.click("setup-back");
    assert!(desk.shows("Choose where your notes meet."));
}

#[test]
fn a_folder_a_server_and_a_mailbox_are_asked_for_what_they_need() {
    let mut desk = desk("sync");
    desk.core.answer("sync.prepare", |_| Ok(found(json!({ "libraries": [1], "folder": null }))));
    desk.click("place-folder");
    desk.rt.resolve_file_dialog(None).unwrap();
    desk.settle();
    assert!(desk.has("place-folder"));
    desk.click("place-folder");
    desk.rt.resolve_file_dialog(Some("D:/Notes".into())).unwrap();
    desk.settle();
    assert_eq!(desk.core.calls("sync.prepare").last().unwrap()["path"], "D:/Notes");
    assert!(desk.shows("Enter its passphrase to open it on this device."), "{}", desk.words());
    desk.click("setup-back");

    desk.click("place-server");
    desk.press("End");
    desk.write("notes.example.com");
    desk.click("server-token");
    desk.write("token");
    desk.press("Enter");
    assert_eq!(
        desk.core.calls("sync.prepare").last().unwrap(),
        &json!({ "kind": "server", "url": "https://notes.example.com", "token": "token" })
    );
    desk.click("setup-back");

    desk.click("place-mail");
    desk.click("mail-bridge");
    assert_eq!(desk.rt.take_url_requests(), ["https://proton.me/mail/bridge"]);
    desk.click("mail-user");
    desk.write("mai");
    desk.press("Tab");
    desk.write("from the bridge");
    desk.click("mail-other");
    desk.click("mail-port");
    desk.press("Mod+A");
    desk.write("993");
    desk.menu("mail-security", &["TLS"]);
    desk.click("mail-go");
    let asked = json!({ "kind": "mail", "host": "127.0.0.1", "port": 993, "security": "Tls", "user": "mai", "password": "from the bridge", "folder": null, "certificate": null });
    assert_eq!(desk.core.calls("sync.prepare").last().unwrap(), &asked);
}

#[test]
fn telegram_is_signed_in_by_scanning_a_code() {
    let polls = Arc::new(AtomicUsize::new(0));
    let mut desk = desk("sync");
    let count = polls.clone();
    desk.core.answer("telegram.start", |_| Ok(Value::Null));
    desk.core.answer("telegram.qr", |_| {
        let expires = huangnotes_base::time::now() / 1000 + 30;
        Ok(json!({ "url": "tg://login?token=abcdef", "expires": expires }))
    });
    desk.core.answer("telegram.poll", move |_| {
        let signed = count.fetch_add(1, Ordering::SeqCst) == 3;
        Ok(if signed { json!({ "password": true, "hint": "the cat" }) } else { Value::Null })
    });
    desk.core.answer("telegram.password", |_| Ok(json!({ "name": "Mai" })));
    desk.core.answer("sync.prepare", |_| Ok(found(json!({ "folder": null }))));
    desk.click("place-telegram");
    desk.click("telegram-open");
    assert_eq!(desk.rt.take_url_requests(), ["https://my.telegram.org"]);
    desk.click("telegram-id");
    desk.write("12345");
    desk.press("Tab");
    desk.write("0123456789abcdef");
    desk.press("Enter");
    assert_eq!(desk.core.calls("telegram.start"), [json!({ "apiId": 12345, "apiHash": "0123456789abcdef" })]);
    assert!(desk.has("telegram-code-to-scan"));
    desk.wait(5.0);
    assert!(desk.shows("Your hint: the cat"), "{}", desk.words());
    desk.write("secret");
    desk.press("Enter");
    // Nothing is there, and Telegram carries no files that could still come.
    assert!(desk.shows("Choose a passphrase."), "{}", desk.words());
    assert_eq!(desk.core.calls("telegram.qr").len(), 1);
}

#[test]
fn telegram_is_signed_in_by_phone_and_says_what_is_wrong() {
    let mut desk = desk("sync");
    for command in ["telegram.start", "telegram.phone", "telegram.poll"] {
        desk.core.answer(command, |_| Ok(Value::Null));
    }
    desk.core.answer("telegram.qr", |_| Err(CallError::new("telegram", "Telegram can't be reached.")));
    desk.click("place-telegram");
    desk.click("telegram-id");
    desk.write("one");
    desk.press("Enter");
    assert!(desk.shows("The api_id is a number."));
    desk.press("Mod+A");
    desk.write("12345");
    desk.press("Enter");
    assert!(desk.shows("Telegram can't be reached.") && desk.has("telegram-again"), "{}", desk.words());
    desk.click("telegram-by-phone");
    desk.click("telegram-by-code");
    assert!(desk.has("telegram-code-to-scan"));
    desk.click("telegram-by-phone");
    desk.write("+84 123");
    desk.press("Enter");
    assert_eq!(desk.core.calls("telegram.phone"), [json!({ "phone": "+84 123" })]);
    desk.core.fail("telegram.code", "That code is wrong.");
    desk.write("11111");
    desk.press("Enter");
    assert!(desk.shows("That code is wrong."), "{}", desk.words());
    desk.click("setup-back");
    assert!(desk.has("place-telegram"));
}
