//! Lets the browser extension reach the app, from this computer only.

use std::net::Ipv4Addr;
use std::sync::Arc;

use huangnotes_app::{App, CallError};
use huangnotes_core::Key;
use huangnotes_server::{CLIPPER_PORT, clip_router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

const SETTING: &str = "clipper";
const SECRET: &str = "clipper:code";

pub struct Clipper {
    app: Arc<App>,
    running: Mutex<Option<JoinHandle<()>>>,
    problem: Mutex<Option<String>>,
}

impl Clipper {
    /// Starts listening if the user has turned the clipper on before.
    pub fn start(runtime: &Handle, app: Arc<App>) -> Arc<Self> {
        let clipper = Arc::new(Self { app, running: Mutex::default(), problem: Mutex::default() });
        if clipper.wanted() {
            let clipper = clipper.clone();
            runtime.spawn(async move { clipper.listen().await });
        }
        clipper
    }

    fn wanted(&self) -> bool {
        matches!(self.app.lib.local(SETTING), Ok(Some(on)) if on == true)
    }

    async fn listen(&self) {
        let mut running = self.running.lock().await;
        if running.is_some() {
            return;
        }
        let secrets = self.app.secrets.clone();
        let check = Arc::new(move |code: &str| secrets.get(SECRET).is_some_and(|known| same(&known, code)));
        let router = clip_router(self.app.clone(), check);
        match TcpListener::bind((Ipv4Addr::LOCALHOST, CLIPPER_PORT)).await {
            Ok(listener) => {
                *self.problem.lock().await = None;
                *running = Some(tokio::spawn(async move {
                    if let Err(e) = huangnotes_server::serve(listener, router).await {
                        tracing::warn!("the clipper stopped listening: {e}");
                    }
                }));
            }
            Err(_) => {
                let problem = format!("Another program uses port {CLIPPER_PORT}, which the clipper needs.");
                *self.problem.lock().await = Some(problem);
            }
        }
    }

    pub async fn status(&self) -> Value {
        let on = self.wanted();
        json!({
            "on": on,
            "address": format!("http://127.0.0.1:{CLIPPER_PORT}"),
            "code": self.app.secrets.get(SECRET).filter(|_| on),
            "problem": *self.problem.lock().await,
        })
    }

    pub async fn set(&self, on: bool) -> Result<Value, CallError> {
        self.app.lib.set_local(SETTING, &on.into())?;
        if on {
            if self.app.secrets.get(SECRET).is_none() {
                self.app.secrets.set(SECRET, Key::generate().to_text().trim_end_matches('='))?;
            }
            self.listen().await;
        } else if let Some(task) = self.running.lock().await.take() {
            task.abort();
            *self.problem.lock().await = None;
        }
        Ok(self.status().await)
    }
}

/// Compares without telling by its duration how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}
