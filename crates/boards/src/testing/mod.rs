//! What the tests of all boards share: a window with one of them, and hands to use it.

pub mod library;
pub mod png;

use huangnotes_base::Window;
use huangnotes_base::testing::{self, settle, wait};
use huangnotes_base::ui::menu::Menu;
use rune::{ElementInfo, Key, MagnifyEvent, Mods, PhysicalInput, Runtime, WheelEvent};

use crate::Host;

/// What led out of the board.
#[derive(Default)]
struct Log(Vec<String>);

/// What the tree would hand over when lines of it are dragged.
#[derive(Clone)]
pub struct Notes(pub Vec<String>);

/// Opens a window. `begin` puts the board into it.
pub fn open(root: huangnotes_base::window::Root, begin: impl FnOnce(&mut Window)) -> Runtime<Window> {
    let mut rt = testing::open(root, (1000.0, 700.0), |w| {
        w.set(Log::default());
        let host = Host::new(
            |w, note, place, _| w.the_mut::<Log>().0.push(format!("{note} {place:?}")),
            |w, note, _| w.the_mut::<Log>().0.push(format!("{note} in the middle")),
        );
        w.set(host.dragged(|payload| payload.downcast_ref::<Notes>().map(|notes| notes.0.clone()).unwrap_or_default()));
        // What the whole window would do with a key that nobody else takes.
        w.keys = Some(|w, event, _| {
            let escape = event.key == Key::Escape;
            if escape {
                w.the_mut::<Log>().0.push("Escape".into());
            }
            escape
        });
        begin(w);
    });
    wait(&mut rt, 0.5);
    rt
}

/// What led out of the board since the last time.
pub fn left(rt: &mut Runtime<Window>) -> Vec<String> {
    std::mem::take(&mut rt.state.the_mut::<Log>().0)
}

pub fn element(rt: &Runtime<Window>, key: &str) -> ElementInfo {
    let found = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting);
    found.unwrap_or_else(|| panic!("nothing is called {key}; there are {}", testing::keys(rt).join(" ")))
}

pub fn there(rt: &Runtime<Window>, key: &str) -> bool {
    rt.find(key).is_some()
}

/// The middle of an element in the window.
pub fn at(rt: &Runtime<Window>, key: &str) -> (f32, f32) {
    let [x, y, w, h] = element(rt, key).rect;
    (x + w / 2.0, y + h / 2.0)
}

pub fn press_at(rt: &mut Runtime<Window>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Two presses in the same place, right after each other.
pub fn double_press_at(rt: &mut Runtime<Window>, at: (f32, f32)) {
    press_at(rt, at);
    press_at(rt, at);
}

pub fn right_press_at(rt: &mut Runtime<Window>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    settle(rt);
}

/// Takes hold of something and moves it without letting go.
pub fn pull(rt: &mut Runtime<Window>, from: (f32, f32), to: (f32, f32)) {
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    for step in 1..=5 {
        let part = step as f32 / 5.0;
        rt.pointer_move(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
        rt.frame(1.0 / 60.0);
    }
}

/// Pulls something somewhere, lets go, and waits until everything is at rest.
pub fn drag(rt: &mut Runtime<Window>, from: (f32, f32), to: (f32, f32)) {
    pull(rt, from, to);
    rt.pointer_up(to.0, to.1);
    wait(rt, 0.5);
}

pub const NONE: Mods = Mods::NONE;
pub const SHIFT: Mods = Mods { shift: true, ..NONE };
pub const ALT: Mods = Mods { alt: true, ..NONE };

/// Holds keys down until the next call.
pub fn hold(rt: &mut Runtime<Window>, mods: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(mods));
    rt.frame(0.0);
}

pub fn wheel(rt: &mut Runtime<Window>, (x, y): (f32, f32), dx: f32, dy: f32) {
    rt.wheel_event(WheelEvent::new(dx, dy).at(x, y));
    settle(rt);
}

/// A wheel turned by so many notches with Control held, as a window hands it on.
pub fn zoom_wheel(rt: &mut Runtime<Window>, (x, y): (f32, f32), ticks: f32) {
    rt.magnify_event(MagnifyEvent::new(1.2_f32.powf(ticks) - 1.0).at(x, y).wheel(true).ticks(Some(ticks)));
    settle(rt);
}

pub fn copied(rt: &mut Runtime<Window>) -> Option<String> {
    rt.take_copy_request().map(|write| write.content().text().to_owned())
}

pub fn paste(rt: &mut Runtime<Window>, text: &str) {
    rt.paste(text);
    wait(rt, 0.5);
}

pub fn menu(rt: &Runtime<Window>) -> Vec<&str> {
    rt.state.menu.as_ref().map(Menu::labels).unwrap_or_default()
}

/// Chooses an item of the open menu by what it says.
pub fn choose(rt: &mut Runtime<Window>, label: &str) {
    let found = rt
        .elements()
        .into_iter()
        .find(|e| e.label.as_deref() == Some(label) && e.key.as_ref().is_some_and(|key| key.starts_with("menu-")));
    let key = found.unwrap_or_else(|| panic!("the menu has only {:?}", menu(rt))).key.unwrap();
    testing::click(rt, &key);
    wait(rt, 0.5);
}

pub fn focused(rt: &Runtime<Window>) -> Option<String> {
    rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key)
}

/// Whether two numbers are about the same.
pub fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}
