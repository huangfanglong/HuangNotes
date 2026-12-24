//! `MailRemote` against the IMAP server in `imap`.

mod imap;

use std::time::Duration;

use huangnotes_bridges::{MailConfig, MailRemote, Remote, RemoteError, RemoteObject, Security};
use imap::{Cut, Mailbox, PASSWORD, Server, Stored, USER};

const FOLDER: &str = "Folders/HuangNotes";

fn config(server: &Server) -> MailConfig {
    MailConfig {
        host: "127.0.0.1".into(),
        port: server.port,
        security: Security::StartTls,
        user: USER.into(),
        password: PASSWORD.into(),
        folder: None,
        certificate: None,
    }
}

async fn proton() -> (Server, MailRemote, MailConfig) {
    let server = Server::start(false).await;
    let (remote, config) = MailRemote::connect(config(&server)).await.unwrap();
    (server, remote, config)
}

/// Stores, lists, reads and deletes a few objects.
async fn exercise(remote: &MailRemote) {
    let bodies = [b"one".to_vec(), (0..200_000).map(|i| (i % 253) as u8).collect(), vec![0; 57]];
    let mut stored = Vec::new();
    let mut cursor = None;
    for (i, body) in bodies.iter().enumerate() {
        // Each name contains the ones before it.
        let name = format!("hn1-p-a-{}", "1".repeat(i + 1));
        let object = remote.put(&name, body.clone()).await.unwrap();
        assert_eq!((object.name.as_str(), object.size), (name.as_str(), body.len() as u64));
        let listing = remote.list(cursor.as_deref()).await.unwrap();
        assert_eq!(listing.objects.len(), 1);
        assert_eq!(listing.objects[0].locator, object.locator);
        cursor = listing.cursor;
        stored.push(object);
    }
    let names = |objects: &[RemoteObject]| objects.iter().map(|object| object.name.clone()).collect::<Vec<_>>();
    let all = remote.list(None).await.unwrap();
    assert_eq!(names(&all.objects), names(&stored));
    assert_eq!(all.cursor, cursor);
    assert!(remote.list(cursor.as_deref()).await.unwrap().objects.is_empty());
    for (object, body) in stored.iter().zip(&bodies) {
        assert_eq!(remote.get(object).await.unwrap(), *body);
    }
    remote.delete(&stored[..2]).await.unwrap();
    remote.delete(&stored[..1]).await.unwrap();
    assert_eq!(names(&remote.list(None).await.unwrap().objects), names(&stored[2..]));
    assert!(matches!(remote.get(&stored[0]).await, Err(RemoteError::Missing(_))));
    assert_eq!(remote.get(&stored[2]).await.unwrap(), bodies[2]);
}

#[tokio::test]
async fn keeps_objects_in_a_folder_of_proton_mail() {
    let (server, remote, config) = proton().await;
    assert_eq!(config.folder.as_deref(), Some(FOLDER));
    assert_eq!(config.certificate.as_ref().map(String::len), Some(64));
    exercise(&remote).await;
    // Only its own folder, and nothing unread in it.
    server.with(|state| {
        assert!(state.mailboxes[FOLDER].messages.iter().all(|m| m.flags == "\\Seen"));
        assert!(!state.log.iter().any(|line| line.contains("SUBSCRIBE")));
        for line in
            state.log.iter().filter(|line| ["SELECT", "CREATE", "APPEND"].iter().any(|verb| line.starts_with(verb)))
        {
            assert!(line.contains(&format!(" \"{FOLDER}\"")), "{line}");
        }
    });
    let (_, again) = MailRemote::connect(config.clone()).await.unwrap();
    assert_eq!((again.folder, again.certificate), (config.folder, config.certificate));
    assert_eq!(server.logged("CREATE"), 1);
}

#[tokio::test]
async fn reads_messages_that_the_server_rebuilt() {
    let server = Server::start(false).await;
    server.with(|state| state.rebuild = true);
    let (remote, _) = MailRemote::connect(config(&server)).await.unwrap();
    exercise(&remote).await;
}

#[tokio::test]
async fn works_without_uidplus() {
    let server = Server::start(true).await;
    server.with(|state| {
        state.uid_plus = false;
        state.level = '.';
        state.mailboxes.remove("Folders");
    });
    let config = MailConfig { security: Security::Tls, ..config(&server) };
    let (remote, config) = MailRemote::connect(config).await.unwrap();
    assert_eq!(config.folder.as_deref(), Some("HuangNotes"));
    exercise(&remote).await;
    assert_eq!(server.logged("UID EXPUNGE"), 0);
}

#[tokio::test]
async fn goes_below_the_inbox_if_it_must() {
    let server = Server::start(false).await;
    server.with(|state| {
        state.level = '.';
        state.root = "INBOX.";
        state.mailboxes.retain(|name, _| name == "INBOX");
    });
    let (_, config) = MailRemote::connect(config(&server)).await.unwrap();
    assert_eq!(config.folder.as_deref(), Some("INBOX.HuangNotes"));
}

#[tokio::test]
async fn devices_see_each_other() {
    let (server, one, _) = proton().await;
    let (two, _) = MailRemote::connect(config(&server)).await.unwrap();
    let object = one.put("hn1-p-one-1", b"from one".to_vec()).await.unwrap();
    // `two` selected the folder before the message was there.
    assert_eq!(two.get(&object).await.unwrap(), b"from one");
    assert_eq!(two.list(None).await.unwrap().objects, std::slice::from_ref(&object));
    let other = one.put("hn1-p-one-2", b"more".to_vec()).await.unwrap();
    two.delete(&[object, other]).await.unwrap();
    assert!(one.list(None).await.unwrap().objects.is_empty());
}

#[tokio::test]
async fn leaves_other_messages_alone() {
    let (server, remote, _) = proton().await;
    let mine = remote.put("hn1-p-a-1", b"mine".to_vec()).await.unwrap();
    let gone = remote.put("hn1-p-a-2", b"about to go".to_vec()).await.unwrap();
    server.with(|state| {
        let folder = state.mailboxes.get_mut(FOLDER).unwrap();
        folder.messages.last_mut().unwrap().flags += " \\Deleted";
        let raw = b"Subject: Lunch?\r\n\r\nAt noon?\r\n".to_vec();
        folder.messages.push(Stored { uid: folder.next, flags: String::new(), raw });
        folder.next += 1;
    });
    let listing = remote.list(None).await.unwrap();
    assert_eq!(listing.objects, std::slice::from_ref(&mine));
    assert!(remote.list(listing.cursor.as_deref()).await.unwrap().objects.is_empty());
    remote.delete(&[mine, gone]).await.unwrap();
    assert_eq!(server.with(|state| state.mailboxes[FOLDER].messages.len()), 1);
}

#[tokio::test]
async fn starts_over_when_the_server_numbers_messages_anew() {
    let (server, remote, _) = proton().await;
    let one = remote.put("hn1-p-a-1", b"one".to_vec()).await.unwrap();
    let two = remote.put("hn1-p-a-2", b"two".to_vec()).await.unwrap();
    let cursor = remote.list(None).await.unwrap().cursor;
    server.with(|state| {
        let folder = state.mailboxes.get_mut(FOLDER).unwrap();
        let messages = std::mem::take(&mut folder.messages);
        // UID 1 is now the other message.
        let messages = messages.into_iter().rev().zip(1..);
        let messages = messages.map(|(message, uid)| Stored { uid, ..message }).collect();
        *folder = Mailbox { validity: 2000, next: 3, messages };
    });
    server.restart();
    assert_eq!(remote.get(&one).await.unwrap(), b"one");
    let listing = remote.list(cursor.as_deref()).await.unwrap();
    assert_eq!(listing.objects.len(), 2);
    assert!(listing.objects.iter().all(|object| object.locator.starts_with("2000:")));
    remote.delete(&[one]).await.unwrap();
    let left = remote.list(None).await.unwrap().objects;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, two.name);
}

#[tokio::test]
async fn opens_a_new_connection_when_the_old_one_is_gone() {
    let (server, remote, _) = proton().await;
    let one = remote.put("hn1-p-a-1", b"one".to_vec()).await.unwrap();
    server.restart();
    assert_eq!(remote.get(&one).await.unwrap(), b"one");
    server.restart();
    let two = remote.put("hn1-p-a-2", b"two".to_vec()).await.unwrap();
    server.restart();
    assert_eq!(remote.list(None).await.unwrap().objects, [one.clone(), two.clone()]);
    server.restart();
    remote.delete(&[one]).await.unwrap();
    assert_eq!(server.logged("LOGIN"), 5);

    // An answer that stops halfway must not pass for a complete one.
    server.with(|state| state.cut = Some(("UID FETCH", Cut::Before)));
    assert_eq!(remote.get(&two).await.unwrap(), b"two");
    remote.put("hn1-p-a-3", b"three".to_vec()).await.unwrap();
    server.with(|state| state.cut = Some(("UID FETCH", Cut::After)));
    assert_eq!(remote.list(None).await.unwrap().objects.len(), 2);
}

#[tokio::test]
async fn gives_up_on_a_server_that_falls_silent() {
    let (server, remote, _) = proton().await;
    let object = remote.put("hn1-p-a-1", b"one".to_vec()).await.unwrap();
    server.with(|state| state.cut = Some(("UID FETCH", Cut::Silence)));
    let asked = server.logged("UID FETCH");
    let reading = tokio::spawn(async move { remote.get(&object).await });
    while server.logged("UID FETCH") == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(3600)).await;
    tokio::time::resume();
    assert_eq!(reading.await.unwrap().unwrap(), b"one");
    assert_eq!(server.logged("LOGIN"), 2);
}

#[tokio::test]
async fn an_upload_that_arrived_is_not_repeated() {
    let (server, remote, _) = proton().await;
    server.with(|state| state.cut = Some(("APPEND", Cut::After)));
    let object = remote.put("hn1-p-a-1", b"one".to_vec()).await.unwrap();
    assert_eq!(remote.list(None).await.unwrap().objects, [object]);
    server.with(|state| state.cut = Some(("APPEND", Cut::Before)));
    remote.put("hn1-p-a-2", b"two".to_vec()).await.unwrap();
    assert_eq!(remote.list(None).await.unwrap().objects.len(), 2);
}

#[tokio::test]
async fn refuses_a_certificate_that_changed() {
    let (server, remote, config) = proton().await;
    let signed_in = server.logged("LOGIN");
    server.change_certificate();
    server.restart();
    for error in [remote.list(None).await.unwrap_err(), MailRemote::connect(config.clone()).await.unwrap_err()] {
        assert!(matches!(&error, RemoteError::SignedOut(_)), "{error}");
        assert!(error.to_string().contains("certificate"), "{error}");
    }
    assert_eq!(server.logged("LOGIN"), signed_in);
    let (_, new) = MailRemote::connect(MailConfig { certificate: None, ..config.clone() }).await.unwrap();
    assert_ne!(new.certificate, config.certificate);
}

#[tokio::test]
async fn never_signs_in_without_encryption() {
    let server = Server::start(false).await;
    server.with(|state| state.start_tls = false);
    let error = MailRemote::connect(config(&server)).await.unwrap_err();
    assert!(error.to_string().contains("encrypted"), "{error}");
    assert_eq!(server.logged("LOGIN"), 0);
}

#[tokio::test]
async fn explains_a_wrong_password() {
    let server = Server::start(false).await;
    let config = MailConfig { password: "s3cret-guess".into(), ..config(&server) };
    let error = MailRemote::connect(config.clone()).await.unwrap_err();
    assert!(matches!(&error, RemoteError::SignedOut(text) if text.contains("Bridge shows its own")));
    assert!(!format!("{error} {error:?} {config:?}").contains("s3cret-guess"));
    assert!(!serde_json::to_string(&config).unwrap().contains("s3cret-guess"));
}

#[tokio::test]
async fn sends_any_password_as_it_is() {
    let server = Server::start(false).await;
    server.with(|state| state.password = "pässwörd".into());
    let config = MailConfig { password: "pässwörd".into(), ..config(&server) };
    MailRemote::connect(config).await.unwrap();
}

#[tokio::test]
async fn says_that_bridge_is_not_running() {
    let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let server = Server::start(false).await;
    let config = MailConfig { port: free.port(), ..config(&server) };
    let error = MailRemote::connect(config).await.unwrap_err();
    assert!(matches!(error, RemoteError::Offline(_)));
    let text = error.to_string();
    assert!(text.contains("Proton Mail Bridge") && text.contains("seem to be running."), "{text}");
}

#[tokio::test]
async fn notices_the_wrong_kind_of_encryption() {
    let server = Server::start(false).await;
    let config = MailConfig { security: Security::Tls, ..config(&server) };
    let error = MailRemote::connect(config).await.unwrap_err();
    assert!(error.to_string().contains("STARTTLS"), "{error}");
}
