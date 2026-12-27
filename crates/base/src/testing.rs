//! A window that nobody sees, for tests and pictures.

use std::time::{Duration, Instant};

use rune::{AppSpec, Env, Key, KeyEvent, Mods, Runtime};

use crate::window::{Root, Window};
use crate::{fonts, tasks, window};

/// What a window needs, also the real one.
pub fn spec(root: Root, size: (f32, f32)) -> AppSpec<Window> {
    AppSpec {
        setup: Some(|_, waker| {
            fonts::register();
            fonts::load("Archivo SemiBold");
            fonts::attach(waker.clone());
            tasks::attach(waker);
        }),
        poll: Some(window::poll),
        on_key: Some(window::on_key),
        families: ("Archivo SemiBold, Segoe UI", "Cascadia Code, Consolas"),
        ..AppSpec::new("HuangNotes", size, Window::default, window::view)
    }
    .root(root)
}

trait WithRoot {
    fn root(self, root: Root) -> Self;
}
impl WithRoot for AppSpec<Window> {
    fn root(self, root: Root) -> Self {
        ROOT.set(Some(root));
        Self { init: || Window::new(ROOT.get().expect("just set")), ..self }
    }
}
thread_local! {
    static ROOT: std::cell::Cell<Option<Root>> = const { std::cell::Cell::new(None) };
}

/// Opens it and hands over its state before the first frame.
pub fn open(root: Root, size: (f32, f32), begin: impl FnOnce(&mut Window)) -> Runtime<Window> {
    let mut rt = window::app(spec(root, size)).headless_runtime(size, Env { system_dark: false, scale: 1.0 });
    begin(&mut rt.state);
    settle(&mut rt);
    rt
}

/// Lets everything come to rest that was started, except what waits for the clock.
pub fn settle(rt: &mut Runtime<Window>) {
    let start = Instant::now();
    rt.frame(0.0);
    while tasks::busy() {
        assert!(start.elapsed() < Duration::from_secs(20), "something doesn't come to an end");
        std::thread::sleep(Duration::from_millis(1));
        rt.frame(0.0);
    }
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
}

/// Lets time go by.
pub fn wait(rt: &mut Runtime<Window>, seconds: f64) {
    let frames = (seconds * 20.0).ceil() as usize;
    for _ in 0..frames {
        rt.frame(seconds / frames as f64);
    }
    settle(rt);
}

/// Presses a key written like a shortcut, such as `Mod+Shift+K` or `ArrowDown`.
pub fn press(rt: &mut Runtime<Window>, shortcut: &str) {
    rt.key(key(shortcut));
    settle(rt);
}

/// What the window hears of such a key.
pub fn key(shortcut: &str) -> KeyEvent {
    let mut held: Vec<&str> = shortcut.split('+').collect();
    let name = held.pop().unwrap_or_default();
    let has = |name| held.contains(&name);
    let mods = Mods {
        cmd: has("Mod"),
        shift: has("Shift"),
        alt: has("Alt"),
        ctrl: has("Mod") && !cfg!(target_os = "macos"),
        ..Mods::default()
    };
    let key = match name {
        "Enter" => Key::Enter,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Escape" => Key::Escape,
        "Tab" => Key::Tab,
        "Space" => Key::Text(" ".into()),
        _ if name.len() > 1 && name.starts_with('F') => Key::Function(name[1..].parse().expect("a function key")),
        _ if mods.cmd => Key::Command(name.to_lowercase().chars().next().expect("a letter")),
        _ => Key::Text(name.into()),
    };
    KeyEvent { key, mods }
}

/// Types letter by letter.
pub fn write(rt: &mut Runtime<Window>, text: &str) {
    for letter in text.chars() {
        rt.key(KeyEvent { key: Key::Text(letter.into()), mods: Mods::default() });
        rt.frame(1.0 / 60.0);
    }
    settle(rt);
}

/// Presses the element with this key.
pub fn click(rt: &mut Runtime<Window>, key: &str) {
    assert!(rt.find(key).is_some(), "nothing is called {key}; there are {}", keys(rt).join(" "));
    rt.click(key);
    settle(rt);
}

pub fn keys(rt: &Runtime<Window>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.key).collect()
}

/// All words on screen, from top to bottom.
pub fn words(rt: &Runtime<Window>) -> String {
    rt.elements().into_iter().filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}
