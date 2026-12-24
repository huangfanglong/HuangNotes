//! Receives pages from the web clipper. The desktop app offers this address
//! too, to this computer only.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use huangnotes_app::App;
use huangnotes_core::Clip;
use serde_json::json;

use crate::hub::bearer;

/// Where the clipper looks for the desktop app.
pub const CLIPPER_PORT: u16 = 47611;

pub type Check = Arc<dyn Fn(&str) -> bool + Send + Sync>;

pub fn clip_router(app: Arc<App>, check: Check) -> Router {
    Router::new()
        .route("/clip", post(clip))
        .route("/clip/hello", get(|| async { Json(json!({ "app": "HuangNotes" })) }))
        // A long page with its pictures.
        .layer(DefaultBodyLimit::max(96 << 20))
        .layer(from_fn_with_state(check, known_only))
        .with_state(app)
}

/// Web pages can send requests here as well, so everything needs the token.
/// Answers carry no CORS headers: a page can't even read the refusal.
async fn known_only(State(check): State<Check>, request: Request, next: Next) -> Response {
    if bearer(&request).is_some_and(|token| check(token)) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, "The clipper's code doesn't match.").into_response()
    }
}

async fn clip(State(app): State<Arc<App>>, Json(clip): Json<Clip>) -> Response {
    let lib = app.lib.clone();
    match tokio::task::spawn_blocking(move || lib.clip(clip)).await {
        Ok(Ok(id)) => Json(json!({ "id": id })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
