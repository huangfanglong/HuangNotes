//! The desktop app: a window around the interface, and the core behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipper;

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use clipper::Clipper;
use huangnotes_app::{App, CallError, Host, Setup};
use huangnotes_core::{FileInfo, Options};
use serde_json::Value;
use tauri::http::{Response, StatusCode};
use tauri::ipc::{InvokeBody, Request};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewWindow, WindowEvent};
use tauri_plugin_window_state::StateFlags;
use tokio::sync::broadcast::error::RecvError;

type Core<'a> = State<'a, Arc<App>>;

/// Every command of the library goes through here; crates/app knows them.
#[tauri::command]
async fn call(app: Core<'_>, command: String, args: Value) -> Result<Value, CallError> {
    app.inner().call(&command, args).await
}

#[tauri::command]
fn upload_begin(app: Core, name: String) -> Result<u64, CallError> {
    app.begin_upload(&name)
}

/// The bytes come as they are, because JSON would triple their size.
#[tauri::command]
fn upload_write(app: Core, request: Request) -> Result<(), CallError> {
    let id = request.headers().get("upload").and_then(|id| id.to_str().ok()).and_then(|id| id.parse().ok());
    match (id, request.body()) {
        (Some(id), InvokeBody::Raw(bytes)) => app.write_upload(id, bytes),
        _ => Err(CallError::invalid("The file couldn't be read.")),
    }
}

#[tauri::command(async)]
fn upload_finish(app: Core, id: u64) -> Result<FileInfo, CallError> {
    app.finish_upload(id)
}

#[tauri::command]
fn upload_cancel(app: Core, id: u64) {
    app.cancel_upload(id);
}

#[tauri::command]
fn open_folder(app: Core) -> Result<(), CallError> {
    tauri_plugin_opener::open_path(app.lib.dir(), None::<&str>).map_err(|e| CallError::invalid(e.to_string()))
}

/// Ends the app once what was written is saved and, if possible, synced.
#[tauri::command]
async fn quit(handle: AppHandle, app: Core<'_>) -> Result<(), CallError> {
    static ENDING: AtomicBool = AtomicBool::new(false);
    if ENDING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    // The window goes at once; the last sync needs nobody to watch it.
    if let Some(window) = handle.get_webview_window("main") {
        let _ = window.hide();
    }
    app.close(Duration::from_secs(15)).await;
    handle.exit(0);
    Ok(())
}

fn data_folder(handle: &AppHandle) -> anyhow::Result<PathBuf> {
    // For a library on another disk, and for trying things out.
    match std::env::var_os("HUANGNOTES_DATA") {
        Some(folder) => Ok(folder.into()),
        None => Ok(handle.path().app_local_data_dir()?),
    }
}

fn open_library(handle: &AppHandle) -> anyhow::Result<Arc<App>> {
    let data = data_folder(handle)?;
    let setup = Setup {
        library: Options { dir: data.join("library"), device_file: data.join("device.json") },
        secrets: data.join("device"),
        host: Host::Desktop,
        hub: None,
    };
    // The core starts background tasks, which need the runtime around them.
    Ok(tauri::async_runtime::block_on(async { App::open(setup) })?)
}

/// The window as it should look before the interface is drawn: with the theme of
/// the settings, and in the colour of the page instead of a white flash.
fn show(window: &WebviewWindow, app: &App) -> tauri::Result<()> {
    let settings = app.lib.local("interface").ok().flatten().unwrap_or_default();
    window.set_theme(match settings["theme"].as_str() {
        Some("light") => Some(Theme::Light),
        Some("dark") => Some(Theme::Dark),
        _ => None,
    })?;
    let page = if window.theme()? == Theme::Dark { Color(26, 29, 28, 255) } else { Color(242, 244, 243, 255) };
    window.set_background_color(Some(page))?;
    window.show()
}

fn forward_events(handle: AppHandle, app: &Arc<App>) {
    let mut events = app.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    let _ = handle.emit("library", event);
                }
                Err(RecvError::Lagged(_)) => {
                    let _ = handle.emit(
                        "library",
                        serde_json::json!({ "type": "changes", "notes": [], "content": {},
                        "parents": [], "settings": [], "everything": true, "synced": true }),
                    );
                }
                Err(RecvError::Closed) => return,
            }
        }
    });
}

/// Serves pictures, videos and sound as `media://localhost/<hash>?w=<width>`.
async fn media(handle: AppHandle, request: tauri::http::Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let Some(app) = handle.try_state::<Arc<App>>() else {
        return Response::builder()
            .status(StatusCode::SERVICE_UNAVAILABLE)
            .body(Cow::Borrowed(&[][..]))
            .unwrap_or_default();
    };
    let hash = request.uri().path().trim_start_matches('/').to_owned();
    let width = request.uri().query().and_then(|q| q.split('&').find_map(|p| p.strip_prefix("w=")?.parse().ok()));
    let range = request.headers().get("range").and_then(|r| r.to_str().ok());
    app.media(&hash, width, range).await.map(Cow::Owned)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let result = tauri::Builder::default()
        // Two apps on one library would not see each other's changes.
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        // Shown once it is ready, and never in full screen from the start.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() & !StateFlags::VISIBLE & !StateFlags::FULLSCREEN)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("media", |context, request, responder| {
            let handle = context.app_handle().clone();
            tauri::async_runtime::spawn(async move { responder.respond(media(handle, request).await) });
        })
        .invoke_handler(tauri::generate_handler![
            call,
            upload_begin,
            upload_write,
            upload_finish,
            upload_cancel,
            open_folder,
            quit,
            clipper::clipper_status,
            clipper::clipper_set
        ])
        .setup(|tauri| {
            let handle = tauri.handle().clone();
            let app = open_library(&handle)?;
            forward_events(handle.clone(), &app);
            tauri.manage(Clipper::start(app.clone()));
            tauri.manage(app.clone());
            if let Some(window) = tauri.get_webview_window("main") {
                show(&window, &app)?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // The interface saves what is still unsaved and then calls
                // `quit`. If it doesn't answer, the window must close anyway.
                api.prevent_close();
                let handle = window.app_handle().clone();
                let _ = handle.emit("closing", ());
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    let app = handle.state::<Arc<App>>();
                    let _ = quit(handle.clone(), app).await;
                });
            }
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        tracing::error!("HuangNotes couldn't start: {e}");
        std::process::exit(1);
    }
}
