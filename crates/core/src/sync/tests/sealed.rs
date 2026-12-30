//! Files of protected notes on several devices. None may keep one that anybody can read, and
//! each of them has to get it.
use std::collections::BTreeSet;

use super::clear::Carried;
use super::*;
use crate::FileInfo;
use crate::files::{misfits, must_be_sealed};

const PASSWORD: &str = "a long password";

impl<R: Remote + Clone> Device<R> {
    /// The file lies here as it is, for everyone to read.
    fn reads(&self, file: &FileInfo) -> bool {
        self.dir().join("files").join(&file.hash[..2]).join(&file.hash).exists()
    }

    fn has(&self, file: &FileInfo) -> bool {
        self.file(&file.hash).unwrap().is_some_and(|file| file.here)
    }

    fn opens(&self, file: &FileInfo) -> bool {
        self.open_file(&file.hash).is_ok_and(|mut open| open.read_all().unwrap().starts_with(b"GIF89a"))
    }

    /// The names of files in the place, without the numbers of their parts.
    fn stored(&self, names: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        let files = names.into_iter().filter(|name| matches!(self.vault.split(name).unwrap().0, "b" | "x"));
        files.map(|name| super::super::clear::base_of(&name).to_owned()).collect()
    }

    /// The same, as it should be: each file that a note shows once, in the right form.
    fn should_store(&self) -> BTreeSet<String> {
        let db = self.read().unwrap();
        let mut query = db.prepare("SELECT DISTINCT hash FROM file_uses").unwrap();
        let hashes: Vec<String> = query.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
        let sealed = |hash: &str| must_be_sealed(&db, hash).unwrap().unwrap();
        hashes.iter().map(|hash| super::super::clear::base(&self.vault, hash, sealed(hash))).collect()
    }
}

/// How many files lie in a place for everyone with the passphrase, and how many only for those
/// who know the password as well.
fn forms<R: Remote + Clone>(device: &Device<R>, names: Vec<String>) -> (usize, usize) {
    let all = device.stored(names);
    let sealed = all.iter().filter(|name| device.vault.split(name).unwrap().0 == "x").count();
    (all.len() - sealed, sealed)
}

/// Two devices with a note that shows a picture, which the first then protects. The other one
/// has never heard the password.
async fn diary() -> (Device, Device, String, FileInfo) {
    let (a, b) = pair().await;
    let lamp = a.picture("lamp");
    let id = a.add_text(ROOT, "Diary", &["Dear diary"]);
    a.show(&id, Some(&lamp));
    settle(&[&a, &b]).await;
    assert!(a.reads(&lamp) && b.reads(&lamp));
    a.set_password(PASSWORD).unwrap();
    a.protect(&id, true, false).unwrap();
    a.sync().await;
    b.sync().await;
    (a, b, id, lamp)
}

#[tokio::test]
async fn no_device_keeps_a_picture_that_anyone_can_read() {
    let (a, b, id, lamp) = diary().await;
    let c = Device::connect(library(), &a.remote, false).await;
    c.sync().await;
    for device in [&b, &c] {
        assert!(device.note(&id).unwrap().locked && device.has(&lamp) && !device.reads(&lamp));
    }
    // One that is added later is the same nowhere.
    let later = a.picture("later");
    a.show(&id, Some(&later));
    for device in [&a, &b, &c] {
        device.sync().await;
        assert!(device.has(&later) && !device.reads(&later));
    }
    for device in [&b, &c] {
        device.unlock(PASSWORD).unwrap();
        assert!(device.opens(&later) && device.opens(&lamp));
    }
}

#[tokio::test]
async fn a_copy_that_anyone_can_read_goes_even_where_nothing_is_fetched() {
    let (a, b) = pair().await;
    let (lamp, other) = (a.picture("lamp"), a.picture("other"));
    let id = a.add_text(ROOT, "Diary", &["Dear diary"]);
    a.show(&id, Some(&lamp));
    settle(&[&a, &b]).await;
    a.set_password(PASSWORD).unwrap();
    a.protect(&id, true, false).unwrap();
    a.show(&a.add(ROOT, "Open"), Some(&other));
    a.sync().await;
    // From now on this device gets each file when somebody opens it.
    let opened = SyncOptions { fetch_up_to: 0 };
    sync(&b.lib, b.id, &b.remote, &b.vault, opened, &|_| true).await.unwrap();
    assert!(b.has(&lamp) && !b.reads(&lamp) && !b.has(&other));
    b.unlock(PASSWORD).unwrap();
    assert!(b.opens(&lamp));
}

#[tokio::test]
async fn the_other_form_leaves_the_place() {
    // At once where files are stored for good, and after a day where a program carries them on.
    let folder = Carried::new();
    let a = Device::connect(library(), &folder, true).await;
    let lamp = a.picture("lamp");
    let id = a.add_text(ROOT, "Diary", &["Dear diary"]);
    a.show(&id, Some(&lamp));
    a.set_password(PASSWORD).unwrap();
    a.sync().await;
    let copy = folder.another();
    let b = Device::connect(library(), &copy, false).await;
    b.sync().await;
    let names = || folder.files().into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    // Packs come and go for other reasons.
    let files = || a.stored(names());
    let both = async || {
        for _ in 0..2 {
            a.sync().await;
            folder.carry_to(&copy);
            b.sync().await;
            copy.carry_to(&folder);
        }
    };
    for (on, one) in [(true, (0, 1)), (false, (1, 0))] {
        a.protect(&id, on, false).unwrap();
        both().await;
        assert_eq!((forms(&a, names()), b.has(&lamp), b.reads(&lamp)), ((1, 1), true, !on));
        let before = files();
        for device in [&a, &b] {
            device.wait(20);
        }
        both().await;
        assert_eq!(files(), before, "nothing goes back and forth");
        a.wait(5);
        both().await;
        assert_eq!((forms(&a, names()), b.has(&lamp)), (one, true));
    }

    let (a, b, id, lamp) = diary().await;
    assert_eq!(forms(&a, a.remote.names()), (0, 1));
    a.protect(&id, false, false).unwrap();
    a.sync().await;
    b.sync().await;
    assert!(forms(&a, a.remote.names()) == (1, 0) && b.reads(&lamp));
}

#[tokio::test]
async fn a_form_that_somebody_brings_back_is_left_alone() {
    // An older HuangNotes sends its picture again whenever it finds it gone.
    let (a, b) = pair().await;
    let lamp = a.picture("lamp");
    let id = a.add_text(ROOT, "Diary", &["Dear diary"]);
    a.show(&id, Some(&lamp));
    settle(&[&a, &b]).await;
    let plain = |(name, _): &(String, Vec<u8>)| a.vault.split(name).unwrap().0 == "b";
    let old = a.remote.names().into_iter().zip(a.remote.bodies()).find(plain).unwrap();
    a.set_password(PASSWORD).unwrap();
    a.protect(&id, true, false).unwrap();
    let mut brought = 0;
    for _ in 0..12 {
        for device in [&a, &b] {
            device.sync().await;
            device.wait(25);
            if !a.remote.names().contains(&old.0) {
                a.remote.put(&old.0, old.1.clone()).await.unwrap();
                brought += 1;
            }
        }
    }
    assert!((1..=2).contains(&brought), "once for each of the others, not {brought} times");
    assert_eq!(forms(&a, a.remote.names()), (1, 1));
}

#[tokio::test]
async fn a_device_without_the_password_hands_its_picture_on() {
    let (a, b) = pair().await;
    let id = a.add_text(ROOT, "Diary", &["Dear diary"]);
    a.set_password(PASSWORD).unwrap();
    settle(&[&a, &b]).await;
    let lamp = b.picture("lamp");
    b.show(&id, Some(&lamp));
    a.protect(&id, true, false).unwrap();
    a.sync().await;
    // It can't encrypt the picture, but nobody else has it.
    b.sync().await;
    assert!(b.reads(&lamp) && forms(&b, b.remote.names()) == (1, 0));
    a.sync().await;
    assert!(a.opens(&lamp) && !a.reads(&lamp));
    a.sync().await;
    b.sync().await;
    assert!(b.has(&lamp) && !b.reads(&lamp));
}

#[tokio::test]
async fn every_file_ends_in_the_right_form() {
    for seed in seeds("1-1") {
        let remote = MemoryRemote::new();
        protect_apart(seed, || remote.clone(), |_| false, || remote.names()).await;
        let folder = Carried::new();
        let names = || folder.files().into_iter().map(|(name, _)| name).collect();
        protect_apart(seed, || folder.another(), |dice| folder.carry(dice), names).await;
    }
}

/// Devices show pictures in notes, protect and lock those, and store what they did in any order.
async fn protect_apart<R: Remote + Clone>(
    seed: u64,
    another: impl Fn() -> R,
    carry: impl Fn(&mut dyn FnMut(usize) -> usize) -> bool,
    names: impl Fn() -> Vec<String>,
) {
    let mut random = dice(seed);
    let mut devices = vec![Device::connect(library(), &another(), true).await];
    devices[0].set_password(PASSWORD).unwrap();
    let notes: Vec<String> = (0..4).map(|n| devices[0].add_text(ROOT, &format!("n{n}"), &["Words."])).collect();
    devices[0].sync().await;
    while carry(&mut random) {}
    for _ in 0..2 {
        let device = Device::connect(library(), &another(), false).await;
        device.sync().await;
        devices.push(device);
    }
    for _ in 0..120 {
        let (device, note) = (&devices[random(3)], &notes[random(4)]);
        match random(15) {
            0 | 1 => {
                let picture = device.picture(&format!("picture {}", random(5)));
                device.show(note, Some(&picture));
            }
            2 => device.show(note, None),
            // Nothing happens without the password.
            3 | 4 => drop(device.protect(note, random(3) > 0, false)),
            5 => device.lock().unwrap(),
            6 => device.unlock(PASSWORD).unwrap(),
            // Without the password it can't tell what the version shows.
            7 if !device.note(note).unwrap().locked => device.keep(note, "kept").unwrap(),
            8 => device.wait([1, 3, 30][random(3)]),
            9..=11 => (0..random(20)).for_each(|_| _ = carry(&mut random)),
            12 => _ = device.pause_after(1 + random(8)).await,
            _ => drop(device.sync().await),
        }
    }
    // In the end all of them hear the password, or all but one.
    let without = random(6);
    for (n, device) in devices.iter().enumerate() {
        if n == without { device.lock().unwrap() } else { device.unlock(PASSWORD).unwrap() }
    }
    for round in 0..8 {
        for (n, device) in devices.iter().enumerate() {
            if round == 3 && n != without {
                // While it was locked, it had to count older covers as well, which the text might show.
                device.lib.write(|w| notes.iter().try_for_each(|note| w.derive_file_uses(note))).unwrap();
            }
            device.sync().await;
            // Where deletions aren't told, they are noticed after a week.
            device.wait(30);
        }
        while carry(&mut random) {}
    }
    let form = |device: &Device<R>, hash: &str| must_be_sealed(&device.read().unwrap(), hash).unwrap();
    let knows = devices.iter().enumerate().find(|(n, _)| *n != without).unwrap().1;
    for (n, device) in devices.iter().enumerate() {
        let mut odd = misfits(&device.read().unwrap()).unwrap();
        if n == without {
            // It counts them still.
            odd.retain(|file| form(device, &file.hash) == form(knows, &file.hash));
        }
        assert!(odd.is_empty(), "seed {seed}, device {n} of {without}: {odd:?}");
        // Nor does it fetch one that is readable for everyone.
        assert!(n == without || device.has_all_files(), "seed {seed}: a file is missing");
    }
    // What no note shows any more is gone after a month.
    for _ in 0..2 {
        for device in &devices {
            device.wait(24 * 31);
            device.sync().await;
        }
        while carry(&mut random) {}
    }
    let stored = knows.stored(names());
    for (n, device) in devices.iter().enumerate().filter(|(n, _)| *n != without) {
        assert!(stored.is_superset(&device.should_store()), "seed {seed}, device {n}");
        assert!(without < 3 || stored == device.should_store(), "seed {seed}, device {n}: {stored:?}");
    }
    let before = knows.stored(names());
    for device in &devices {
        device.sync().await;
    }
    assert_eq!(knows.stored(names()), before, "seed {seed}: something goes back and forth");
}
