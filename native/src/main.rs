//! The desktop app: a window around the interface, and the core behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipper;
mod crash;
mod desktop;
#[cfg(windows)]
mod drag;
mod frame;
mod habits;
#[cfg(windows)]
mod icon;
mod place;
mod print;
mod scrap;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use futures::channel::mpsc::{UnboundedSender, unbounded};
use huangnotes_app::{App, Host, Setup};
use huangnotes_base::types::{Changes, Event};
use huangnotes_base::ui::STRIP;
use huangnotes_base::{Window, api, testing, window};
use huangnotes_core::Options;
use huangnotes_ui::{Start, leave, root, start};
use rune::{AppHandle, CloseResponse, QuitResponse, Titlebar};
use serde_json::Value;
use tokio::runtime::Runtime;
use tokio::sync::broadcast::error::RecvError;

use desktop::Desktop;
use place::Placement;

/// Names the app to the system, and its folder. The version that was made with Tauri had the
/// same, so its library is opened. A build for trying things out gets another one.
pub const APP_ID: &str = match option_env!("HUANGNOTES_ID") {
    Some(id) => id,
    None => "com.huangfanglong.huangnotes",
};
const SIZE: (f32, f32) = (1320.0, 860.0);
const SMALLEST: (f32, f32) = (400.0, 400.0);

/// Never dropped: at the end of the program its threads are gone already, and waiting for
/// them then would take for ever.
static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn data_folder() -> anyhow::Result<PathBuf> {
    // For a library on another disk, and for trying things out.
    if let Some(folder) = std::env::var_os("HUANGNOTES_DATA") {
        return Ok(folder.into());
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| Some(home()?.join(".local/share")))
    };
    base.map(|base| base.join(APP_ID)).ok_or_else(|| anyhow::anyhow!("This user has no folder for the data of apps."))
}

fn open_library(runtime: &Runtime, data: &std::path::Path) -> anyhow::Result<Arc<App>> {
    let setup = Setup {
        library: Options { dir: data.join("library"), device_file: data.join("device.json") },
        secrets: data.join("device"),
        host: Host::Desktop,
        hub: None,
    };
    // The core starts background tasks, which need the runtime around them.
    Ok(runtime.block_on(async { App::open(setup) })?)
}

/// Hands on what the core tells. Both sides describe it for themselves, as if they were
/// different programs.
fn forward_events(runtime: &Runtime, app: &App, window: UnboundedSender<Event>) {
    let mut events = app.subscribe();
    runtime.spawn(async move {
        loop {
            let event = match events.recv().await {
                Ok(event) => serde_json::to_value(event).and_then(serde_json::from_value),
                // Too much happened to keep up with, so everything is read again.
                Err(RecvError::Lagged(_)) => {
                    Ok(Event::Changes(Changes { everything: true, synced: true, ..Changes::default() }))
                }
                Err(RecvError::Closed) => return,
            };
            match event {
                // The window takes them as long as it is there.
                Ok(event) => drop(window.unbounded_send(event)),
                Err(e) => tracing::warn!("an event of the library makes no sense: {e}"),
            }
        }
    });
}

/// The window saves what is unsaved, and then has the program end.
fn on_close(w: &mut Window, tx: &mut rune::Tx) -> CloseResponse {
    leave(w, tx);
    CloseResponse::Defer
}

fn on_quit(w: &mut Window, tx: &mut rune::Tx) -> QuitResponse {
    leave(w, tx);
    QuitResponse::Defer
}

fn run() -> anyhow::Result<()> {
    rune::set_app_id(APP_ID);
    huangnotes_base::time::follow(habits::read());
    let data = data_folder()?;
    crash::watch(&data);
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    // Two apps on one library would not see each other's changes.
    if !rune::is_headless() && !rune::single_instance(APP_ID) {
        return Ok(());
    }
    let runtime = RUNTIME.get_or_init(|| Runtime::new().expect("a Tokio runtime"));
    let app = open_library(runtime, &data)?;
    let (send, events) = unbounded();
    forward_events(runtime, &app, send);

    // The window should look right before the interface is there.
    let settings = app.lib.local("interface").ok().flatten().unwrap_or_default();
    let dark = match settings.get("theme").and_then(Value::as_str) {
        Some("dark") => Some(true),
        Some("light") => Some(false),
        _ => None,
    };
    let placement = Placement::read(data.join("window.json"));
    let size = placement.size().unwrap_or(SIZE);

    let mut spec = testing::spec(root, SIZE);
    spec.min_size = Some(SMALLEST);
    let mut window = window::app(spec)
        .titlebar(Titlebar::new(STRIP).controls(cfg!(target_os = "macos")))
        .on_placement(place::on_placement)
        .on_close_request(on_close)
        .on_reopen(desktop::on_reopen)
        .on_quit_request(on_quit);
    if let Some(saved) = placement.saved() {
        window = window.window_placement(saved);
    }
    let handle: AppHandle<Window> = window.handle();
    let desktop = Desktop::start(runtime.handle().clone(), app, data, handle.clone());
    let edge = frame::Edge::default();
    let (painted, maximize) = (edge.clone(), edge.maximize.clone());
    window
        .on_window(move |native| edge.attach(native, handle.clone(), dark))
        .init(move || {
            api::connect(Arc::new(desktop));
            let mut w = Window::new(root);
            w.set(placement);
            #[cfg(windows)]
            w.set(drag::outside());
            let themed: huangnotes_ui::Themed = Box::new(move |dark| painted.paint(dark));
            let buttons = !cfg!(target_os = "macos");
            start(&mut w, Start { size, buttons, maximize, dark, themed: Some(themed), events });
            w
        })
        .run();
    Ok(())
}

fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();
    if let Err(e) = run() {
        crash::no_start(&format_args!("{e:#}"));
        tracing::error!("HuangNotes couldn't start: {e}");
        std::process::exit(1);
    }
}
