//! HuangNotes over HTTP: the interface for browsers, a hub that desktop apps
//! sync through, and the address the web clipper sends to.

mod accounts;
mod clip;
mod hub;
mod web;

use std::path::Path;
use std::sync::Arc;

use axum::Router;
use huangnotes_app::App;

pub use accounts::Accounts;
pub use clip::{CLIPPER_PORT, clip_router};
pub use hub::Hub;

/// Answers requests until the task is dropped.
pub async fn serve(listener: tokio::net::TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(listener, router).await
}

/// Everything a server offers.
pub fn router(app: Arc<App>, accounts: Arc<Accounts>, hub_dir: &Path) -> Router {
    let hub = Arc::new(Hub::new(hub_dir));
    let devices = accounts.clone();
    Router::new()
        .merge(web::router(app.clone(), accounts.clone()))
        .merge(hub::router(hub, accounts))
        .merge(clip_router(app, Arc::new(move |token| devices.is_device(token))))
}
