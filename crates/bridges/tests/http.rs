//! `HttpRemote` against a small server that speaks the sync protocol.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use huangnotes_bridges::{HttpRemote, Remote, RemoteError, RemoteObject};
use parking_lot::Mutex;
use serde_json::{Value, json};

const TOKEN: &str = "correct-token";

#[derive(Clone, Default)]
struct Hub(Arc<Mutex<Shelf>>);

#[derive(Default)]
struct Shelf {
    next: u64,
    objects: Vec<(u64, String, Vec<u8>)>,
    /// Answers every request instead of the server while it is set.
    refusal: Option<(StatusCode, HeaderMap, &'static str)>,
}

fn describe((id, name, body): &(u64, String, Vec<u8>)) -> Value {
    json!({ "name": name, "locator": id.to_string(), "size": body.len() })
}

#[derive(serde::Deserialize)]
struct After {
    after: Option<u64>,
}

async fn list(State(hub): State<Hub>, Query(after): Query<After>) -> Response {
    let shelf = hub.0.lock();
    let after = after.after.unwrap_or(0);
    let new = shelf.objects.iter().filter(|(id, ..)| *id > after).map(describe);
    let objects: Vec<_> = new.collect();
    axum::Json(json!({ "objects": objects, "cursor": shelf.next.to_string() })).into_response()
}

async fn put(State(hub): State<Hub>, Path(name): Path<String>, body: Bytes) -> Response {
    let mut shelf = hub.0.lock();
    shelf.next += 1;
    let object = (shelf.next, name, body.to_vec());
    let answer = axum::Json(describe(&object));
    shelf.objects.push(object);
    answer.into_response()
}

async fn fetch(State(hub): State<Hub>, Path(name): Path<String>) -> Response {
    let shelf = hub.0.lock();
    match shelf.objects.iter().find(|(_, n, _)| *n == name) {
        Some((_, _, body)) => body.clone().into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn delete(State(hub): State<Hub>, axum::Json(body): axum::Json<Value>) -> StatusCode {
    let names: Vec<String> = serde_json::from_value(body["names"].clone()).unwrap();
    hub.0.lock().objects.retain(|(_, name, _)| !names.contains(name));
    StatusCode::NO_CONTENT
}

async fn guard(State(hub): State<Hub>, headers: HeaderMap, request: Request, next: Next) -> Response {
    let refusal = hub.0.lock().refusal.clone();
    if let Some(refusal) = refusal {
        return refusal.into_response();
    }
    if headers.get("authorization").is_none_or(|value| value != &format!("Bearer {TOKEN}")) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

/// Starts a server and returns its state and address.
async fn serve() -> (Hub, String) {
    let hub = Hub::default();
    let routes = Router::new()
        .route("/objects", get(list))
        .route("/objects/{name}", get(fetch).put(put))
        .route("/delete", post(delete))
        .layer(middleware::from_fn_with_state(hub.clone(), guard))
        .layer(DefaultBodyLimit::max(64 << 20))
        .with_state(hub.clone());
    let app = Router::new()
        .nest("/notes/sync/v1", routes)
        .fallback(async |uri: Uri| (StatusCode::IM_A_TEAPOT, uri.to_string()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/notes/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (hub, address)
}

fn object(name: &str) -> RemoteObject {
    RemoteObject { name: name.into(), locator: "1".into(), size: 0 }
}

#[tokio::test]
async fn stores_lists_and_deletes() {
    let (hub, address) = serve().await;
    let remote = HttpRemote::new(&address, TOKEN).unwrap();
    let one = remote.put("hn1-p-a-1", b"one".to_vec()).await.unwrap();
    assert_eq!((one.name.as_str(), one.size), ("hn1-p-a-1", 3));
    let first = remote.list(None).await.unwrap();
    assert_eq!(first.objects, std::slice::from_ref(&one));

    let big = vec![7; 3 << 20];
    let two = remote.put("hn1-p-a-2", big.clone()).await.unwrap();
    let news = remote.list(first.cursor.as_deref()).await.unwrap();
    assert_eq!(news.objects, std::slice::from_ref(&two));
    assert_eq!(remote.get(&one).await.unwrap(), b"one");
    assert_eq!(remote.get(&two).await.unwrap(), big);

    remote.delete(&[one.clone(), object("hn1-never-there")]).await.unwrap();
    assert!(matches!(remote.get(&one).await, Err(RemoteError::Missing(_))));
    assert_eq!(hub.0.lock().objects.len(), 1);
}

#[tokio::test]
async fn leaves_out_names_that_are_not_ours() {
    let (hub, address) = serve().await;
    hub.0.lock().objects.push((1, "../../etc/passwd".into(), vec![]));
    let remote = HttpRemote::new(&address, TOKEN).unwrap();
    assert!(remote.list(None).await.unwrap().objects.is_empty());
}

#[tokio::test]
async fn a_refused_token_means_signing_in_again() {
    let (_, address) = serve().await;
    let remote = HttpRemote::new(&address, "wrong-token").unwrap();
    let error = remote.list(None).await.unwrap_err();
    assert!(matches!(error, RemoteError::SignedOut(_)));
    assert!(!format!("{error} {remote:?}").contains("wrong-token"));
}

#[tokio::test]
async fn explains_what_the_server_says() {
    let (hub, address) = serve().await;
    let remote = HttpRemote::new(&address, TOKEN).unwrap();
    let answer = async |status, header: Option<(&'static str, &'static str)>, body| {
        let headers = header.map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()));
        hub.0.lock().refusal = Some((status, headers.into_iter().collect(), body));
        remote.list(None).await.unwrap_err()
    };
    let wait = answer(StatusCode::TOO_MANY_REQUESTS, Some(("retry-after", "7")), "").await;
    assert!(matches!(wait, RemoteError::Wait(7)));
    let wait = answer(StatusCode::SERVICE_UNAVAILABLE, Some(("retry-after", "90")), "").await;
    assert!(matches!(wait, RemoteError::Wait(90)));
    for status in [StatusCode::SERVICE_UNAVAILABLE, StatusCode::BAD_GATEWAY] {
        assert!(matches!(answer(status, None, "").await, RemoteError::Offline(_)));
    }
    let moved = answer(StatusCode::FOUND, Some(("location", "https://new.example.org/")), "").await;
    assert!(moved.to_string().contains("https://new.example.org/"), "{moved}");
    let page = answer(StatusCode::OK, None, "<html>Welcome</html>").await;
    assert!(page.to_string().contains("Check the address"), "{page}");
    let elsewhere = HttpRemote::new(&address.replace("/notes/", "/"), TOKEN).unwrap();
    assert!(matches!(elsewhere.list(None).await, Err(RemoteError::Other(_))));
}

#[tokio::test]
async fn a_server_that_is_off_is_offline() {
    let (_, address) = serve().await;
    let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let remote = HttpRemote::new(&format!("http://{free}"), TOKEN).unwrap();
    let error = remote.list(None).await.unwrap_err();
    assert!(matches!(&error, RemoteError::Offline(host) if *host == free.to_string()), "{error}");
    // The same server speaks no TLS.
    let remote = HttpRemote::new(&address.replace("http:", "https:"), TOKEN).unwrap();
    assert!(remote.list(None).await.is_err());
}

#[test]
fn wants_https_outside_the_own_network() {
    for address in [
        "https://notes.example.org",
        "https://notes.example.org:8443/huangnotes/",
        "http://localhost:7070",
        "http://192.168.1.20:7070",
        "http://[fd00::7]:7070",
        "http://desk.local:7070",
    ] {
        assert!(HttpRemote::new(address, TOKEN).is_ok(), "{address}");
    }
    let error = HttpRemote::new("http://notes.example.org", TOKEN).unwrap_err();
    assert!(error.to_string().contains("https://"), "{error}");
    for address in ["", "notes.example.org", "notes.example.org:7070", "ftp://notes.example.org"] {
        assert!(HttpRemote::new(address, TOKEN).is_err(), "{address}");
    }
}
