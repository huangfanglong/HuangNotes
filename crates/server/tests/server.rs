//! Runs a real server on a free port and talks to it the way browsers,
//! desktop apps and the web clipper do.

use std::sync::Arc;

use huangnotes_app::{App, Host, Setup};
use huangnotes_bridges::{HttpRemote, Remote, RemoteError};
use huangnotes_core::{Library, NewNote, Options, sync};
use huangnotes_server::{Accounts, router};
use serde_json::{Value, json};

struct Server {
    url: String,
    accounts: Arc<Accounts>,
    _dir: tempfile::TempDir,
}

async fn start() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let accounts = Arc::new(Accounts::open(data).unwrap());
    accounts.set_password("correct horse").unwrap();
    let app = App::open(Setup {
        library: Options { dir: data.join("library"), device_file: data.join("device.json") },
        secrets: data.join("secrets"),
        host: Host::Server,
        hub: Some(data.join("hub")),
    })
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let routes = router(app, accounts.clone(), &data.join("hub"));
    tokio::spawn(async move { axum::serve(listener, routes).await });
    Server { url, accounts, _dir: dir }
}

struct Browser {
    http: reqwest::Client,
    url: String,
    cookie: String,
}

impl Browser {
    async fn sign_in(server: &Server, password: &str) -> Result<Self, u16> {
        let http = reqwest::Client::new();
        let answer = http
            .post(format!("{}/api/session", server.url))
            .header("x-huangnotes", "1")
            .json(&json!({ "password": password }))
            .send()
            .await
            .unwrap();
        if !answer.status().is_success() {
            return Err(answer.status().as_u16());
        }
        let cookie = answer.headers()["set-cookie"].to_str().unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        let cookie = cookie.split(';').next().unwrap().to_owned();
        Ok(Self { http, url: server.url.clone(), cookie })
    }

    async fn call(&self, command: &str, args: Value) -> (u16, Value) {
        let answer = self
            .http
            .post(format!("{}/api/call/{command}", self.url))
            .header("x-huangnotes", "1")
            .header("cookie", &self.cookie)
            .json(&args)
            .send()
            .await
            .unwrap();
        (answer.status().as_u16(), answer.json().await.unwrap())
    }
}

#[tokio::test]
async fn a_browser_signs_in_and_writes() {
    let server = start().await;
    assert_eq!(Browser::sign_in(&server, "wrong password").await.err(), Some(401));
    let browser = Browser::sign_in(&server, "correct horse").await.unwrap();
    let (status, id) = browser.call("note.create", json!({ "note": { "title": "One" } })).await;
    assert_eq!(status, 200);
    let content = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Hello."}]}]});
    let (_, note) = browser.call("note.get", json!({ "id": id })).await;
    let saved = browser.call("note.save", json!({ "id": id, "content": content, "base": note["hash"] })).await;
    assert_eq!(saved.1["words"], 1);
    let (status, error) = browser.call("note.get", json!({ "id": "nothing" })).await;
    assert_eq!((status, &error["code"]), (422, &json!("missing")));

    // Paths on the server's disk are out of reach.
    let refused = browser.call("import.paths", json!({ "paths": ["/etc/passwd"], "parent": "root" })).await;
    assert_eq!(refused.0, 422);
}

#[tokio::test]
async fn strangers_get_nothing() {
    let server = start().await;
    let http = reqwest::Client::new();
    for path in
        ["/api/events", "/api/devices", "/media/abc", "/api/export/root/epub", "/sync/v1/objects", "/clip/hello"]
    {
        let answer = http.get(format!("{}{path}", server.url)).send().await.unwrap();
        assert_eq!(answer.status(), 401, "{path}");
    }
    // A form on another site can send a request with the cookie, but not our header.
    let browser = Browser::sign_in(&server, "correct horse").await.unwrap();
    let forged = http
        .post(format!("{}/api/call/trash.empty", server.url))
        .header("cookie", &browser.cookie)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(forged.status(), 403);
}

#[tokio::test]
async fn files_come_back_whole_and_in_ranges() {
    let server = start().await;
    let browser = Browser::sign_in(&server, "correct horse").await.unwrap();
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    let info: Value = browser
        .http
        .post(format!("{}/api/upload?name=clip.mp4", server.url))
        .header("x-huangnotes", "1")
        .header("cookie", &browser.cookie)
        .body(bytes.clone())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let url = format!("{}/media/{}", server.url, info["hash"].as_str().unwrap());
    let get = |range: Option<&str>| {
        let request = browser.http.get(&url).header("cookie", &browser.cookie);
        range.map_or(request.try_clone().unwrap(), |r| request.header("range", r)).send()
    };
    assert_eq!(get(None).await.unwrap().bytes().await.unwrap(), bytes);
    let part = get(Some("bytes=1000-1999")).await.unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.headers()["content-range"], "bytes 1000-1999/300000");
    assert_eq!(part.bytes().await.unwrap(), bytes[1000..2000]);
}

#[tokio::test]
async fn desktop_apps_sync_through_the_hub() {
    let server = start().await;
    let token = server.accounts.add_device("Laptop").unwrap();
    let remote = HttpRemote::new(&server.url, &token).unwrap();
    let report = |_: sync::Progress| true;
    let options = sync::SyncOptions { fetch_up_to: u64::MAX };
    let open = |dir: &tempfile::TempDir| {
        Library::open(&Options { dir: dir.path().join("library"), device_file: dir.path().join("device.json") })
            .unwrap()
    };
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (open(&da), open(&db));
    let id = a.create(NewNote { title: "From the laptop".into(), ..NewNote::default() }).unwrap();
    let pass = "a sync passphrase";
    let (ra, vault) = sync::attach(&a, &remote, "server", &json!({}), pass, true).await.unwrap();
    sync::sync(&a, ra, &remote, &vault, options, &report).await.unwrap();
    let (rb, vault) = sync::attach(&b, &remote, "server", &json!({}), pass, false).await.unwrap();
    sync::sync(&b, rb, &remote, &vault, options, &report).await.unwrap();
    assert_eq!(b.note(&id).unwrap().title, "From the laptop");
    // A cursor saves listing what is known.
    let cursor = remote.list(None).await.unwrap().cursor;
    assert!(remote.list(cursor.as_deref()).await.unwrap().objects.is_empty());

    server.accounts.remove_device("Laptop").unwrap();
    assert!(matches!(remote.list(None).await, Err(RemoteError::SignedOut(_))));
}

#[tokio::test]
async fn the_clipper_files_a_page() {
    let server = start().await;
    let token = server.accounts.add_device("Clipper").unwrap();
    let answer = reqwest::Client::new()
        .post(format!("{}/clip", server.url))
        .bearer_auth(token)
        .json(&json!({ "title": "Salt", "url": "https://example.org", "html": "<p>Salt was money.</p>" }))
        .send()
        .await
        .unwrap();
    assert!(answer.status().is_success());
    let browser = Browser::sign_in(&server, "correct horse").await.unwrap();
    let (_, top) = browser.call("tree.children", json!({ "parent": "root" })).await;
    assert_eq!(top[0]["title"], "Clippings");
}

#[tokio::test]
async fn guessing_passwords_gets_slow() {
    let server = start().await;
    for _ in 0..5 {
        assert_eq!(Browser::sign_in(&server, "guess guess").await.err(), Some(401));
    }
    assert_eq!(Browser::sign_in(&server, "correct horse").await.err(), Some(429));
}

#[tokio::test]
async fn the_interface_comes_with_the_server() {
    let server = start().await;
    let built = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist/index.html").exists();
    for path in ["", "/", "/an/address/of/a/note"] {
        let answer = reqwest::get(format!("{}{path}", server.url)).await.unwrap();
        let (status, headers) = (answer.status().as_u16(), answer.headers().clone());
        let text = answer.text().await.unwrap();
        if built {
            assert_eq!(status, 200);
            assert!(headers["content-security-policy"].to_str().unwrap().contains("default-src 'self'"));
            assert!(text.contains("<div id=\"app\">"), "{text}");
        } else {
            assert!(status == 404 && text.contains("npm run build"), "{status} {text}");
        }
    }
}

#[test]
fn the_command_line_changes_accounts_while_the_server_runs() {
    let dir = tempfile::tempdir().unwrap();
    let server = Accounts::open(dir.path()).unwrap();
    server.set_password("correct horse").unwrap();
    let kept = server.add_device("Desk").unwrap();

    let command = Accounts::open(dir.path()).unwrap();
    let added = command.add_device("Laptop").unwrap();
    assert!(server.is_device(&added));
    assert!(command.remove_device("Desk").unwrap());
    assert!(!server.is_device(&kept));

    // What the server writes next must not bring back what it knew before.
    server.add_device("Phone").unwrap();
    let names: Vec<String> = Accounts::open(dir.path()).unwrap().devices().into_iter().map(|d| d.name).collect();
    assert_eq!(names, ["Laptop", "Phone"]);
}
