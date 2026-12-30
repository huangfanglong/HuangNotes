use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use huangnotes_doc::text::plain;
use huangnotes_remote::MemoryRemote;
use serde_json::{Value, json};

use super::*;
use crate::library::testing::*;
use crate::{Place, ProtectStatus, ROOT, SearchOptions};

mod clear;
mod sealed;

const PASSPHRASE: &str = "correct horse battery";
const ALL: SyncOptions = SyncOptions { fetch_up_to: u64::MAX };

struct Device<R = MemoryRemote> {
    lib: TestLibrary,
    remote: R,
    id: i64,
    vault: Vault,
}

impl<R> std::ops::Deref for Device<R> {
    type Target = TestLibrary;
    fn deref(&self) -> &TestLibrary {
        &self.lib
    }
}

impl<R: Remote + Clone> Device<R> {
    async fn connect(lib: TestLibrary, remote: &R, new: bool) -> Self {
        let (id, vault) = attach(&lib, remote, "memory", &json!({}), PASSPHRASE, new).await.unwrap();
        Self { lib, remote: remote.clone(), id, vault }
    }

    async fn sync(&self) -> Outcome {
        let outcome = sync(&self.lib, self.id, &self.remote, &self.vault, ALL, &|_| true).await.unwrap();
        let unreadable: i64 =
            self.read().unwrap().query_row("SELECT COUNT(*) FROM objects WHERE done = 3", [], |r| r.get(0)).unwrap();
        assert_eq!(unreadable, 0, "a pack was skipped");
        outcome
    }

    /// A sync that somebody pauses after some steps. `false` if it was done before.
    async fn pause_after(&self, steps: usize) -> bool {
        let seen = AtomicUsize::new(0);
        let go_on = |_| seen.fetch_add(1, Ordering::SeqCst) + 1 < steps;
        match sync(&self.lib, self.id, &self.remote, &self.vault, ALL, &go_on).await {
            Ok(_) => false,
            Err(Error::Stopped) => true,
            Err(e) => panic!("{e}"),
        }
    }

    fn write(&self, id: &str, paragraphs: &[&str]) {
        let base = self.note(id).unwrap().hash;
        self.save(id, doc(paragraphs), base.as_deref(), Some("2026-12-24")).unwrap();
    }

    /// All notes in the tree, each with the one it is in. After half of a sync one can be
    /// inside itself.
    fn places(&self) -> Vec<(String, String)> {
        let (mut out, mut seen) = (Vec::new(), HashSet::new());
        let mut stack = vec![ROOT.to_owned()];
        while let Some(parent) = stack.pop() {
            if seen.insert(parent.clone()) {
                for row in self.children(&parent).unwrap() {
                    out.push((row.id.clone(), parent.clone()));
                    stack.push(row.id);
                }
            }
        }
        out
    }

    /// Everything a user could see, in a form that two devices can compare.
    fn view(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        fn walk(lib: &Library, parent: &str, path: &str, depth: u32, out: &mut BTreeMap<String, String>) {
            assert!(depth < 60, "the tree has a loop");
            for (i, row) in lib.children(parent).unwrap().into_iter().enumerate() {
                let note = lib.note(&row.id).unwrap();
                let text = note.content.as_ref().map(plain).unwrap_or_default();
                let path = format!("{path}/{i}:{}", row.id);
                out.insert(path.clone(), format!("{} | {} | {}", note.title, note.meta, text));
                walk(lib, &row.id, &path, depth + 1, out);
            }
        }
        walk(&self.lib, ROOT, "", 0, &mut out);
        for trashed in self.trash().unwrap() {
            out.insert(format!("trash {}", trashed.id), trashed.title);
        }
        out
    }
}

impl Device {
    /// A sync that loses the connection after some steps. `false` if it was done before.
    async fn lose_after(&self, steps: usize) -> bool {
        let seen = AtomicUsize::new(0);
        let lose = |_| {
            self.remote.set_offline(seen.fetch_add(1, Ordering::SeqCst) + 1 >= steps);
            true
        };
        let ended = sync(&self.lib, self.id, &self.remote, &self.vault, ALL, &lose).await;
        self.remote.set_offline(false);
        match ended {
            Ok(_) => false,
            Err(Error::Remote(RemoteError::Offline(_))) => true,
            Err(e) => panic!("{e}"),
        }
    }

    /// Closes the app and starts it again.
    fn restart(self) -> Self {
        let Self { lib, remote, id, vault } = self;
        Self { lib: lib.reopen(), remote, id, vault }
    }
}

fn assert_same(one: &BTreeMap<String, String>, other: &BTreeMap<String, String>, what: &str) {
    let differ = |a: &BTreeMap<String, String>, b: &BTreeMap<String, String>| -> Vec<String> {
        a.iter().filter(|(k, v)| b.get(*k) != Some(v)).map(|(k, v)| format!("{k} = {v}")).collect()
    };
    assert!(
        one == other,
        "{what}\nonly in one: {:#?}\nonly in the other: {:#?}",
        differ(one, other),
        differ(other, one)
    );
}

/// Two devices with one synced library.
async fn pair() -> (Device, Device) {
    let remote = MemoryRemote::new();
    let a = Device::connect(library(), &remote, true).await;
    a.sync().await;
    let b = Device::connect(library(), &remote, false).await;
    b.sync().await;
    (a, b)
}

async fn settle<R: Remote + Clone>(devices: &[&Device<R>]) {
    for _ in 0..4 {
        for device in devices {
            device.sync().await;
        }
    }
    let view = devices[0].view();
    for device in &devices[1..] {
        assert_eq!(view, device.view());
    }
}

#[tokio::test]
async fn a_second_device_gets_everything() {
    let remote = MemoryRemote::new();
    let lib = library();
    let book = lib.add(ROOT, "Book");
    let one = lib.add_text(&book, "Chương một", &["Trời đã sáng."]);
    let file = lib.add_file("harbour.gif", b"GIF89a not really a picture").unwrap();
    lib.set_meta(&book, json!({"cover": file.hash, "status": "draft"}).as_object().unwrap()).unwrap();
    lib.keep(&one, "First").unwrap();
    let a = Device::connect(lib, &remote, true).await;
    a.sync().await;

    let b = Device::connect(library(), &remote, false).await;
    let outcome = b.sync().await;
    assert!(outcome.received >= 5 && outcome.recovered.is_empty(), "{outcome:?}");
    assert_eq!(a.view(), b.view());
    assert_eq!(b.text(&one), "Trời đã sáng.");
    assert_eq!(b.note(&one).unwrap().words, 3);
    assert_eq!(b.revisions(&one).unwrap()[0].label, "First");
    assert_eq!(b.search("troi da", &SearchOptions::default()).unwrap().len(), 1);
    assert_eq!(b.open_file(&file.hash).unwrap().read_all().unwrap(), b"GIF89a not really a picture");
    // Nothing goes back and forth once both are level.
    let before = remote.names().len();
    settle(&[&a, &b]).await;
    assert_eq!(remote.names().len(), before);
}

#[tokio::test]
async fn work_continues_on_the_other_device() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "One", &["Written on the laptop."]);
    a.sync().await;
    b.sync().await;
    b.write(&id, &["Written on the laptop.", "And on the desktop."]);
    b.sync().await;
    let outcome = a.sync().await;
    assert!(outcome.conflicts.is_empty());
    assert_eq!(a.text(&id), "Written on the laptop.\nAnd on the desktop.");
    assert_eq!(a.writing_days("2026-12-24", "2026-12-24").unwrap()[0].added, 4);
}

#[tokio::test]
async fn edits_made_apart_come_together() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "One", &["First.", "Second.", "Third."]);
    settle(&[&a, &b]).await;
    a.write(&id, &["First, from A.", "Second.", "Third."]);
    b.write(&id, &["First.", "Second.", "Third, from B."]);
    a.set_meta(&id, json!({"status": "done"}).as_object().unwrap()).unwrap();
    b.rename(&id, "Chapter One").unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(a.text(&id), "First, from A.\nSecond.\nThird, from B.");
    let note = a.note(&id).unwrap();
    assert_eq!((note.title.as_str(), &note.meta["status"]), ("Chapter One", &json!("done")));
    assert!(a.revisions(&id).unwrap().is_empty());
}

#[tokio::test]
async fn both_sides_already_sent_still_merges() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "One", &["First.", "Second."]);
    settle(&[&a, &b]).await;
    a.write(&id, &["First, from A.", "Second."]);
    b.write(&id, &["First.", "Second, from B."]);
    // Both send before either has received.
    let (sa, sb) = (session(&a), session(&b));
    sa.send(&mut Outcome::default()).await.unwrap();
    sb.send(&mut Outcome::default()).await.unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(a.text(&id), "First, from A.\nSecond, from B.");
}

/// Changes the same note on two devices and has both send it before either has
/// received. Something else in the same packs is of use for longer, so the old
/// versions stay on the remote.
async fn change_apart<R: Remote + Clone>(a: &Device<R>, b: &Device<R>, id: &str) {
    a.write(id, &["He walked to the harbour.", "It rained.", "The end."]);
    b.write(id, &["He ran to the harbour.", "It poured.", "The end."]);
    for (device, title) in [(a, "From one"), (b, "From the other")] {
        device.add_text(ROOT, title, &[&"Something that stays. ".repeat(20)]);
        session(device).send(&mut Outcome::default()).await.unwrap();
    }
}

const TOGETHER: &str = "He walked to the harbour.\nIt poured.\nThe end.";
const LATER: [&str; 3] = ["He walked slowly to the old harbour.", "It poured all night.", "The very end."];

fn session<R: Remote + Clone>(device: &Device<R>) -> Session<'_> {
    Session {
        lib: device.lib.lib.clone(),
        id: device.id,
        remote: &device.remote,
        vault: device.vault.clone(),
        report: &|_| true,
    }
}

#[tokio::test]
async fn a_clash_keeps_both_versions() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "One", &["He ran."]);
    settle(&[&a, &b]).await;
    a.write(&id, &["He walked."]);
    b.write(&id, &["He crawled."]);
    a.sync().await;
    let outcome = b.sync().await;
    assert_eq!(outcome.conflicts, std::slice::from_ref(&id));
    settle(&[&a, &b]).await;
    assert_eq!(a.text(&id), "He crawled.");
    for device in [&a, &b] {
        let versions = device.revisions(&id).unwrap();
        assert_eq!(versions.len(), 1, "{versions:?}");
        assert_eq!(plain(&device.revision(&versions[0].id).unwrap()), "He walked.");
    }
}

#[tokio::test]
async fn writing_beats_an_earlier_deletion() {
    let (a, b) = pair().await;
    let folder = a.add(ROOT, "Folder");
    let id = a.add_text(&folder, "One", &["Text."]);
    settle(&[&a, &b]).await;
    a.remove(&id, &folder).unwrap();
    b.write(&id, &["Text.", "More text."]);
    settle(&[&a, &b]).await;
    assert_eq!(a.titles(&folder), ["One"]);
    assert_eq!(a.text(&id), "Text.\nMore text.");

    // Deleted after the last edit, it stays deleted.
    b.write(&id, &["Again."]);
    a.remove(&id, &folder).unwrap();
    settle(&[&a, &b]).await;
    assert!(b.titles(&folder).is_empty());
    a.purge(&id).unwrap();
    settle(&[&a, &b]).await;
    assert!(b.trash().unwrap().is_empty());
    assert!(matches!(b.note(&id), Err(Error::NoSuchNote)));
}

#[tokio::test]
async fn a_folder_written_in_comes_back_with_what_is_inside() {
    let (a, b) = pair().await;
    let shelf = a.add(ROOT, "Shelf");
    let folder = a.add_text(&shelf, "Folder", &["Text."]);
    let inside = a.add(&folder, "Inside");
    a.add(&inside, "Deeper");
    a.add(&shelf, "Beside");
    settle(&[&a, &b]).await;
    a.remove(&shelf, ROOT).unwrap();
    b.write(&folder, &["Text.", "More text."]);
    settle(&[&a, &b]).await;
    assert_eq!(a.titles(ROOT), ["Folder"]);
    assert_eq!((a.titles(&folder), a.titles(&inside)), (vec!["Inside".to_owned()], vec!["Deeper".to_owned()]));
    assert_eq!(a.trash().unwrap()[0].inside, 1);
}

#[tokio::test]
async fn a_note_added_to_a_deleted_folder_is_recovered() {
    let (a, b) = pair().await;
    let folder = a.add(ROOT, "Folder");
    settle(&[&a, &b]).await;
    a.remove(&folder, ROOT).unwrap();
    b.add_text(&folder, "New chapter", &["Not lost."]);
    settle(&[&a, &b]).await;
    assert_eq!(a.titles(ROOT), ["New chapter"]);
    assert_eq!(a.trash().unwrap().len(), 1);
}

#[tokio::test]
async fn notes_moved_into_each_other_stay_reachable() {
    let (a, b) = pair().await;
    let (x, y) = (a.add(ROOT, "X"), a.add(ROOT, "Y"));
    settle(&[&a, &b]).await;
    a.move_note(&x, ROOT, &y, &Place::Last).unwrap();
    b.move_note(&y, ROOT, &x, &Place::Last).unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(a.view().len(), 2);
}

/// What the first device did reaches the second in several packs. Both moved a note into the
/// other's, and the first wrote a scene in a folder that the second has deleted.
async fn changed_apart() -> (Device, Device) {
    let (a, b) = pair().await;
    let (x, y, folder) = (a.add(ROOT, "X"), a.add(ROOT, "Y"), a.add(ROOT, "Folder"));
    settle(&[&a, &b]).await;
    a.move_note(&x, ROOT, &y, &Place::Last).unwrap();
    a.add_text(&folder, "Scene", &["Not lost."]);
    a.sync().await;
    for n in 0..6 {
        a.write(&y, &[&format!("Line {n}.")]);
        a.sync().await;
    }
    b.move_note(&y, ROOT, &x, &Place::Last).unwrap();
    b.remove(&folder, ROOT).unwrap();
    (a, b)
}

fn top(device: &Device) -> Vec<String> {
    let mut titles = device.titles(ROOT);
    titles.sort();
    titles
}

#[tokio::test]
async fn a_sync_that_ends_in_the_middle_leaves_no_note_without_a_place() {
    let (a, b) = changed_apart().await;
    assert!(b.lose_after(1).await);
    assert!(b.titles(ROOT).is_empty(), "nothing had to be put right yet");
    // It goes on by itself, and also after the app was closed.
    let b = b.restart();
    b.sync().await;
    assert_eq!(top(&b), ["Scene", "Y"]);
    settle(&[&a, &b]).await;
    assert_same(&a.view(), &b.view(), "after a lost connection");

    // Somebody who pauses it sees all notes meanwhile.
    let (a, b) = changed_apart().await;
    assert!(b.pause_after(1).await);
    assert_eq!(top(&b), ["Scene", "Y"]);
    settle(&[&a, &b]).await;
    assert_same(&a.view(), &b.view(), "after a pause");

    // Unless there is a lot to come. That can't be waited for.
    let (a, b) = changed_apart().await;
    let mut random = dice(7);
    let long: String = (0..60_000).map(|_| char::from(b'!' + random(90) as u8)).collect();
    a.add_text(ROOT, "Long", &[&long]);
    a.sync().await;
    assert!(b.pause_after(1).await);
    assert!(b.titles(ROOT).iter().all(|title| title != "Long"));
    b.sync().await;
    assert_eq!(top(&b), ["Long", "Scene", "Y"]);

    // Disconnected there, nothing more comes that could put it right.
    let (_, b) = changed_apart().await;
    assert!(b.lose_after(1).await);
    b.forget_remote(b.id).unwrap();
    assert_eq!(top(&b), ["Scene", "Y"]);
}

#[tokio::test]
async fn a_loop_left_by_an_older_version_is_cut() {
    let (a, b) = changed_apart().await;
    assert!(b.lose_after(1).await);
    b.maintain(|db| Ok(db.execute("DELETE FROM kv WHERE key LIKE 'unsettled:%'", [])?)).unwrap();
    // Nothing of the loop is in what arrives now, only a note below it.
    let y = &a.children(ROOT).unwrap()[0].id;
    a.add(&a.children(y).unwrap()[0].id, "Below");
    a.sync().await;
    assert_eq!(b.sync().await.recovered.len(), 1);
    settle(&[&a, &b]).await;
    assert_same(&a.view(), &b.view(), "after a loop from before");
    assert!(b.view().values().any(|note| note.starts_with("Below")));
}

#[tokio::test]
async fn protected_notes_stay_encrypted_on_the_way() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "Diary", &["Secret words."]);
    a.set_password("a long password").unwrap();
    a.protect(&id, true, false).unwrap();
    settle(&[&a]).await;
    b.sync().await;
    assert_eq!(b.protection().unwrap(), ProtectStatus::Locked);
    assert!(b.note(&id).unwrap().locked);
    b.unlock("a long password").unwrap();
    assert_eq!((b.note(&id).unwrap().title.as_str(), b.text(&id).as_str()), ("Diary", "Secret words."));
}

#[tokio::test]
async fn two_passwords_chosen_apart_both_keep_working() {
    let remote = MemoryRemote::new();
    let (la, lb) = (library(), library());
    let (na, nb) = (la.add_text(ROOT, "A", &["from A"]), lb.add_text(ROOT, "B", &["from B"]));
    for (lib, note, password) in [(&la, &na, "password of A"), (&lb, &nb, "password of B")] {
        lib.set_password(password).unwrap();
        lib.protect(note, true, false).unwrap();
    }
    let a = Device::connect(la, &remote, true).await;
    a.sync().await;
    let b = Device::connect(lb, &remote, false).await;
    for device in [&b, &a, &b, &a] {
        device.sync().await;
    }
    for device in [&a, &b] {
        device.lock().unwrap();
        device.unlock("password of A").unwrap();
        assert_eq!(device.text(&na), "from A");
        assert!(device.note(&nb).unwrap().locked);
        device.lock().unwrap();
        device.unlock("password of B").unwrap();
        assert_eq!(device.text(&nb), "from B");
    }
}

#[tokio::test]
async fn the_remote_learns_nothing() {
    let remote = MemoryRemote::new();
    let lib = library();
    let id = lib.add_text(ROOT, "Lighthouse", &["The keeper slept. ".repeat(50).as_str()]);
    let file = lib.add_file("plan.txt", b"MAPDATA MAPDATA MAPDATA").unwrap();
    lib.set_meta(&id, json!({"cover": file.hash}).as_object().unwrap()).unwrap();
    let a = Device::connect(lib, &remote, true).await;
    a.sync().await;
    for (name, body) in remote.names().iter().zip(remote.bodies()) {
        assert!(huangnotes_remote::valid_name(name), "{name}");
        assert!(!name.contains(&file.hash[..12]) && !name.contains(&id));
        for word in ["Lighthouse", "keeper", "MAPDATA", "plan.txt", PASSPHRASE] {
            assert!(!body.windows(word.len()).any(|w| w == word.as_bytes()), "{word} in {name}");
        }
    }
    let other = library();
    let wrong = attach(&other, &remote, "memory", &json!({}), "wrong passphrase", false).await;
    assert!(matches!(wrong, Err(Error::WrongPassphrase)));
    assert!(other.remotes().unwrap().is_empty());
}

#[tokio::test]
async fn small_packs_are_rolled_up() {
    let remote = MemoryRemote::new();
    let a = Device::connect(library(), &remote, true).await;
    a.sync().await;
    let b = Device::connect(library(), &remote, false).await;
    b.sync().await;
    let id = a.add_text(ROOT, "One", &["0"]);
    for i in 0..super::clear::PILE + 5 {
        a.write(&id, &[&format!("{i}")]);
        a.sync().await;
        if i == 10 {
            // From here on this device is offline and misses packs that are
            // gone by the time it returns.
            b.sync().await;
        }
    }
    let packs = remote.names().iter().filter(|n| n.contains("-p-")).count();
    assert!(packs < 10, "{packs} packs are left");
    b.add(ROOT, "Written offline");
    settle(&[&a, &b]).await;
    assert_eq!(b.text(&id), format!("{}", super::clear::PILE + 4));

    let c = Device::connect(library(), &remote, false).await;
    c.sync().await;
    assert_eq!(a.view(), c.view());
}

#[tokio::test]
async fn an_interrupted_sync_continues() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "One", &["Text."]);
    a.remote.set_offline(true);
    let failed = sync(&a.lib, a.id, &a.remote, &a.vault, ALL, &|_| true).await;
    assert!(matches!(failed, Err(Error::Remote(RemoteError::Offline(_)))));
    assert!(a.remotes().unwrap()[0].waiting > 0);
    a.remote.set_offline(false);
    a.sync().await;
    assert_eq!(a.remotes().unwrap()[0].waiting, 0);
    b.sync().await;
    assert_eq!(b.text(&id), "Text.");
}

/// A remote whose channel was deleted and made anew: old cursors don't count.
struct Recreated(MemoryRemote);

#[async_trait::async_trait]
impl Remote for Recreated {
    fn limits(&self) -> huangnotes_remote::Limits {
        self.0.limits()
    }
    async fn list(&self, _: Option<&str>) -> huangnotes_remote::Result<huangnotes_remote::Listing> {
        let listing = self.0.list(None).await?;
        Ok(huangnotes_remote::Listing { cursor: listing.cursor.map(|c| format!("new:{c}")), ..listing })
    }
    async fn put(&self, name: &str, body: Vec<u8>) -> huangnotes_remote::Result<RemoteObject> {
        self.0.put(name, body).await
    }
    async fn get(&self, object: &RemoteObject) -> huangnotes_remote::Result<Vec<u8>> {
        self.0.get(object).await
    }
    async fn delete(&self, objects: &[RemoteObject]) -> huangnotes_remote::Result<()> {
        self.0.delete(objects).await
    }
}

#[tokio::test]
async fn an_emptied_place_is_noticed_and_can_be_filled_again() {
    let (a, _) = pair().await;
    let id = a.add_text(ROOT, "One", &["Text."]);
    a.sync().await;
    let empty = Recreated(MemoryRemote::new());
    let failed = sync(&a.lib, a.id, &empty, &a.vault, ALL, &|_| true).await;
    assert!(matches!(failed, Err(Error::Invalid(_))), "{failed:?}");

    a.forget_remote(a.id).unwrap();
    let (again, vault) = attach(&a.lib, &empty, "memory", &json!({}), PASSPHRASE, true).await.unwrap();
    sync(&a.lib, again, &empty, &vault, ALL, &|_| true).await.unwrap();
    let c = Device::connect(library(), &empty.0, false).await;
    c.sync().await;
    assert_eq!(c.text(&id), "Text.");
}

#[tokio::test]
async fn large_files_travel_in_parts() {
    let remote = MemoryRemote::new();
    let lib = library();
    let bytes: Vec<u8> = (0..20_000_000u32).map(|i| (i / 7 % 251) as u8).collect();
    let file = lib.add_file("clip.mp4", &bytes).unwrap();
    let id = lib.add(ROOT, "One");
    lib.set_meta(&id, json!({"cover": file.hash}).as_object().unwrap()).unwrap();
    let a = Device::connect(lib, &remote, true).await;
    a.sync().await;
    let b = Device::connect(library(), &remote, false).await;
    let small = SyncOptions { fetch_up_to: 1000 };
    sync(&b.lib, b.id, &b.remote, &b.vault, small, &|_| true).await.unwrap();
    assert!(!b.file(&file.hash).unwrap().unwrap().here);
    assert!(fetch_file(&b.lib, b.id, &b.remote, &b.vault, &file.hash).await.unwrap());
    assert_eq!(b.open_file(&file.hash).unwrap().read_all().unwrap(), bytes);
}

#[tokio::test]
async fn a_font_travels_with_the_notes_that_use_it() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "Letter", &["Dear Mai,"]);
    let style = |name: &str, mark: &[u8]| {
        let path = a.dir.path().join(name);
        std::fs::write(&path, crate::fonts::tests::font(8, None, mark)).unwrap();
        let source = crate::FontSource { path, index: 0, weight: 400, italic: false };
        json!({ "name": name, "scale": 1, "files": a.add_font(name, &[source]).unwrap() })
    };
    let (hand, print, drawn) = (style("Hand", b"hand"), style("Print", b"print"), style("Drawn", b"drawn"));
    a.set_meta(&id, json!({ "look": { "face": hand } }).as_object().unwrap()).unwrap();
    a.set_setting("typeface", &print).unwrap();
    let sketch = json!({ "type": "sketch", "fonts": [drawn], "files": [drawn["files"][0]["file"]] });
    a.create(crate::NewNote {
        parent: ROOT.into(),
        kind: "sketch".into(),
        content: Some(sketch),
        ..Default::default()
    })
    .unwrap();
    // Tried once, but nothing is set in it.
    let tried = style("Tried", b"tried");
    a.sync().await;
    b.sync().await;

    let has = |face: &Value| b.file(face["files"][0]["file"].as_str().unwrap()).unwrap().is_some_and(|f| f.here);
    assert_eq!([&hand, &print, &drawn, &tried].map(has), [true, true, true, false]);
    assert_eq!(b.note(&id).unwrap().meta["look"]["face"], hand);
    assert_eq!(b.setting("typeface").unwrap(), Some(print));
    assert_eq!(b.fonts().unwrap().len(), 3);

    // The text of a protected note is locked on the disk, its font is not.
    b.set_password("a long password").unwrap();
    b.protect(&id, true, false).unwrap();
    b.lock().unwrap();
    assert!(b.note(&id).unwrap().locked);
    assert!(b.open_file(hand["files"][0]["file"].as_str().unwrap()).is_ok());
}

#[tokio::test]
async fn a_changed_passphrase_opens_the_same_library() {
    let (a, _) = pair().await;
    change_passphrase(&a.lib, &[&a.remote], PASSPHRASE, "a new passphrase").await.unwrap();
    let old = attach(&library(), &a.remote, "memory", &json!({}), PASSPHRASE, false).await;
    assert!(matches!(old, Err(Error::WrongPassphrase)));
    let c = library();
    attach(&c, &a.remote, "memory", &json!({}), "a new passphrase", false).await.unwrap();
}

#[tokio::test]
async fn a_broken_text_stops_nothing_else() {
    let (a, b) = pair().await;
    let [broken, fine] = ["Broken", "Fine"].map(|title| a.add_text(ROOT, title, &["One."]));
    settle(&[&a, &b]).await;
    a.write(&broken, &["From A."]);
    b.write(&broken, &["From B."]);
    b.write(&fine, &["One.", "Two."]);
    b.lib.maintain(|db| Ok(db.execute("UPDATE contents SET body = x'00' WHERE note_id = ?", [&broken])?)).unwrap();
    b.sync().await;
    a.sync().await;
    assert_eq!((a.text(&broken).as_str(), a.text(&fine).as_str()), ("From A.", "One.\nTwo."));
    a.write(&fine, &["Three."]);
    assert_eq!(a.sync().await.received, 0, "it isn't read again and again");
}

/// What an editor stores: every attribute, also those that say nothing.
fn spelt_out(content: &Value) -> Value {
    let mut content = content.clone();
    for block in content["content"].as_array_mut().unwrap() {
        block["attrs"]["textAlign"] = Value::Null;
    }
    content
}

#[tokio::test]
async fn an_imported_note_can_be_edited_on_two_devices() {
    let (a, b) = pair().await;
    let text = "# Dawn\n\nRain at night.\n\nThe old harbour.\n\nNobody came.\n";
    let id = a.import_file("a.md", text.as_bytes(), ROOT, false).unwrap().created.remove(0);
    a.sync().await;
    b.sync().await;
    for (device, from, to) in [(&a, "Rain", "Cold rain"), (&b, "Nobody", "Somebody")] {
        let note = device.note(&id).unwrap();
        let written = spelt_out(&note.content.unwrap()).to_string().replace(from, to);
        device.save(&id, serde_json::from_str(&written).unwrap(), note.hash.as_deref(), None).unwrap();
    }
    for device in [&a, &b, &a] {
        assert!(device.sync().await.conflicts.is_empty());
    }
    settle(&[&a, &b]).await;
    assert_eq!(a.text(&id), "Dawn\nCold rain at night.\nThe old harbour.\nSomebody came.");
    assert!(a.revisions(&id).unwrap().iter().all(|kept| kept.reason != "conflict"));
}

/// Numbers below `n` that look random but are the same in every run.
fn dice(seed: u64) -> impl FnMut(usize) -> usize {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    }
}

/// More of them on demand: SEEDS=1-50 cargo test any_mix
fn seeds(usual: &str) -> std::ops::RangeInclusive<u64> {
    let seeds = std::env::var("SEEDS").unwrap_or(usual.into());
    let (first, last) = seeds.split_once('-').expect("SEEDS=first-last");
    first.parse().unwrap()..=last.parse().unwrap()
}

#[tokio::test]
async fn any_mix_of_edits_converges() {
    edit_apart(3, seeds("1-6")).await;
}

#[tokio::test]
async fn any_mix_of_edits_on_two_devices_keeps_every_line_in_the_text() {
    edit_apart(2, seeds("1-6")).await;
}

/// Devices do random things, offline for random stretches, and half of their syncs end in
/// the middle. In the end all of them must show the same library, and no sentence may be lost.
async fn edit_apart(count: usize, seeds: std::ops::RangeInclusive<u64>) {
    for seed in seeds {
        let mut random = dice(seed);
        let remote = MemoryRemote::new();
        let mut devices = vec![Device::connect(library(), &remote, true).await];
        devices[0].sync().await;
        for _ in 1..count {
            devices.push(Device::connect(library(), &remote, false).await);
        }
        let mut written = Vec::new();
        for step in 0..160 {
            let device = &devices[random(count)];
            let notes = device.places();
            let pick = |random: &mut dyn FnMut(usize) -> usize| notes.get(random(notes.len().max(1))).cloned();
            match random(10) {
                0 | 1 => {
                    let parent = pick(&mut random).map_or(ROOT.to_owned(), |(id, _)| id);
                    let line = format!("line {seed}.{step}.");
                    device.add_text(&parent, &format!("n{step}"), &[&line]);
                    written.push(line);
                }
                2..=4 => {
                    // Nobody can write into a note whose text hasn't arrived yet.
                    if let Some((id, _)) = pick(&mut random)
                        && device.note(&id).unwrap().content.is_some()
                    {
                        let line = format!("line {seed}.{step}.");
                        let text = device.text(&id);
                        let mut lines: Vec<&str> = text.lines().collect();
                        lines.insert(random(lines.len() + 1), &line);
                        let base = device.note(&id).unwrap().hash;
                        let content = if random(2) == 0 { doc(&lines) } else { spelt_out(&doc(&lines)) };
                        device.save(&id, content, base.as_deref(), Some("2026-12-24")).unwrap();
                        written.push(line);
                    }
                }
                5 => {
                    if let (Some((id, from)), Some((to, _))) = (pick(&mut random), pick(&mut random)) {
                        let _ = device.move_note(&id, &from, &to, &Place::First);
                    }
                }
                6 => {
                    if let (Some((id, _)), Some((to, _))) = (pick(&mut random), pick(&mut random)) {
                        let _ = device.place(&id, &to, &Place::Last);
                    }
                }
                7 => {
                    if let Some((id, parent)) = pick(&mut random) {
                        device.remove(&id, &parent).unwrap();
                    }
                }
                8 => {
                    let steps = 1 + random(6);
                    if random(2) == 0 {
                        device.lose_after(steps).await
                    } else {
                        device.pause_after(steps).await
                    };
                }
                _ => {
                    device.sync().await;
                }
            }
        }
        let all: Vec<&Device> = devices.iter().collect();
        settle(&all).await;

        // Every line is in a note, if need be in the trash. Of three devices one may
        // not know what the others began with. Then a kept version has it.
        let all = |sql: &str| -> String {
            let db = devices[0].read().unwrap();
            let bodies =
                db.prepare(sql).unwrap().query_map([], |r| r.get::<_, Vec<u8>>(0)).unwrap().collect::<Vec<_>>();
            bodies.into_iter().map(|b| plain(&crate::content::decode(&b.unwrap()).unwrap()) + "\n").collect()
        };
        let (texts, kept) = (all("SELECT body FROM contents"), all("SELECT body FROM revisions WHERE deleted = 0"));
        for line in &written {
            assert_eq!(texts.matches(line.as_str()).count().max(1), 1, "seed {seed} has {line} twice");
            assert!(texts.contains(line) || count > 2 && kept.contains(line), "seed {seed} lost {line}");
        }

        // One that comes later changes nothing.
        let new = Device::connect(library(), &remote, false).await;
        assert!(new.sync().await.conflicts.is_empty(), "seed {seed}: the new device found a conflict");
        let view = devices[0].view();
        assert_same(&view, &new.view(), &format!("seed {seed}: a new device sees something else"));
        devices.push(new);
        settle(&devices.iter().collect::<Vec<_>>()).await;
        assert_same(&view, &devices[0].view(), &format!("seed {seed}: a new device changed something"));
    }
}
