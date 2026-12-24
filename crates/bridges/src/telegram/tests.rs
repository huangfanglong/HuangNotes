mod server;
mod world;

use std::sync::Arc;
use std::time::Duration;

use huangnotes_remote::{Remote, RemoteError, RemoteObject};
use parking_lot::Mutex;
use tokio::time::{Instant, advance};

use super::session::{Centre, Session};
use super::{SignIn, TelegramClient, TelegramConfig, TelegramRemote};
use world::{PHONE, Pretend, Trouble};

const HASH: &str = "0123456789abcdef0123456789abcdef";

fn config() -> TelegramConfig {
    TelegramConfig { api_id: 12345, api_hash: HASH.into() }
}

fn client(telegram: &Pretend, session: Session) -> TelegramClient {
    let session = Arc::new(Mutex::new(session));
    TelegramClient::with_wire(config(), session, Box::new(telegram.clone()))
}

/// A device on which the account is signed in.
fn device(telegram: &Pretend) -> TelegramClient {
    telegram.with(|world| world.signed_in.insert(world.home));
    let home = telegram.with(|world| world.home);
    client(telegram, Session { home, user: Some("Ann Li".into()), ..Session::new() })
}

async fn storage() -> (Pretend, TelegramClient, TelegramRemote) {
    let telegram = Pretend::new();
    let client = device(&telegram);
    let remote = client.remote().await.unwrap();
    telegram.with(|world| world.log.clear());
    (telegram, client, remote)
}

fn done() -> SignIn {
    SignIn::Done { name: "Ann Li".into() }
}

fn sample(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i * 7 % 251) as u8).collect()
}

fn names(objects: &[RemoteObject]) -> Vec<&str> {
    objects.iter().map(|object| object.name.as_str()).collect()
}

// Signing in.

#[tokio::test]
async fn signs_in_with_a_code() {
    let telegram = Pretend::new();
    let client = client(&telegram, Session::new());
    assert_eq!(client.account().await.unwrap(), None);
    assert!(client.submit_code("12345").await.unwrap_err().to_string().contains("code first"));

    client.request_code(&format!(" {PHONE} ")).await.unwrap();
    let error = client.submit_code("54321").await.unwrap_err();
    assert!(error.to_string().contains("isn't right"), "{error}");
    assert_eq!(client.submit_code(" 12 3-45").await.unwrap(), done());
    assert_eq!(client.account().await.unwrap().as_deref(), Some("Ann Li"));

    let restored = Session::from_bytes(&client.session()).unwrap();
    assert_eq!((restored.home, restored.user.as_deref()), (5, Some("Ann Li")));
}

#[tokio::test]
async fn signs_in_with_a_code_sent_by_mail() {
    let telegram = Pretend::new();
    telegram.with(|world| world.by_mail = true);
    let client = client(&telegram, Session::new());
    client.request_code(PHONE).await.unwrap();
    assert_eq!(client.submit_code("12345").await.unwrap(), done());
}

#[tokio::test]
async fn asks_for_the_password_of_two_step_verification() {
    let telegram = Pretend::new();
    telegram.with(|world| (world.has_password, world.password_is_wrong) = (true, true));
    let client = client(&telegram, Session::new());
    client.request_code(PHONE).await.unwrap();
    let step = client.submit_code("12345").await.unwrap();
    assert_eq!(step, SignIn::Password { hint: Some("the usual".into()) });
    let error = client.submit_password("wr0ng-guess").await.unwrap_err();
    assert!(error.to_string().contains("two-step"), "{error}");
    assert!(!format!("{error:?} {client:?}").contains("wr0ng-guess"));
    telegram.with(|world| world.password_is_wrong = false);
    assert_eq!(client.submit_password("right").await.unwrap(), done());
}

#[tokio::test]
async fn never_opens_an_account() {
    let telegram = Pretend::new();
    telegram.with(|world| world.registered = false);
    let client = client(&telegram, Session::new());
    client.request_code(PHONE).await.unwrap();
    let error = client.submit_code("12345").await.unwrap_err();
    assert!(error.to_string().contains("no Telegram account"), "{error}");
    assert_eq!(client.account().await.unwrap(), None);
    assert_eq!(telegram.count("auth.signUp"), 0);
}

#[tokio::test(start_paused = true)]
async fn signs_in_with_a_qr_code() {
    for has_password in [false, true] {
        let telegram = Pretend::new();
        telegram.with(|world| world.has_password = has_password);
        let client = client(&telegram, Session::new());
        assert_eq!(client.qr_poll().await.unwrap(), None);
        let (url, expires) = client.qr_url().await.unwrap();
        assert_eq!(url, "tg://login?token=--__Ag");
        assert_eq!(expires, 1_700_000_030);

        for _ in 0..50 {
            assert_eq!(client.qr_poll().await.unwrap(), None);
        }
        assert_eq!(telegram.count("auth.exportLoginToken"), 1);
        telegram.with(|world| world.scanned = true);
        advance(Duration::from_secs(3)).await;
        let step = client.qr_poll().await.unwrap().unwrap();
        if has_password {
            assert_eq!(step, SignIn::Password { hint: Some("the usual".into()) });
            assert_eq!(client.submit_password("right").await.unwrap(), done());
        } else {
            assert_eq!(step, done());
        }
        assert_eq!(client.0.session.lock().home, 5);
    }
}

#[tokio::test]
async fn a_scan_at_the_last_moment_counts() {
    let telegram = Pretend::new();
    let client = client(&telegram, Session::new());
    let shown = client.qr_url().await.unwrap();
    telegram.with(|world| world.scanned = true);
    for _ in 0..3 {
        assert_eq!(client.qr_url().await.unwrap(), shown);
    }
    assert_eq!(client.qr_poll().await.unwrap(), Some(done()));
    assert_eq!(client.qr_poll().await.unwrap(), None);
    assert_eq!(client.account().await.unwrap().as_deref(), Some("Ann Li"));
}

#[tokio::test]
async fn notices_that_the_sign_in_ended() {
    let telegram = Pretend::new();
    let client = device(&telegram);
    telegram.trouble("users.getUsers", Trouble::Break(false));
    assert_eq!(client.account().await.unwrap().as_deref(), Some("Ann Li"));
    let old = client.session();

    telegram.with(|world| world.signed_in.clear());
    assert_eq!(client.account().await.unwrap(), None);
    assert!(matches!(client.remote().await, Err(RemoteError::SignedOut(_))));
    client.sign_out().await.unwrap();
    assert!(old != client.session() && client.0.session.lock().user.is_none());
}

#[tokio::test]
async fn signs_out() {
    let telegram = Pretend::new();
    let client = device(&telegram);
    telegram.trouble("auth.logOut", Trouble::Break(false));
    assert!(matches!(client.sign_out().await, Err(RemoteError::Offline(_))));
    assert!(client.0.session.lock().user.is_some());
    client.sign_out().await.unwrap();
    assert_eq!(client.account().await.unwrap(), None);
    assert!(telegram.with(|world| world.signed_in.is_empty()));
}

#[tokio::test]
async fn checks_what_it_is_given() {
    for (api_id, api_hash) in [(0, HASH), (12345, "short"), (12345, &HASH.replace('a', "x"))] {
        let config = TelegramConfig { api_id, api_hash: api_hash.into() };
        let error = TelegramClient::connect(config, None).await.unwrap_err();
        assert!(error.to_string().contains("my.telegram.org"), "{error}");
    }
    let error = TelegramClient::connect(config(), Some(b"nonsense")).await.unwrap_err();
    assert!(matches!(error, RemoteError::SignedOut(_)));
    let client = TelegramClient::connect(config(), None).await.unwrap();
    assert!(!format!("{:?} {client:?}", config()).contains(HASH));
}

/// Commands of the app run on any thread.
#[tokio::test]
async fn can_be_used_from_any_thread() {
    fn movable<T: Send>(_: T) {}
    let telegram = Pretend::new();
    let client = client(&telegram, Session::new());
    movable(&client);
    movable(client.account());
    movable(client.request_code(""));
    movable(client.submit_code(""));
    movable(client.submit_password(""));
    movable(client.qr_url());
    movable(client.qr_poll());
    movable(client.sign_out());
    movable(client.remote());
}

// Finding the channel.

#[tokio::test]
async fn devices_share_one_channel() {
    let telegram = Pretend::new();
    telegram.with(|world| {
        for i in 0..250 {
            world.add_chat(&format!("Chat {i}"), "", i % 90 == 0);
        }
    });
    let first = device(&telegram);
    let one = first.remote().await.unwrap();
    telegram.with(|world| {
        let chat = world.chats.last().unwrap();
        assert_eq!((world.chats.len(), chat.title.as_str()), (251, "HuangNotes library"));
        assert!(chat.about.contains("Encrypted") && chat.about.contains("[hn1]"));
        // Out of sight, on the last page of chats.
        world.chats.last_mut().unwrap().date = 1;
    });
    let two = device(&telegram).remote().await.unwrap();
    let object = one.put("hn1-p-a-1", sample(10)).await.unwrap();
    assert_eq!(two.list(None).await.unwrap().objects, [object]);
    assert_eq!(telegram.count("channels.createChannel"), 1);

    // The next start doesn't go through all chats again.
    let looked = telegram.count("messages.getDialogs");
    let session = Session::from_bytes(&first.session()).unwrap();
    let again = client(&telegram, session).remote().await.unwrap();
    assert_eq!(again.list(None).await.unwrap().objects.len(), 1);
    assert_eq!(telegram.count("messages.getDialogs"), looked);
}

/// The channel a new device ends up with.
async fn chosen(telegram: &Pretend) -> i64 {
    let client = device(telegram);
    client.remote().await.unwrap();
    client.0.session.lock().channel.unwrap().id
}

#[tokio::test]
async fn takes_the_oldest_channel_with_the_mark() {
    let telegram = Pretend::new();
    let expected = telegram.with(|world| {
        world.add_chat("HuangNotes library", "Somebody else's. [hn1]", false);
        world.add_chat("HuangNotes library", "Description changed by hand", true);
        let renamed = world.add_chat("My novels", "HuangNotes storage. [hn1]", true).id;
        world.add_chat("HuangNotes library", "HuangNotes storage. [hn1]", true);
        renamed
    });
    assert_eq!(chosen(&telegram).await, expected);
    telegram.with(|world| world.chats[2].archived = true);
    assert_eq!(chosen(&telegram).await, expected);
    // Without any mark the title has to do.
    telegram.with(|world| world.chats.retain(|chat| !chat.mine || !chat.about.contains("[hn1]")));
    assert_eq!(chosen(&telegram).await, 1001);
    assert_eq!(telegram.count("channels.createChannel"), 0);
}

#[tokio::test]
async fn starts_a_new_channel_when_the_old_one_is_gone() {
    let (telegram, client, old) = storage().await;
    let object = old.put("hn1-p-a-1", sample(10)).await.unwrap();
    for i in 0..5 {
        old.put(&format!("hn1-p-b-{i}"), sample(10)).await.unwrap();
    }
    let cursor = old.list(None).await.unwrap().cursor;
    telegram.with(|world| {
        world.chats.clear();
        world.add_chat("Something else", "", true);
    });
    let error = old.list(None).await.unwrap_err().to_string();
    assert!(error.contains("channel with your notes is gone"), "{error}");

    let new = client.remote().await.unwrap();
    let other = new.put("hn1-p-c-1", sample(10)).await.unwrap();
    // Positions of the old channel mean nothing in the new one, although the
    // message numbers are the same.
    assert_eq!(new.list(cursor.as_deref()).await.unwrap().objects, [other]);
    assert!(matches!(new.get(&object).await, Err(RemoteError::Missing(_))));
    new.delete(&[object]).await.unwrap();
    assert_eq!(new.list(None).await.unwrap().objects.len(), 1);
}

#[tokio::test]
async fn turns_off_automatic_deletion() {
    let telegram = Pretend::new();
    telegram.with(|world| world.add_chat("Library", "[hn1]", true).expiry = 86_400);
    device(&telegram).remote().await.unwrap();
    assert_eq!(telegram.with(|world| world.chats[0].expiry), 0);
    device(&telegram).remote().await.unwrap();
    assert_eq!(telegram.count("messages.setHistoryTTL"), 1);
}

// Storing.

#[tokio::test]
async fn stores_lists_reads_and_deletes() {
    let (telegram, _, remote) = storage().await;
    let mut stored = Vec::new();
    // Around the size of a part, and of a file that counts as big.
    for size in [1, 512 << 10, (512 << 10) + 1, 10 << 20, (10 << 20) + 5] {
        let name = format!("hn1-p-a-{size}");
        let object = remote.put(&name, sample(size)).await.unwrap();
        assert_eq!((object.name.as_str(), object.size), (name.as_str(), size as u64));
        stored.push(object);
    }
    let listing = remote.list(None).await.unwrap();
    assert_eq!(listing.objects, stored);
    for object in &stored {
        assert!(remote.get(object).await.unwrap() == sample(object.size as usize));
    }
    remote.delete(&stored[1..]).await.unwrap();
    remote.delete(&stored[1..]).await.unwrap();
    assert!(matches!(remote.get(&stored[1]).await, Err(RemoteError::Missing(_))));
    assert_eq!(remote.list(None).await.unwrap().objects, stored[..1]);
    assert!(remote.put("not-ours", sample(1)).await.is_err());

    // Nothing but the storage channel was looked at.
    let allowed = [
        "upload.saveFilePart",
        "upload.saveBigFilePart",
        "upload.getFile",
        "messages.sendMedia",
        "messages.getHistory",
        "channels.getMessages",
        "channels.deleteMessages",
    ];
    telegram.with(|world| assert!(world.log.iter().all(|(_, name)| allowed.contains(name))));
}

#[tokio::test]
async fn lists_only_what_is_new_and_ours() {
    for offset_counts in [false, true] {
        let (telegram, _, remote) = storage().await;
        telegram.with(|world| world.offset_counts = offset_counts);
        list_in_steps(&telegram, &remote).await;
    }
}

async fn list_in_steps(telegram: &Pretend, remote: &TelegramRemote) {
    let empty = remote.list(None).await.unwrap();
    assert!(empty.objects.is_empty());
    let mut expected = Vec::new();
    for i in 0..230 {
        let name = if i % 10 == 3 { format!("holiday-{i}.jpg") } else { format!("hn1-p-a-{i}") };
        telegram.with(|world| {
            let chat = &mut world.chats[0];
            chat.posts.push(world::Post { id: chat.next, name: name.clone(), body: vec![1], centre: 5 });
            // Some messages were deleted.
            chat.next += 1 + i % 3;
        });
        if name.starts_with("hn1-") {
            expected.push(name);
        }
    }
    let all = remote.list(empty.cursor.as_deref()).await.unwrap();
    assert_eq!(names(&all.objects), expected);
    assert_eq!(remote.list(None).await.unwrap().objects, all.objects);

    telegram.with(|world| world.log.clear());
    let nothing = remote.list(all.cursor.as_deref()).await.unwrap();
    assert!(nothing.objects.is_empty() && nothing.cursor == all.cursor);
    assert_eq!(telegram.count("messages.getHistory"), 1);
    let object = remote.put("hn1-p-z", sample(3)).await.unwrap();
    assert_eq!(remote.list(all.cursor.as_deref()).await.unwrap().objects, [object]);
}

#[tokio::test]
async fn reads_files_from_another_data_centre() {
    let (telegram, _, remote) = storage().await;
    let object = remote.put("hn1-p-a-1", sample(2 << 20)).await.unwrap();
    // Telegram moved the file to data centre 2, and later the account as well.
    telegram.with(|world| world.chats[0].posts.last_mut().unwrap().centre = 2);
    assert!(remote.get(&object).await.unwrap() == sample(2 << 20));
    telegram.with(|world| world.signed_in.retain(|centre| *centre != 2));
    telegram.trouble("upload.getFile", Trouble::Refuse(303, "FILE_MIGRATE_2"));
    assert!(remote.get(&object).await.unwrap() == sample(2 << 20));
}

#[tokio::test(start_paused = true)]
async fn waits_when_telegram_asks_for_it() {
    let (telegram, _, remote) = storage().await;
    telegram.trouble("messages.getHistory", Trouble::Refuse(420, "FLOOD_WAIT_60"));
    telegram.trouble("messages.getHistory", Trouble::Refuse(420, "FLOOD_WAIT_5"));
    let start = Instant::now();
    remote.list(None).await.unwrap();
    assert!((65..70).contains(&start.elapsed().as_secs()));

    telegram.trouble("messages.getHistory", Trouble::Refuse(420, "FLOOD_WAIT_61"));
    assert!(matches!(remote.list(None).await, Err(RemoteError::Wait(61))));
    for _ in 0..6 {
        telegram.trouble("messages.getHistory", Trouble::Refuse(420, "FLOOD_WAIT_30"));
    }
    assert!(matches!(remote.list(None).await, Err(RemoteError::Wait(30))));
}

#[tokio::test]
async fn repeats_a_request_on_a_new_connection_only_once() {
    let (telegram, _, remote) = storage().await;
    for request in ["upload.saveFilePart", "messages.sendMedia", "messages.getHistory"] {
        telegram.trouble(request, Trouble::Break(true));
    }
    let object = remote.put("hn1-p-a-1", sample(10)).await.unwrap();
    assert_eq!(remote.list(None).await.unwrap().objects, [object]);

    telegram.trouble("messages.getHistory", Trouble::Break(true));
    telegram.trouble("messages.getHistory", Trouble::Break(true));
    assert!(matches!(remote.list(None).await, Err(RemoteError::Offline(_))));
    telegram.trouble("messages.getHistory", Trouble::Break(false));
    let error = remote.list(None).await.unwrap_err();
    assert_eq!(error.to_string(), "Can't reach Telegram.");
}

// Over a network connection.

/// A signed-in device that reaches data centre 5 at `address` and has `key`.
async fn connected(address: std::net::SocketAddrV4, key: [u8; 256]) -> TelegramClient {
    let mut session = Session { home: 5, user: Some("Ann Li".into()), ..Session::new() };
    session.centres.insert(5, Centre { address, key: Some(key) });
    TelegramClient::connect(config(), Some(&session.to_bytes())).await.unwrap()
}

#[tokio::test]
async fn works_over_encrypted_connections() {
    let telegram = Pretend::new();
    telegram.with(|world| world.signed_in.insert(5));
    let (address, connections) = server::open(5, [5; 256], telegram.clone()).await;
    let client = connected(address, [5; 256]).await;
    let remote = client.remote().await.unwrap();
    assert_eq!(remote.list(None).await.unwrap().objects, []);
    assert_eq!(connections.lock().len(), 1);
    // Learned from the greeting.
    let session = client.0.session.lock().clone();
    assert_eq!(session.centres[&3].address.to_string(), "10.0.0.3:443");
    assert!(session.clock < 0);

    let mut body = vec![0; 3 << 20];
    getrandom::fill(&mut body).unwrap();
    let object = remote.put("hn1-p-a-1", body.clone()).await.unwrap();
    assert!(remote.get(&object).await.unwrap() == body);
    assert!((2..=4).contains(&connections.lock().len()));

    // The connections die without a word, as they do when a laptop sleeps.
    connections.lock().abort_all();
    assert_eq!(remote.list(None).await.unwrap().objects, [object]);
    let error = remote.put("hn1-p-a-2", Vec::new()).await.unwrap_err();
    assert!(error.to_string().contains("FILE_PARTS_INVALID"), "{error}");
}

#[tokio::test]
async fn keeps_the_key_of_an_account_that_telegram_forgot() {
    let (address, _connections) = server::open(5, [5; 256], Pretend::new()).await;
    let client = connected(address, [6; 256]).await;
    let before = client.session();
    assert!(matches!(client.remote().await, Err(RemoteError::SignedOut(_))));
    assert_eq!(client.account().await.unwrap(), None);
    assert!(client.session() == before);
}

#[tokio::test]
async fn gives_up_on_a_connection_that_stays_silent() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string().parse().unwrap();
    let client = connected(address, [5; 256]).await;
    let asking = tokio::spawn(async move { client.remote().await });
    let (_silent, _) = listener.accept().await.unwrap();
    tokio::time::pause();
    advance(Duration::from_secs(600)).await;
    tokio::time::resume();
    assert!(matches!(asking.await.unwrap(), Err(RemoteError::Offline(_))));

    drop(listener);
    let client = connected(address, [5; 256]).await;
    assert!(matches!(client.remote().await, Err(RemoteError::Offline(_))));
}
