//! The interface in a browser.

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::sse::{Event as Message, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::{Stream, StreamExt, stream};
use huangnotes_app::{App, CallError};
use huangnotes_core::ExportFormat;
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use tower_http::compression::CompressionLayer;

use crate::Accounts;
use crate::accounts::SESSION;

#[derive(RustEmbed)]
#[folder = "../../ui/dist"]
#[allow_missing = true]
struct Interface;

#[derive(Clone)]
struct Web {
    app: Arc<App>,
    accounts: Arc<Accounts>,
}

const COOKIE: &str = "huangnotes";

pub fn router(app: Arc<App>, accounts: Arc<Accounts>) -> Router {
    let web = Web { app, accounts };
    let private = Router::new()
        .route("/api/call/{command}", post(call))
        .route("/api/events", get(events))
        .route("/api/upload", post(upload))
        .route("/api/import", post(import))
        .route("/api/export/{id}/{format}", get(export))
        .route("/api/devices", get(devices).post(change_devices))
        .route("/media/{hash}", get(media))
        .layer(from_fn_with_state(web.clone(), signed_in));
    Router::new()
        .merge(private)
        .route("/api/session", get(session).post(sign_in).delete(sign_out))
        .fallback(interface)
        .layer(DefaultBodyLimit::disable())
        .layer(from_fn(own_pages_only))
        .layer(CompressionLayer::new())
        .with_state(web)
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    let all = headers.get(header::COOKIE)?.to_str().ok()?;
    all.split(';').find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

async fn signed_in(State(web): State<Web>, request: Request, next: Next) -> Response {
    if cookie(request.headers()).is_some_and(|token| web.accounts.is_session(token)) {
        next.run(request).await
    } else {
        let error = CallError { code: "signed-out", message: "Sign in to go on.".into() };
        (StatusCode::UNAUTHORIZED, Json(error)).into_response()
    }
}

/// Changes must come from the interface itself. Another site can make a
/// browser send a request, but not with this header.
async fn own_pages_only(request: Request, next: Next) -> Response {
    let changes = !matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    let path = request.uri().path();
    if changes && path.starts_with("/api/") && !request.headers().contains_key("x-huangnotes") {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

struct Failed(CallError);

impl IntoResponse for Failed {
    fn into_response(self) -> Response {
        (StatusCode::UNPROCESSABLE_ENTITY, Json(self.0)).into_response()
    }
}

impl<E: Into<CallError>> From<E> for Failed {
    fn from(e: E) -> Self {
        Failed(e.into())
    }
}

async fn session(State(web): State<Web>, headers: HeaderMap) -> Json<Value> {
    let signed_in = cookie(&headers).is_some_and(|token| web.accounts.is_session(token));
    Json(json!({ "signedIn": signed_in }))
}

#[derive(Deserialize)]
struct SignIn {
    password: String,
}

async fn sign_in(State(web): State<Web>, headers: HeaderMap, Json(body): Json<SignIn>) -> Response {
    let refuse = |status, message: String| (status, Json(CallError { code: "password", message })).into_response();
    match web.accounts.sign_in(body.password).await {
        Ok(Some(token)) => {
            let https = headers.get("x-forwarded-proto").is_some_and(|p| p == "https");
            let cookie = format!(
                "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
                SESSION.as_secs(),
                if https { "; Secure" } else { "" }
            );
            ([(header::SET_COOKIE, cookie)], Json(json!({ "signedIn": true }))).into_response()
        }
        Ok(None) => refuse(StatusCode::UNAUTHORIZED, "That password doesn't match.".into()),
        Err(wait) => refuse(StatusCode::TOO_MANY_REQUESTS, format!("Too many tries. Wait {wait} seconds.")),
    }
}

async fn sign_out(State(web): State<Web>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie(&headers) {
        web.accounts.sign_out(token);
    }
    let cookie = format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");
    ([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response()
}

async fn call(
    State(web): State<Web>,
    Path(command): Path<String>,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, Failed> {
    Ok(Json(web.app.call(&command, body.map(|Json(b)| b).unwrap_or_default()).await?))
}

async fn events(State(web): State<Web>) -> Sse<impl Stream<Item = Result<Message, Infallible>>> {
    let receiver = web.app.subscribe();
    let messages = stream::unfold(receiver, |mut receiver| async move {
        let event = match receiver.recv().await {
            Ok(event) => serde_json::to_value(event).unwrap_or_default(),
            Err(RecvError::Lagged(_)) => json!({ "type": "changes", "everything": true }),
            Err(RecvError::Closed) => return None,
        };
        Some((Ok(Message::default().data(event.to_string())), receiver))
    });
    Sse::new(messages).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

async fn upload(State(web): State<Web>, Query(query): Query<Named>, body: Body) -> Result<Json<Value>, Failed> {
    let id = web.app.begin_upload(&query.name)?;
    let mut chunks = body.into_data_stream();
    while let Some(chunk) = chunks.next().await {
        let written = match chunk {
            Ok(bytes) => web.app.write_upload(id, &bytes),
            Err(_) => Err(CallError::invalid("The upload was interrupted.")),
        };
        if let Err(e) = written {
            web.app.cancel_upload(id);
            return Err(Failed(e));
        }
    }
    let app = web.app.clone();
    let done = tokio::task::spawn_blocking(move || app.finish_upload(id)).await;
    let info = done.map_err(|e| CallError::invalid(e.to_string()))??;
    Ok(Json(serde_json::to_value(info)?))
}

#[derive(Deserialize)]
struct Import {
    name: String,
    parent: String,
    #[serde(default)]
    book: bool,
}

async fn import(State(web): State<Web>, Query(query): Query<Import>, body: Body) -> Result<Json<Value>, Failed> {
    let bytes = axum::body::to_bytes(body, 256 << 20)
        .await
        .map_err(|_| CallError::invalid("The file is too large, or the upload was interrupted."))?;
    let lib = web.app.lib.clone();
    let done =
        tokio::task::spawn_blocking(move || lib.import_file(&query.name, &bytes, &query.parent, query.book)).await;
    let report = done.map_err(|e| CallError::invalid(e.to_string()))??;
    Ok(Json(serde_json::to_value(report)?))
}

async fn export(State(web): State<Web>, Path((id, format)): Path<(String, String)>) -> Result<Response, Failed> {
    let format: ExportFormat = serde_json::from_value(format.into())?;
    let lib = web.app.lib.clone();
    let done = tokio::task::spawn_blocking(move || lib.export(&id, format)).await;
    let file = done.map_err(|e| CallError::invalid(e.to_string()))??;
    // The name may hold any script, so it goes out percent-encoded.
    let name: String = file
        .name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }
        })
        .collect();
    let headers = [
        (header::CONTENT_TYPE, file.mime.to_owned()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{name}")),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
    ];
    Ok((headers, file.bytes).into_response())
}

async fn devices(State(web): State<Web>) -> Json<Value> {
    let devices = web.accounts.devices();
    Json(json!(devices.iter().map(|d| json!({ "name": d.name, "added": d.added })).collect::<Vec<_>>()))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum DeviceChange {
    Add(String),
    Remove(String),
}

async fn change_devices(State(web): State<Web>, Json(change): Json<DeviceChange>) -> Result<Json<Value>, Failed> {
    let failed = |e: anyhow::Error| CallError::invalid(e.to_string());
    Ok(Json(match change {
        DeviceChange::Add(name) => json!({ "token": web.accounts.add_device(&name).map_err(failed)? }),
        DeviceChange::Remove(name) => json!({ "removed": web.accounts.remove_device(&name).map_err(failed)? }),
    }))
}

#[derive(Deserialize)]
struct Width {
    w: Option<u32>,
}

async fn media(
    State(web): State<Web>,
    Path(hash): Path<String>,
    Query(query): Query<Width>,
    headers: HeaderMap,
) -> Response {
    let range = headers.get(header::RANGE).and_then(|r| r.to_str().ok());
    web.app.media(&hash, query.w, range).await.map(Body::from)
}

/// The compiled interface. Addresses it doesn't know lead to its first page.
async fn interface(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let found = Interface::get(path).map(|file| (path, file));
    let Some((path, file)) = found.or_else(|| Interface::get("index.html").map(|file| ("index.html", file))) else {
        let hint = "The interface isn't built. Run `npm run build` and build the server again.";
        return (StatusCode::NOT_FOUND, hint).into_response();
    };
    let mime = file.metadata.mimetype().to_owned();
    // Names of built assets change with their content.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mut response =
        ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache.to_owned())], file.data.into_owned())
            .into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

/// The interface loads nothing from anywhere else.
const POLICY: &str = "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
    style-src 'self' 'unsafe-inline'; font-src 'self' data:; connect-src 'self' data:; worker-src 'self' blob:; \
    object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
