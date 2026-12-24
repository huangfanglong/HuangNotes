//! The hub keeps encrypted objects for desktop apps. It can't read them: the
//! key never leaves the devices.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use huangnotes_remote::{FolderRemote, Remote, RemoteError, RemoteObject};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

use crate::Accounts;

pub struct Hub {
    dir: PathBuf,
    folder: FolderRemote,
    /// Numbers objects in the order they were first seen, so that a device can
    /// ask for what is new. Counting starts over with the server, which a
    /// cursor from before shows by its different start.
    seen: Mutex<Seen>,
}

struct Seen {
    start: String,
    next: u64,
    numbers: HashMap<String, u64>,
}

impl Hub {
    pub fn new(dir: &Path) -> Self {
        let start =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()).to_string();
        Self {
            dir: dir.to_owned(),
            folder: FolderRemote::new(dir),
            seen: Mutex::new(Seen { start, next: 1, numbers: HashMap::new() }),
        }
    }

    async fn list(&self, after: Option<&str>) -> Result<(Vec<RemoteObject>, String), RemoteError> {
        let mut seen = self.seen.lock().await;
        let objects = match self.folder.list(None).await {
            Ok(listing) => listing.objects,
            Err(_) if !self.dir.exists() => Vec::new(),
            Err(e) => return Err(e),
        };
        let after = after
            .and_then(|cursor| cursor.split_once('-'))
            .filter(|(start, _)| *start == seen.start)
            .and_then(|(_, number)| number.parse::<u64>().ok())
            .unwrap_or(0);
        let mut fresh = Vec::new();
        for object in objects {
            let number = match seen.numbers.get(&object.name) {
                Some(&number) => number,
                None => {
                    let number = seen.next;
                    seen.next += 1;
                    seen.numbers.insert(object.name.clone(), number);
                    number
                }
            };
            if number > after {
                fresh.push((number, object));
            }
        }
        fresh.sort_by_key(|(number, _)| *number);
        let cursor = format!("{}-{}", seen.start, seen.next - 1);
        Ok((fresh.into_iter().map(|(_, object)| object).collect(), cursor))
    }
}

struct Failed(RemoteError);

impl IntoResponse for Failed {
    fn into_response(self) -> Response {
        let status = match self.0 {
            RemoteError::Missing(_) => StatusCode::NOT_FOUND,
            RemoteError::Other(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, self.0.to_string()).into_response()
    }
}

#[derive(Deserialize)]
struct After {
    after: Option<String>,
}

#[derive(Deserialize)]
struct Names {
    names: Vec<String>,
}

pub fn router(hub: Arc<Hub>, accounts: Arc<Accounts>) -> Router {
    let limit = hub.folder.limits().max_object + 1024;
    Router::new()
        .route("/sync/v1/objects", get(list))
        .route("/sync/v1/objects/{name}", get(read).put(write))
        .route("/sync/v1/delete", post(delete))
        .layer(DefaultBodyLimit::max(limit))
        .layer(from_fn_with_state(accounts, devices_only))
        .with_state(hub)
}

pub(crate) fn bearer(request: &Request) -> Option<&str> {
    request.headers().get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

async fn devices_only(State(accounts): State<Arc<Accounts>>, request: Request, next: Next) -> Response {
    if bearer(&request).is_some_and(|token| accounts.is_device(token)) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, "This device isn't known to the server.").into_response()
    }
}

async fn list(State(hub): State<Arc<Hub>>, Query(query): Query<After>) -> Result<Response, Failed> {
    let (objects, cursor) = hub.list(query.after.as_deref()).await.map_err(Failed)?;
    Ok(Json(json!({ "objects": objects, "cursor": cursor })).into_response())
}

async fn read(State(hub): State<Arc<Hub>>, UrlPath(name): UrlPath<String>) -> Result<Vec<u8>, Failed> {
    let object = RemoteObject { locator: name.clone(), name, size: 0 };
    hub.folder.get(&object).await.map_err(Failed)
}

async fn write(
    State(hub): State<Arc<Hub>>,
    UrlPath(name): UrlPath<String>,
    body: Bytes,
) -> Result<Json<RemoteObject>, Failed> {
    tokio::fs::create_dir_all(&hub.dir).await.map_err(|e| Failed(RemoteError::Other(e.to_string())))?;
    hub.folder.put(&name, body.into()).await.map(Json).map_err(Failed)
}

async fn delete(State(hub): State<Arc<Hub>>, Json(body): Json<Names>) -> Result<StatusCode, Failed> {
    let objects: Vec<RemoteObject> =
        body.names.into_iter().map(|name| RemoteObject { locator: name.clone(), name, size: 0 }).collect();
    hub.folder.delete(&objects).await.map_err(Failed)?;
    Ok(StatusCode::NO_CONTENT)
}
