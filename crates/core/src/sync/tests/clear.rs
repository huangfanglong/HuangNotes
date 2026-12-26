use std::sync::Arc;

use huangnotes_remote::{Limits, Listing};
use parking_lot::Mutex;

use super::*;
use crate::FileInfo;

/// A folder that another program carries between devices. Each device has its
/// own copy, and what others changed gets there late and in any order.
#[derive(Clone)]
struct Carried {
    all: Arc<Mutex<Folders>>,
    me: usize,
}

#[derive(Default)]
struct Folders {
    copies: Vec<BTreeMap<String, Vec<u8>>>,
    /// Folder, name and content, or `None` for a deletion.
    underway: Vec<(usize, String, Option<Vec<u8>>)>,
}

impl Carried {
    fn new() -> Self {
        Self { all: Arc::new(Mutex::new(Folders { copies: vec![BTreeMap::new()], ..Folders::default() })), me: 0 }
    }

    /// One more device, whose folder begins as a copy of the first.
    fn another(&self) -> Self {
        let mut all = self.all.lock();
        let copy = all.copies[0].clone();
        all.copies.push(copy);
        Self { all: self.all.clone(), me: all.copies.len() - 1 }
    }

    /// Something that is underway arrives.
    fn carry(&self, dice: &mut dyn FnMut(usize) -> usize) -> bool {
        let mut all = self.all.lock();
        if all.underway.is_empty() {
            return false;
        }
        let (to, name, _) = all.underway[dice(all.underway.len())].clone();
        // A file can't be deleted before it has arrived.
        let first = all.underway.iter().position(|(t, n, _)| *t == to && *n == name).unwrap();
        let (_, _, body) = all.underway.remove(first);
        match body {
            Some(body) => all.copies[to].insert(name, body),
            None => all.copies[to].remove(&name),
        };
        true
    }

    /// Everything that is underway to one device arrives.
    fn carry_to(&self, to: &Self) {
        let mut all = self.all.lock();
        let (here, rest) = std::mem::take(&mut all.underway).into_iter().partition(|(t, _, _)| *t == to.me);
        all.underway = rest;
        let here: Vec<(usize, String, Option<Vec<u8>>)> = here;
        for (_, name, body) in here {
            match body {
                Some(body) => all.copies[to.me].insert(name, body),
                None => all.copies[to.me].remove(&name),
            };
        }
    }

    fn change(&self, name: &str, body: Option<Vec<u8>>) {
        let mut all = self.all.lock();
        for to in (0..all.copies.len()).filter(|to| *to != self.me) {
            all.underway.push((to, name.to_owned(), body.clone()));
        }
        match body {
            Some(body) => all.copies[self.me].insert(name.to_owned(), body),
            None => all.copies[self.me].remove(name),
        };
    }

    fn files(&self) -> Vec<(String, Vec<u8>)> {
        self.all.lock().copies[self.me].clone().into_iter().collect()
    }
}

#[async_trait::async_trait]
impl Remote for Carried {
    fn limits(&self) -> Limits {
        Limits { max_object: 8 << 20, push_interval: 0, poll_interval: 1, settle: 3600 }
    }
    async fn list(&self, _: Option<&str>) -> huangnotes_remote::Result<Listing> {
        let object = |(name, body): (&String, &Vec<u8>)| RemoteObject {
            name: name.clone(),
            locator: name.clone(),
            size: body.len() as u64,
        };
        Ok(Listing { objects: self.all.lock().copies[self.me].iter().map(object).collect(), cursor: None })
    }
    async fn put(&self, name: &str, body: Vec<u8>) -> huangnotes_remote::Result<RemoteObject> {
        let size = body.len() as u64;
        self.change(name, Some(body));
        Ok(RemoteObject { name: name.into(), locator: name.into(), size })
    }
    async fn get(&self, object: &RemoteObject) -> huangnotes_remote::Result<Vec<u8>> {
        let found = self.all.lock().copies[self.me].get(&object.name).cloned();
        found.ok_or_else(|| RemoteError::Missing(object.name.clone()))
    }
    async fn delete(&self, objects: &[RemoteObject]) -> huangnotes_remote::Result<()> {
        for object in objects {
            if self.all.lock().copies[self.me].contains_key(&object.name) {
                self.change(&object.name, None);
            }
        }
        Ok(())
    }
    async fn carried(&self, objects: &[RemoteObject]) -> Option<Vec<bool>> {
        let all = self.all.lock();
        Some(objects.iter().map(|object| !all.underway.iter().any(|(_, name, _)| *name == object.name)).collect())
    }
}

impl<R: Remote + Clone> Device<R> {
    /// Lets time go by, as far as the clearing can tell.
    fn wait(&self, hours: i64) {
        let ms = hours * 3_600_000;
        self.lib
            .maintain(|db| {
                Ok(db.execute_batch(&format!(
                    "UPDATE objects SET at = at - {ms}, due = due - {ms}, spent = spent - {ms};
                     UPDATE files SET unused_since = unused_since - {ms};
                     UPDATE kv SET value = value - {ms} WHERE key LIKE 'strays:%';
                     UPDATE remotes SET listed_at = listed_at - {ms};"
                ))?)
            })
            .unwrap();
    }

    /// Whether every file that a note shows is on this device.
    fn has_all_files(&self) -> bool {
        let away: i64 = self
            .read()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM (SELECT DISTINCT hash FROM file_uses) u LEFT JOIN files f ON f.hash = u.hash WHERE f.here IS NOT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        away == 0
    }

    fn picture(&self, name: &str) -> FileInfo {
        self.add_file(&format!("{name}.gif"), format!("GIF89a {name}").as_bytes()).unwrap()
    }

    fn show(&self, note: &str, picture: Option<&FileInfo>) {
        let cover = picture.map_or(Value::Null, |p| p.hash.clone().into());
        self.set_meta(note, json!({ "cover": cover }).as_object().unwrap()).unwrap();
    }
}

/// All words on a remote, as someone with the key could read them, and the
/// number of files there.
fn on_remote(vault: &Vault, objects: impl IntoIterator<Item = (String, Vec<u8>)>) -> (String, usize) {
    let (mut words, mut files) = (String::new(), 0);
    for (name, body) in objects {
        match vault.split(&name).unwrap().0 {
            "p" | "s" => {
                for record in read_pack(vault, &name, &body).unwrap().records {
                    words.push_str(&records::words(&record));
                    words.push('\n');
                }
            }
            "b" | "x" => files += 1,
            _ => {}
        }
    }
    (words, files)
}

fn in_memory(device: &Device) -> (String, usize) {
    on_remote(&device.vault, device.remote.names().into_iter().zip(device.remote.bodies()))
}

#[tokio::test]
async fn a_note_deleted_for_good_leaves_the_remote() {
    let (a, b) = pair().await;
    let others: Vec<String> =
        (0..6).map(|i| a.add_text(ROOT, &format!("Other {i}"), &[&format!("kept {i}")])).collect();
    let id = a.add_text(ROOT, "Secret title", &["secret beginning"]);
    let picture = a.picture("harbour");
    a.show(&id, Some(&picture));
    a.sync().await;
    // Its earlier states lie in several packs, one of them as a kept version.
    a.keep(&id, "secret version").unwrap();
    a.write(&id, &["secret middle"]);
    a.sync().await;
    b.sync().await;
    b.write(&id, &["secret end"]);
    settle(&[&a, &b]).await;

    a.remove(&id, ROOT).unwrap();
    settle(&[&a, &b]).await;
    let (words, files) = in_memory(&a);
    assert!(words.contains("secret end") && files == 1, "what is in the trash can still be taken out");

    a.purge(&id).unwrap();
    a.sync().await;
    let (words, files) = in_memory(&a);
    assert!(!words.to_lowercase().contains("secret"), "{words}");
    assert_eq!(files, 0);
    for i in 0..others.len() {
        assert!(words.contains(&format!("kept {i}")));
    }
    // The others only learn of it. Nothing is written twice.
    let before = a.remote.names();
    b.sync().await;
    assert_eq!(b.remote.names(), before);
    settle(&[&a, &b]).await;
    let titles: String =
        b.read().unwrap().query_row("SELECT group_concat(title || meta) FROM notes", [], |r| r.get(0)).unwrap();
    assert!(!titles.contains("Secret"), "{titles}");

    let c = Device::connect(library(), &a.remote, false).await;
    c.sync().await;
    assert_eq!(a.view(), c.view());
}

/// A remote on which something happens while a pack is being stored.
#[derive(Clone)]
struct Meanwhile {
    remote: MemoryRemote,
    event: Arc<Mutex<Option<Happening>>>,
}

type Happening = Box<dyn FnOnce() + Send>;

#[async_trait::async_trait]
impl Remote for Meanwhile {
    fn limits(&self) -> Limits {
        self.remote.limits()
    }
    async fn list(&self, cursor: Option<&str>) -> huangnotes_remote::Result<Listing> {
        self.remote.list(cursor).await
    }
    async fn put(&self, name: &str, body: Vec<u8>) -> huangnotes_remote::Result<RemoteObject> {
        let event = self.event.lock().take();
        if let Some(event) = event {
            event();
        }
        self.remote.put(name, body).await
    }
    async fn get(&self, object: &RemoteObject) -> huangnotes_remote::Result<Vec<u8>> {
        self.remote.get(object).await
    }
    async fn delete(&self, objects: &[RemoteObject]) -> huangnotes_remote::Result<()> {
        self.remote.delete(objects).await
    }
}

#[tokio::test]
async fn a_note_deleted_while_its_pack_is_on_the_way_leaves_too() {
    let remote = Meanwhile { remote: MemoryRemote::new(), event: Arc::default() };
    let a = Device::connect(library(), &remote, true).await;
    let id = a.add_text(ROOT, "Secret title", &["secret words"]);
    a.add_text(ROOT, "Stays", &["kept"]);
    a.sync().await;
    a.write(&id, &["secret words", "more secret words"]);
    a.remove(&id, ROOT).unwrap();
    let (lib, note) = (a.lib.lib.clone(), id.clone());
    *remote.event.lock() = Some(Box::new(move || lib.purge(&note).unwrap()));
    a.sync().await;
    a.sync().await;
    let (words, _) = on_remote(&a.vault, remote.remote.names().into_iter().zip(remote.remote.bodies()));
    assert!(!words.to_lowercase().contains("secret") && words.contains("kept"), "{words}");
}

#[tokio::test]
async fn emptying_the_trash_clears_everything_in_it() {
    let (a, _) = pair().await;
    let folder = a.add(ROOT, "Gone folder");
    for i in 0..20 {
        let id = a.add_text(&folder, &format!("Gone {i}"), &[&"gone words ".repeat(20)]);
        a.show(&id, Some(&a.picture(&format!("gone {i}"))));
    }
    a.add_text(ROOT, "Stays", &["kept"]);
    a.sync().await;
    assert_eq!(in_memory(&a).1, 20);
    a.remove(&folder, ROOT).unwrap();
    a.sync().await;
    a.empty_trash().unwrap();
    a.sync().await;
    let (words, files) = in_memory(&a);
    assert!(!words.to_lowercase().contains("gone") && words.contains("kept"), "{words}");
    assert_eq!(files, 0);
}

#[tokio::test]
async fn a_file_that_is_shown_again_comes_back() {
    let (a, b) = pair().await;
    let (first, second) = (a.add(ROOT, "First"), a.add(ROOT, "Second"));
    let picture = a.picture("harbour");
    a.show(&first, Some(&picture));
    settle(&[&a, &b]).await;
    // One device shows it in another note while the other deletes the first.
    b.show(&second, Some(&picture));
    a.remove(&first, ROOT).unwrap();
    a.purge(&first).unwrap();
    a.sync().await;
    assert_eq!(in_memory(&a).1, 0);
    settle(&[&a, &b]).await;
    assert_eq!(in_memory(&a).1, 1);
    let c = Device::connect(library(), &a.remote, false).await;
    c.sync().await;
    assert!(c.has_all_files());

    // Taken out of a note and put back, as undo does.
    a.show(&second, None);
    a.sync().await;
    assert_eq!(in_memory(&a).1, 0);
    a.show(&second, Some(&picture));
    a.sync().await;
    assert_eq!(in_memory(&a).1, 1);
}

#[tokio::test]
async fn packs_that_are_mostly_out_of_date_are_written_anew() {
    let (a, b) = pair().await;
    let long = |i: usize, round: usize| format!("{i}.{round} {}", "a sentence that takes up some room. ".repeat(6));
    let ids: Vec<String> = (0..40).map(|i| a.add_text(ROOT, &format!("Note {i}"), &[&long(i, 0)])).collect();
    a.sync().await;
    let size = |d: &Device| d.remote.bodies().iter().map(Vec::len).sum::<usize>();
    let once = size(&a);
    settle(&[&a, &b]).await;
    for round in 1..12 {
        for (i, id) in ids.iter().enumerate() {
            let device = if (i + round) % 2 == 0 { &a } else { &b };
            device.write(id, &[&long(i, round)]);
        }
        b.sync().await;
        a.sync().await;
        b.sync().await;
    }
    settle(&[&a, &b]).await;
    assert!(size(&a) < once * 3, "{} bytes, at first {once}", size(&a));
    let c = Device::connect(library(), &a.remote, false).await;
    c.sync().await;
    assert_eq!(a.view(), c.view());
}

#[tokio::test]
async fn what_was_deleted_by_hand_is_sent_again() {
    let folder = Carried::new();
    let a = Device::connect(library(), &folder, true).await;
    let id = a.add_text(ROOT, "One", &["Text."]);
    a.show(&id, Some(&a.picture("harbour")));
    a.sync().await;
    let all: Vec<String> = folder.files().into_iter().map(|(name, _)| name).filter(|n| !n.contains("-key-")).collect();
    assert!(all.len() >= 2);
    for name in &all {
        folder.change(name, None);
    }
    a.sync().await;
    assert_eq!(on_remote(&a.vault, folder.files()).1, 1, "a picture is stored again at once");
    a.wait(30);
    a.sync().await;
    let b = Device::connect(library(), &folder.another(), false).await;
    b.sync().await;
    assert_eq!(a.view(), b.view());
    assert!(b.has_all_files());
}

#[tokio::test]
async fn a_library_of_the_first_format_is_brought_up_to_date() {
    let remote = MemoryRemote::new();
    let lib = library();
    for i in 0..30 {
        lib.add_text(ROOT, &format!("Note {i}"), &[&format!("text {i} ").repeat(20)]);
    }
    let a = Device::connect(lib, &remote, true).await;
    a.sync().await;
    let small = a.add_text(ROOT, "Small", &["one line"]);
    a.sync().await;
    // As the first format had it: only small packs were known by content.
    a.lib
        .maintain(|db| {
            Ok(db.execute_batch(
                "CREATE TABLE o (remote INTEGER NOT NULL, name TEXT NOT NULL, locator TEXT NOT NULL, size INTEGER NOT NULL,
                   done INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (remote, name)) WITHOUT ROWID;
                 INSERT INTO o SELECT remote, name, locator, size, done FROM objects;
                 CREATE TABLE p (remote INTEGER NOT NULL, pack TEXT NOT NULL, entity TEXT NOT NULL, key TEXT NOT NULL,
                   PRIMARY KEY (remote, pack, entity, key)) WITHOUT ROWID;
                 INSERT INTO p SELECT o.remote, o.name, i.entity, i.key FROM pack_items i JOIN objects o ON o.id = i.pack
                   WHERE o.size < 1024;
                 DROP TABLE pack_items; DROP TABLE objects; DROP TABLE underway;
                 ALTER TABLE o RENAME TO objects; ALTER TABLE p RENAME TO pack_items;
                 CREATE INDEX objects_todo ON objects(remote, name) WHERE done = 0;
                 ALTER TABLE files DROP COLUMN unused_since;
                 ALTER TABLE notes DROP COLUMN seen;
                 ALTER TABLE notes DROP COLUMN places;
                 ALTER TABLE remotes DROP COLUMN listed_at;
                 PRAGMA user_version = 1;",
            )?)
        })
        .unwrap();
    let Device { lib, remote, id, vault } = a;
    let a = Device { lib: lib.reopen(), remote, id, vault };

    // The same tables as in a new library.
    let tables = |lib: &Library| -> BTreeSet<String> {
        let db = lib.read().unwrap();
        let sql = "SELECT t.name || ' ' || c.name || ' ' || c.type || ' ' || c.pk || c.\"notnull\" FROM sqlite_schema t
                   JOIN pragma_table_info(t.name) c WHERE t.type = 'table'
                   UNION SELECT type || ' ' || name FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'";
        db.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(tables(&a.lib), tables(&library().lib));

    // The formats after it lacked less.
    let mut a = a;
    for lacked in [
        "ALTER TABLE notes DROP COLUMN places; DROP TABLE underway; PRAGMA user_version = 2;",
        "ALTER TABLE notes DROP COLUMN places; PRAGMA user_version = 3;",
    ] {
        a.lib.maintain(|db| Ok(db.execute_batch(lacked)?)).unwrap();
        let Device { lib, remote, id, vault } = a;
        a = Device { lib: lib.reopen(), remote, id, vault };
        assert_eq!(tables(&a.lib), tables(&library().lib));
    }

    // The large pack is read again to learn what is in it. Then it can be cleared.
    let waiting: i64 =
        a.read().unwrap().query_row("SELECT COUNT(*) FROM objects WHERE done = 0", [], |r| r.get(0)).unwrap();
    assert_eq!(waiting, 1);
    let view = a.view();
    a.sync().await;
    assert_eq!(a.view(), view);
    for row in a.children(ROOT).unwrap().iter().filter(|r| r.id != small) {
        a.remove(&row.id, ROOT).unwrap();
    }
    a.empty_trash().unwrap();
    a.sync().await;
    let (words, _) = in_memory(&a);
    assert!(!words.contains("text 7") && words.contains("one line"), "{words}");
}

#[tokio::test]
async fn tells_what_is_not_uploaded_yet() {
    let folder = Carried::new();
    let _other = folder.another();
    let a = Device::connect(library(), &folder, true).await;
    let look = async || underway(&a.lib, a.id, &a.remote).await.unwrap().unwrap();
    let mut random = dice(1);
    while folder.carry(&mut random) {}
    let id = a.add_text(ROOT, "One", &["Text."]);
    a.show(&id, Some(&a.picture("harbour")));
    a.sync().await;
    let before = look().await;
    assert_eq!(before.files, 2, "a pack and a picture");
    assert!(before.bytes > 0 && before.since.is_some());
    folder.carry(&mut random);
    let now = look().await;
    assert!(now.files == 1 && now.bytes < before.bytes);

    // What was deleted before it got away has nowhere to go any more.
    a.show(&id, None);
    a.sync().await;
    while folder.carry(&mut random) {}
    assert_eq!(look().await, Underway::default());

    // Elsewhere there is nothing to tell.
    let (other, _) = pair().await;
    assert_eq!(underway(&other.lib, other.id, &other.remote).await.unwrap(), None);
}

/// Moves a device to the other library in its place, as the user would.
async fn bring_together(device: &mut Device<Carried>) {
    let (header, vault) = open_other(&device.lib, &device.remote, PASSPHRASE).await.unwrap();
    device.lib.move_to(&header).unwrap();
    device.vault = vault;
}

fn beside<R>(device: &Device<R>) -> Option<bool> {
    device.lib.remotes().unwrap()[0].other.as_ref().map(|other| other.older)
}

fn libraries_in(folder: &Carried) -> BTreeSet<String> {
    folder.files().into_iter().map(|(name, _)| name.split('-').nth(1).unwrap().to_owned()).collect()
}

/// Two computers are set up one after the other, before the files of the first have
/// arrived on the second.
#[tokio::test]
async fn two_libraries_in_one_place_come_together() {
    let folder = Carried::new();
    let (at_a, at_b) = (folder.another(), folder.another());
    let a = Device::connect(library(), &at_a, true).await;
    let novel = a.add_text(ROOT, "Novel", &["It began."]);
    a.add_text(&novel, "Chapter one", &["She waited."]);
    a.sync().await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let mut b = Device::connect(library(), &at_b, true).await;
    let idea = b.add_text(ROOT, "Idea", &["A map."]);
    b.show(&idea, Some(&b.picture("map")));
    b.sync().await;
    assert_eq!((beside(&a), beside(&b)), (None, None));

    let mut random = dice(1);
    while folder.carry(&mut random) {}
    a.sync().await;
    b.sync().await;
    assert_eq!(b.titles(ROOT), ["Idea"], "they don't see each other's notes");
    assert_eq!((beside(&a), beside(&b)), (Some(false), Some(true)), "the later one is to move");
    assert_eq!(libraries_in(&folder).len(), 2);

    let wrong = open_other(&b.lib, &b.remote, "another passphrase").await;
    assert!(matches!(wrong, Err(Error::WrongPassphrase)));
    bring_together(&mut b).await;
    b.sync().await;
    assert_eq!(beside(&b), None);
    for _ in 0..3 {
        for device in [&b, &a] {
            device.sync().await;
            while folder.carry(&mut random) {}
        }
    }
    assert_eq!(a.view(), b.view());
    let titles: BTreeSet<String> = a.titles(ROOT).into_iter().collect();
    assert_eq!(titles, ["Idea", "Novel"].map(String::from).into());
    assert!(a.has_all_files());
    assert_eq!((beside(&a), beside(&b)), (None, None));
    assert_eq!(libraries_in(&folder).len(), 1, "nothing is left of the other");
    let c = Device::connect(library(), &folder.another(), false).await;
    c.sync().await;
    assert_eq!(a.view(), c.view());
}

#[tokio::test]
async fn others_can_follow_to_the_other_library() {
    // Whether the device that moves first knows of the third one.
    for known in [true, false] {
        let folder = Carried::new();
        let mut random = dice(2);
        let (at_a, at_b) = (folder.another(), folder.another());
        let a = Device::connect(library(), &at_a, true).await;
        a.add_text(ROOT, "One", &["From a."]);
        a.sync().await;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let mut b = Device::connect(library(), &at_b, true).await;
        b.add_text(ROOT, "Two", &["From b."]);
        b.sync().await;
        while folder.carry(&mut random) {}
        let mut c = {
            let (lib, remote) = (library(), folder.another());
            let there = libraries(&remote).await.unwrap();
            // It joins the later one, which it would have found alone.
            let (id, vault) = attach(&lib, &remote, "memory", &json!({}), PASSPHRASE, true).await.unwrap();
            lib.move_to(&there[1]).unwrap();
            let vault = Vault::from_key_text(&b.lib.vault_id().unwrap().unwrap(), &b.vault.key_text()).unwrap_or(vault);
            Device { lib, remote, id, vault }
        };
        c.add_text(ROOT, "Three", &["From c."]);
        c.sync().await;
        if known {
            while folder.carry(&mut random) {}
        }
        bring_together(&mut b).await;
        b.sync().await;
        while folder.carry(&mut random) {}
        assert_eq!(libraries_in(&folder).len(), 2, "what the third device has stored is still there");
        let gone = sync(&c.lib, c.id, &c.remote, &c.vault, ALL, &|_| {}).await;
        assert_eq!(gone.is_err(), !known, "{gone:?}");
        assert_eq!(beside(&c), Some(true));
        bring_together(&mut c).await;
        for _ in 0..3 {
            for device in [&c, &b, &a] {
                device.sync().await;
                while folder.carry(&mut random) {}
            }
        }
        let mut titles = a.titles(ROOT);
        titles.sort();
        assert_eq!(titles, ["One", "Three", "Two"]);
        assert_eq!((a.view(), b.view()), (c.view(), c.view()));
        assert_eq!(libraries_in(&folder).len(), 1);
    }
}

#[tokio::test]
async fn a_library_takes_its_other_places_along() {
    let folder = Carried::new();
    let a = Device::connect(library(), &folder, true).await;
    a.add_text(ROOT, "One", &["From a."]);
    a.sync().await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    // The other device stores its library in a second place as well.
    let second = MemoryRemote::new();
    let lib = library();
    lib.add_text(ROOT, "Two", &["From b."]);
    let (first_id, _) = attach(&lib, &folder, "memory", &json!({}), PASSPHRASE, true).await.unwrap();
    let (second_id, vault) = attach(&lib, &second, "memory", &json!({}), PASSPHRASE, true).await.unwrap();
    let mut b = Device { lib, remote: folder.clone(), id: first_id, vault };
    b.sync().await;
    sync(&b.lib, second_id, &second, &b.vault, ALL, &|_| {}).await.unwrap();
    bring_together(&mut b).await;
    b.sync().await;
    sync(&b.lib, second_id, &second, &b.vault, ALL, &|_| {}).await.unwrap();
    // A new device finds everything there with the passphrase.
    let c = Device::connect(library(), &second, false).await;
    c.sync().await;
    assert_eq!(b.view(), c.view());
    assert_eq!(c.titles(ROOT).len(), 2);
    assert!(second.names().iter().all(|name| name.contains(b.vault.id())), "{:?}", second.names());
}

#[tokio::test]
async fn files_nobody_knows_are_cleared_after_a_while() {
    let folder = Carried::new();
    let a = Device::connect(library(), &folder, true).await;
    a.sync().await;
    let stray = a.vault.name("b", "0123456789abcdef-00000-00001");
    folder.change(&stray, Some(b"left behind".to_vec()));
    a.sync().await;
    a.wait(24 * 20);
    a.sync().await;
    assert_eq!(on_remote(&a.vault, folder.files()).1, 1, "it may belong to something still underway");
    a.wait(24 * 20);
    a.sync().await;
    assert_eq!(on_remote(&a.vault, folder.files()).1, 0);
}

#[tokio::test]
async fn a_locked_device_knows_what_protected_notes_show() {
    let (a, b) = pair().await;
    let figure = |file: &FileInfo| {
        json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "Dear diary" }] },
            { "type": "figure", "attrs": { "file": file.hash, "media": "image" } }
        ]})
    };
    let (old, new) = (a.picture("old"), a.picture("new"));
    let id = a.add_text(ROOT, "Diary", &["Dear diary"]);
    let base = a.note(&id).unwrap().hash;
    a.save(&id, figure(&old), base.as_deref(), None).unwrap();
    a.set_password("a long password").unwrap();
    a.protect(&id, true, false).unwrap();
    a.sync().await;
    b.sync().await;
    assert!(b.note(&id).unwrap().locked);
    assert!(b.has_all_files());

    let base = a.note(&id).unwrap().hash;
    a.save(&id, figure(&new), base.as_deref(), None).unwrap();
    a.sync().await;
    b.sync().await;
    assert_eq!(in_memory(&a).1, 1, "only the new picture is shown now");
    b.sync().await;
    a.sync().await;
    assert_eq!(in_memory(&a).1, 1);
    assert!(b.file(&new.hash).unwrap().unwrap().here);

    // A device with an older version doesn't tell. Then nothing is deleted
    // until the note is unlocked.
    let other = b.add(ROOT, "Other");
    b.show(&other, Some(&b.picture("other")));
    b.sync().await;
    b.lib.write(|w| w.put_file_uses(&id, &["?".to_owned()])).unwrap();
    b.show(&other, None);
    b.sync().await;
    assert_eq!(in_memory(&b).1, 2);
    b.unlock("a long password").unwrap();
    b.sync().await;
    assert_eq!(in_memory(&b).1, 1);
    assert!(b.has_all_files());
}

#[tokio::test]
async fn what_the_deleting_device_never_saw_lives_on() {
    let (a, b) = pair().await;
    let folder = a.add(ROOT, "Part one");
    let [written, kept, restored] = ["Written", "Kept", "Restored"].map(|t| a.add_text(&folder, t, &["Known."]));
    a.set_meta(&written, json!({"status": "draft"}).as_object().unwrap()).unwrap();
    settle(&[&a, &b]).await;
    for id in [&kept, &restored, &written] {
        a.remove(id, &folder).unwrap();
    }
    settle(&[&a, &b]).await;

    // One device writes and takes something out of the trash while the other
    // deletes everything for good.
    b.write(&written, &["Known.", "New words."]);
    a.empty_trash().unwrap();
    b.restore(&restored).unwrap();
    a.sync().await;
    let outcome = b.sync().await;
    assert_eq!((outcome.rescued.len(), outcome.recovered.len()), (2, 0));
    settle(&[&a, &b]).await;
    let mut titles = a.titles(&folder);
    titles.sort();
    assert_eq!(titles, ["Restored", "Written"]);
    let row = a.children(&folder).unwrap().into_iter().find(|r| r.title == "Written").unwrap();
    assert_eq!(
        (a.text(&row.id).as_str(), &a.note(&row.id).unwrap().meta["status"]),
        ("Known.\nNew words.", &json!("draft"))
    );
    assert!(a.trash().unwrap().is_empty() && b.trash().unwrap().is_empty());
    let c = Device::connect(library(), &a.remote, false).await;
    c.sync().await;
    assert_eq!(a.view(), c.view());
}

#[tokio::test]
async fn a_new_device_leaves_the_text_as_it_is() {
    for writes_on in [true, false] {
        // The packs of the second one come first by name.
        let (a, b) = loop {
            let (a, b) = pair().await;
            if b.device() < a.device() {
                break (a, b);
            }
        };
        let id = a.add_text(ROOT, "One", &["He ran to the harbour.", "It rained.", "The end."]);
        a.keep(&id, "First draft").unwrap();
        settle(&[&a, &b]).await;
        change_apart(&a, &b, &id).await;
        settle(&[&a, &b]).await;
        assert_eq!(a.text(&id), super::TOGETHER);
        if writes_on {
            a.write(&id, &super::LATER);
            settle(&[&a, &b]).await;
        }
        // Where both were brought together is no longer of use and goes, but the
        // old versions stand beside something that is.
        a.wait(2);
        a.sync().await;
        let (words, _) = in_memory(&a);
        assert!(words.contains("It rained.") && words.contains("He ran") && words.contains(&a.text(&id)), "{words}");
        let (text, history) = (a.text(&id), a.revisions(&id).unwrap().len());

        let c = Device::connect(library(), &a.remote, false).await;
        assert!(c.sync().await.conflicts.is_empty(), "it was settled long ago");
        assert_eq!(c.text(&id), text);
        settle(&[&a, &b, &c]).await;
        assert_eq!((a.text(&id), a.revisions(&id).unwrap().len()), (text, history));
    }
}

/// Of a new device whose folder is still filling, others may have moved on.
#[tokio::test]
async fn a_device_that_first_gets_only_old_versions_gives_way() {
    for writes_on in [true, false] {
        let folder = Carried::new();
        let a = Device::connect(library(), &folder.another(), true).await;
        let id = a.add_text(ROOT, "One", &["He ran to the harbour.", "It rained.", "The end."]);
        a.keep(&id, "First draft").unwrap();
        a.sync().await;
        folder.carry_to(&folder);
        let b = Device::connect(library(), &folder.another(), false).await;
        let sync = async || {
            for _ in 0..3 {
                for device in [&a, &b] {
                    folder.carry_to(&device.remote);
                    device.sync().await;
                }
            }
        };
        sync().await;
        change_apart(&a, &b, &id).await;
        folder.carry_to(&folder);
        let late = folder.another();
        sync().await;
        assert_eq!(a.text(&id), TOGETHER);
        if writes_on {
            a.write(&id, &super::LATER);
            sync().await;
        }
        let text = a.text(&id);

        // It brings the old versions together itself, later than everything else.
        let c = Device::connect(library(), &late, false).await;
        c.sync().await;
        assert_eq!(c.text(&id), TOGETHER);
        for _ in 0..3 {
            sync().await;
            folder.carry_to(&c.remote);
            c.sync().await;
        }
        assert_eq!([a.text(&id), b.text(&id), c.text(&id)], [text.clone(), text.clone(), text]);
    }
}

const DAY: i64 = 86_400_000;

impl<R: Remote + Clone> Device<R> {
    /// The time of everything in the trash runs out on this device.
    fn run_out(&self) -> usize {
        self.clear_trash_at(now_ms() + 15 * DAY).unwrap() + self.clear_trash_at(now_ms() + 16 * DAY).unwrap()
    }

    /// The titles below a note, each with its depth.
    fn outline(&self, parent: &str) -> Vec<String> {
        let mut out = Vec::new();
        for row in self.children(parent).unwrap() {
            out.push(row.title.clone());
            out.extend(self.outline(&row.id).into_iter().map(|title| format!("  {title}")));
        }
        out
    }
}

#[tokio::test]
async fn what_was_taken_out_in_time_outlives_the_trash() {
    // The device that deletes it may learn of that before or after it tells.
    for told_first in [false, true] {
        let (a, b) = pair().await;
        let book = a.add(ROOT, "Book");
        a.add(ROOT, "Notes");
        for part in ["Part one", "Part two"] {
            let part = a.add(&book, part);
            for chapter in ["First", "Second", "Third"] {
                a.add_text(&part, chapter, &[&format!("{chapter} chapter.")]);
            }
        }
        let other = a.add_text(ROOT, "Other", &["Not needed."]);
        settle(&[&a, &b]).await;
        let outline = a.outline(ROOT);
        a.remove(&book, ROOT).unwrap();
        a.remove(&other, ROOT).unwrap();
        settle(&[&a, &b]).await;

        // Out of reach of each other, one takes the book out and the time runs
        // out on the other.
        b.restore(&book).unwrap();
        if told_first {
            b.sync().await;
        }
        assert_eq!(a.run_out(), 10);
        a.sync().await;
        assert_eq!(b.sync().await.rescued.len(), 9);
        settle(&[&a, &b]).await;
        assert_eq!(a.outline(ROOT), outline[..outline.len() - 1]);
        assert!(a.trash().unwrap().is_empty() && b.trash().unwrap().is_empty());
        let c = Device::connect(library(), &a.remote, false).await;
        c.sync().await;
        assert_eq!(a.view(), c.view());
    }

    // Known in time, it is simply not in the trash any more.
    let (a, b) = pair().await;
    let note = a.add(ROOT, "Note");
    a.remove(&note, ROOT).unwrap();
    settle(&[&a, &b]).await;
    b.restore(&note).unwrap();
    b.sync().await;
    a.sync().await;
    assert_eq!(a.run_out(), 0);
    assert!(!a.note(&note).unwrap().trashed);
}

#[tokio::test]
async fn a_moved_note_stays_when_its_old_folder_is_deleted_elsewhere() {
    // The time of the folder is up before the devices hear of each other, or after.
    for in_time in [true, false] {
        let (a, b) = pair().await;
        let (old, new) = (a.add(ROOT, "Old"), a.add(ROOT, "New"));
        // It has been there before, which the deleting device knows.
        let part = a.add(&new, "Part");
        a.move_note(&part, &new, &old, &Place::Last).unwrap();
        a.add_text(&part, "Chapter", &["Needed."]);
        let single = a.add_text(&old, "Single", &["Needed too."]);
        a.add_text(&old, "Draft", &["Not needed."]);
        // Also in another folder for a while. Here the deleting device knows that
        // it no longer is.
        let gone = a.add(&old, "Gone");
        a.place(&gone, &new, &Place::Last).unwrap();
        settle(&[&a, &b]).await;
        a.remove(&gone, &new).unwrap();
        for note in [&part, &single] {
            b.move_note(note, &old, &new, &Place::Last).unwrap();
        }
        // One is thrown away by itself, the rest with the folder.
        a.remove(&single, &old).unwrap();
        a.remove(&old, ROOT).unwrap();
        let here = ["New", "  Part", "    Chapter", "  Single"];
        if in_time {
            // Neither of them ever shows it in the trash once it has heard. The tree
            // has to be told where it is again.
            a.sync().await;
            let mut news = b.lib.subscribe();
            b.sync().await;
            assert_eq!(b.outline(ROOT), here);
            let told: Vec<String> = std::iter::from_fn(|| news.try_recv().ok()).flat_map(|c| c.parents).collect();
            assert!(told.contains(&new) && told.contains(&part), "{told:?}");
            a.sync().await;
            assert_eq!(a.outline(ROOT), here);
            assert_eq!(
                a.trash().unwrap().iter().map(|t| (t.title.as_str(), t.inside)).collect::<Vec<_>>(),
                [("Old", 2)]
            );
        }
        assert_eq!(a.run_out(), if in_time { 3 } else { 6 });
        settle(&[&a, &b]).await;
        assert_eq!(b.outline(ROOT), here);
        assert!(b.trash().unwrap().is_empty());
    }
}

/// Another device first tells that it threw a folder away, and only later that the
/// time was up.
#[tokio::test]
async fn a_moved_note_outlives_what_is_heard_step_by_step() {
    let (a, b) = pair().await;
    let old = a.add(ROOT, "Old");
    let note = a.add_text(&old, "Note", &["Needed."]);
    settle(&[&a, &b]).await;
    b.move_note(&note, &old, ROOT, &Place::Last).unwrap();
    a.remove(&old, ROOT).unwrap();
    session(&a).send(&mut Outcome::default()).await.unwrap();
    assert_eq!(a.run_out(), 2);
    session(&b).receive(&mut Outcome::default()).await.unwrap();
    assert_eq!(b.titles(ROOT), ["Note"]);
    session(&a).send(&mut Outcome::default()).await.unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(a.titles(ROOT), ["Note"]);
}

/// A folder comes back on one device while what went along hasn't been heard of
/// everywhere.
#[tokio::test]
async fn what_went_along_comes_back_with_its_folder() {
    let (a, b) = pair().await;
    let (one, two) = (a.add(ROOT, "One"), a.add(ROOT, "Two"));
    let shared = a.add_text(&one, "Shared", &["In both."]);
    a.place(&shared, &two, &Place::Last).unwrap();
    settle(&[&a, &b]).await;
    // It goes with the second folder, while another device takes out the first.
    a.remove(&one, ROOT).unwrap();
    settle(&[&a, &b]).await;
    a.remove(&two, ROOT).unwrap();
    b.restore(&one).unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(a.outline(ROOT), ["One", "  Shared"]);
}

/// The folder that a note was put in was in the trash itself for a while.
#[tokio::test]
async fn a_note_comes_back_with_the_folder_it_was_put_in() {
    let (a, b) = pair().await;
    let (one, two) = (a.add(ROOT, "One"), a.add(ROOT, "Two"));
    let note = a.add_text(&one, "Note", &["Needed."]);
    settle(&[&a, &b]).await;
    b.place(&note, &two, &Place::Last).unwrap();
    a.remove(&note, &one).unwrap();
    a.remove(&two, ROOT).unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(a.outline(ROOT), ["One"]);
    a.restore(&two).unwrap();
    settle(&[&a, &b]).await;
    assert_eq!(b.outline(ROOT), ["One", "Two", "  Note"]);
}

#[tokio::test]
async fn sorting_a_folder_brings_nothing_back() {
    for in_time in [true, false] {
        let (a, b) = pair().await;
        let [_, two, _] = ["One", "Two", "Three"].map(|title| a.add(ROOT, title));
        settle(&[&a, &b]).await;
        a.remove(&two, ROOT).unwrap();
        b.move_note(&two, ROOT, ROOT, &Place::First).unwrap();
        if in_time {
            settle(&[&a, &b]).await;
        }
        assert_eq!(a.run_out(), 1);
        settle(&[&a, &b]).await;
        assert_eq!(b.titles(ROOT), ["One", "Three"]);
    }
}

#[tokio::test]
async fn words_in_a_locked_note_wait_for_the_password() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "Diary", &["Known."]);
    a.set_password("a long password").unwrap();
    a.protect(&id, true, false).unwrap();
    a.sync().await;
    b.sync().await;
    b.unlock("a long password").unwrap();
    b.write(&id, &["Known.", "New words."]);
    b.lock().unwrap();
    a.remove(&id, ROOT).unwrap();
    a.purge(&id).unwrap();
    a.sync().await;
    let stopped = sync(&b.lib, b.id, &b.remote, &b.vault, ALL, &|_| {}).await;
    assert!(matches!(&stopped, Err(Error::Invalid(why)) if why.contains("Unlock")), "{stopped:?}");
    b.unlock("a long password").unwrap();
    assert_eq!(b.sync().await.rescued.len(), 1);
    a.sync().await;
    let row = &a.children(ROOT).unwrap()[0];
    assert!(row.protected);
    assert_eq!(a.text(&row.id), "Known.\nNew words.");
}

#[tokio::test]
async fn a_note_in_a_folder_deleted_for_good_keeps_a_place() {
    let (a, b) = pair().await;
    let folder = a.add(ROOT, "Folder");
    settle(&[&a, &b]).await;
    b.add_text(&folder, "New chapter", &["Not lost."]);
    a.remove(&folder, ROOT).unwrap();
    a.purge(&folder).unwrap();
    a.sync().await;
    b.sync().await;
    assert_eq!(b.titles(ROOT), ["New chapter"]);
    settle(&[&a, &b]).await;
    assert_eq!(a.titles(ROOT), ["New chapter"]);
}

#[tokio::test]
async fn clearing_never_loses_anything_that_is_carried_in_any_order() {
    for seed in seeds("1-2") {
        let folder = Carried::new();
        mix(seed, || folder.another(), |dice| folder.carry(dice), || folder.files()).await;
    }
}

#[tokio::test]
async fn clearing_never_loses_anything_where_deletions_are_not_listed() {
    for seed in seeds("1-2") {
        let remote = MemoryRemote::new();
        mix(seed, || remote.clone(), |_| false, || remote.names().into_iter().zip(remote.bodies()).collect()).await;
    }
}

/// Devices write, delete for good and clear. In the end all of them must agree,
/// and a new device must find everything on the remote.
async fn mix<R: Remote + Clone>(
    seed: u64,
    another: impl Fn() -> R,
    carry: impl Fn(&mut dyn FnMut(usize) -> usize) -> bool,
    files: impl Fn() -> Vec<(String, Vec<u8>)>,
) {
    let mut random = dice(seed);
    let mut devices = vec![Device::connect(library(), &another(), true).await];
    devices[0].sync().await;
    while carry(&mut random) {}
    for _ in 0..2 {
        devices.push(Device::connect(library(), &another(), false).await);
    }
    for step in 0..260 {
        let device = &devices[random(3)];
        let notes: Vec<String> = {
            let mut out = Vec::new();
            let mut stack = vec![ROOT.to_owned()];
            while let Some(parent) = stack.pop() {
                for row in device.children(&parent).unwrap() {
                    // Its text may still be underway.
                    if device.note(&row.id).unwrap().content.is_some() {
                        out.push(row.id.clone());
                    }
                    stack.push(row.id);
                }
            }
            out
        };
        let pick = |random: &mut dyn FnMut(usize) -> usize| notes.get(random(notes.len().max(1))).cloned();
        match random(15) {
            0 | 1 => {
                let parent = pick(&mut random).unwrap_or(ROOT.to_owned());
                let parent = if random(2) == 0 { parent } else { ROOT.to_owned() };
                device.add_text(&parent, &format!("n{step}"), &[&format!("line {seed}.{step}. ").repeat(12)]);
            }
            2 | 3 => {
                if let Some(id) = pick(&mut random) {
                    let text = device.text(&id);
                    let line = format!("line {seed}.{step}.");
                    let mut lines: Vec<&str> = text.lines().collect();
                    lines.insert(random(lines.len() + 1), &line);
                    device.write(&id, &lines);
                }
            }
            4 => {
                if let Some(id) = pick(&mut random) {
                    // Few names, so that devices come to add the same picture.
                    let picture = device.picture(&format!("picture {}", random(9)));
                    device.show(&id, Some(&picture));
                }
            }
            5 => {
                if let Some(id) = pick(&mut random) {
                    device.show(&id, None);
                    device.keep(&id, &format!("kept {step}")).unwrap();
                }
            }
            6 => {
                if let Some(id) = pick(&mut random) {
                    let parent = device.note(&id).unwrap().places[0].last().map_or(ROOT.to_owned(), |c| c.id.clone());
                    if device.remove(&id, &parent).unwrap().trashed && random(2) == 0 {
                        device.purge(&id).unwrap();
                    }
                }
            }
            7 => device.wait([1, 3, 30][random(3)]),
            11 => {
                let trash = device.trash().unwrap();
                match trash.get(random(trash.len() * 2 + 1)) {
                    Some(note) => device.restore(&note.id).unwrap(),
                    None if random(3) == 0 => _ = device.run_out(),
                    None => {}
                }
            }
            8..=10 => {
                for _ in 0..random(30) {
                    carry(&mut random);
                }
            }
            _ => {
                device.sync().await;
            }
        }
    }
    // One device takes something out of the trash, or out of a folder that another
    // one throws away, just before the time runs out on the others.
    let keeper = random(3);
    let (keeps, throws) = (&devices[keeper], &devices[(keeper + 1) % 3]);
    let known = |device: &Device<R>, id: &str| device.note(id).is_ok_and(|n| n.content.is_some());
    let mut kept = None;
    let trash = keeps.trash().unwrap();
    if random(2) == 0
        && let Some(note) = trash.iter().find(|n| known(keeps, &n.id))
    {
        keeps.restore(&note.id).unwrap();
        kept = Some(note.title.clone());
    }
    'moved: for folder in keeps.children(ROOT).unwrap() {
        for note in keeps.children(&folder.id).unwrap() {
            let there = throws.children(ROOT).unwrap().iter().any(|row| row.id == folder.id)
                && throws.children(&folder.id).unwrap().iter().any(|row| row.id == note.id);
            if there && kept.is_none() && known(keeps, &note.id) && known(throws, &note.id) {
                throws.remove(&folder.id, ROOT).unwrap();
                keeps.move_note(&note.id, &folder.id, ROOT, &Place::Last).unwrap();
                kept = Some(note.title);
                break 'moved;
            }
        }
    }
    if random(3) > 0 {
        for device in devices.iter().filter(|device| device.lib.device() != keeps.lib.device()) {
            device.run_out();
        }
    }
    for _ in 0..12 {
        for device in &devices {
            device.sync().await;
            device.wait(13);
        }
        while carry(&mut random) {}
    }
    let view = devices[0].view();
    if let Some(title) = kept {
        let there = view.values().any(|v| v.starts_with(&format!("{title} |")));
        assert!(there, "seed {seed}: {title} was taken out or moved in time");
    }
    for device in &devices {
        assert_same(&view, &device.view(), &format!("seed {seed}: the devices differ"));
        assert!(device.has_all_files(), "seed {seed}: a file is missing");
    }
    // From the remote alone.
    let new = Device::connect(library(), &another(), false).await;
    new.sync().await;
    assert_same(&view, &new.view(), &format!("seed {seed}: something is missing on the remote"));
    assert!(new.has_all_files(), "seed {seed}: a file is missing on the remote");

    // And in the end nothing else lies there: each thing once, no file that isn't
    // shown. One that got there after its last use is left alone for a month.
    for _ in 0..2 {
        for device in &devices {
            device.wait(24 * 31);
            device.sync().await;
        }
        while carry(&mut random) {}
    }
    assert_same(&view, &devices[0].view(), &format!("seed {seed}: something changed later"));
    let count = |sql: &str| devices[0].read().unwrap().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    let shown = count("SELECT COUNT(*) FROM files f WHERE EXISTS(SELECT 1 FROM file_uses u WHERE u.hash = f.hash)");
    let (words, files) = on_remote(&new.vault, files());
    assert_eq!(files as i64, shown, "seed {seed}");
    let purged = "SELECT COUNT(*) FROM notes WHERE purged = 1 AND (title <> '' OR meta <> '{}')";
    assert_eq!(count(purged), 0);
    let live = count("SELECT COALESCE(SUM(bytes_live), 0) FROM objects WHERE done = 1");
    let all = count("SELECT COALESCE(SUM(bytes), 0) FROM objects WHERE done = 1");
    assert!(all < live * 2 + 8000, "seed {seed}: {all} bytes in packs, {live} of use, {} of text", words.len());
}
