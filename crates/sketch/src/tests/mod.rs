//! A person in front of an open sketch: presses, drags and keys go through the window.

mod chaos;
mod clip;
mod draw;
mod frames;
mod lines;
mod look;
mod panel;
mod select;
mod texts;
mod views;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Arc;

use huangnotes_base::api::{Core, Done};
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::types::FileInfo;
use huangnotes_base::{CallError, Id, Window, api, tasks, testing, with};
use rune::render::cpu_boot::{CpuPainter, Scene as Drawn, Target};
use rune::{Cx, El, Mods, PhysicalInput, PointerButton, Runtime, el};
use serde_json::{Value, json};

use crate::math::pt;
use crate::state::Sketch;
use crate::view::{key, view};

pub const SIZE: (f32, f32) = (1200.0, 900.0);
/// The hash of the only font in the library consists of this letter.
const FONT: &str = "a";

thread_local! {
    static SHOWN: Cell<Option<Id<Sketch>>> = const { Cell::new(None) };
}

fn root(w: &Window, cx: &mut Cx<Window>) -> El {
    let Some(id) = SHOWN.get() else { return el() };
    el().w_full().h_full().fill(w.theme.page).child(view(id, w, cx)).children(huangnotes_base::ui::overlays(w))
}

/// A library that has some files, and settings of its own in every test.
pub struct Library;

thread_local! {
    static SETTINGS: RefCell<BTreeMap<String, Value>> = const { RefCell::new(BTreeMap::new()) };
}

/// A picture in one colour.
pub fn png(width: u32, height: u32, colour: [u8; 4]) -> Vec<u8> {
    rune::encode_png_rgba8(width, height, &colour.repeat((width * height) as usize)).unwrap()
}

impl Core for Library {
    fn call(&self, command: &str, args: Value, done: Done<Value>) {
        done.send(match command {
            "font.list" => Ok(json!([{ "name": "Candara", "scale": 1.02 }, { "name": "Georgia", "scale": 1.02 }])),
            "font.used" => Ok(json!([])),
            "setting.set" => {
                let (key, value) = (args["key"].as_str().unwrap().to_owned(), args["value"].clone());
                SETTINGS.with_borrow_mut(|all| all.insert(key, value));
                Ok(Value::Null)
            }
            "setting.list" => {
                let begin = args["begin"].as_str().unwrap();
                let there = |(key, value): (&String, &Value)| {
                    (key.starts_with(begin) && !value.is_null()).then(|| json!({ "key": key, "value": value }))
                };
                Ok(SETTINGS.with_borrow(|all| all.iter().filter_map(there).collect()))
            }
            // Both are the same file, which is a font.
            "font.take" => Ok(json!([{ "file": FONT.repeat(64), "weight": [400, 400], "italic": false }])),
            "file.fetch" => Ok(json!({ "hash": "200x100.png", "mime": "image/png" })),
            "file.add" => {
                let path = args["paths"][0].as_str().unwrap_or_default();
                let size = path.rsplit(['/', '\\']).next().unwrap_or_default();
                Ok(json!([{ "hash": size, "mime": "image/png", "name": size }]))
            }
            _ => Err(CallError::new("unknown", format!("Nobody knows {command}."))),
        });
    }

    /// Files are called by their size, such as `480x320.png`.
    fn file(&self, hash: &str, _: Option<u32>, done: Done<Vec<u8>>) {
        if hash == FONT.repeat(64) {
            return done.send(Ok(include_bytes!("../../fonts/liberation-sans.woff2").to_vec()));
        }
        if hash == "halves" {
            // The left half is red, the right one blue.
            let row = [[220, 40, 40, 255].repeat(60), [40, 60, 220, 255].repeat(60)].concat();
            return done.send(Ok(rune::encode_png_rgba8(120, 80, &row.repeat(80)).unwrap()));
        }
        let sides: Vec<u32> = hash.split(['x', '.']).filter_map(|side| side.parse().ok()).collect();
        done.send(match sides[..] {
            [w, h] => Ok(png(w, h, [120, 150, 180, 255])),
            _ => Err(CallError::new("missing", "It isn't here.")),
        });
    }

    fn store(&self, name: &str, bytes: Vec<u8>, done: Done<FileInfo>) {
        let hash = format!("{:064x}", bytes.len());
        let mime = if bytes.starts_with(b"<svg") { "image/svg+xml" } else { "image/png" };
        done.send(Ok(FileInfo { hash, mime: mime.into(), name: name.into(), ..FileInfo::default() }));
    }
}

pub struct Page {
    pub rt: Runtime<Window>,
    pub id: Id<Sketch>,
}

impl Page {
    pub fn new(content: Value) -> Self {
        Self::with(content, false, SIZE)
    }

    pub fn empty() -> Self {
        Self::new(json!({ "type": "sketch", "elements": [] }))
    }

    pub fn with(content: Value, readonly: bool, size: (f32, f32)) -> Self {
        api::connect(Arc::new(Library));
        let rt = testing::open(root, size, |w| SHOWN.set(Some(w.add(Sketch::new(&content, readonly)))));
        let mut page = Self { rt, id: SHOWN.get().unwrap() };
        page.enter();
        page
    }

    pub fn enter(&mut self) {
        let id = self.id;
        tasks::spawn(async move { with(move |_, tx| crate::enter(id, tx)).await });
        testing::settle(&mut self.rt);
    }

    /// Shows another sketch in place of this one, or none.
    pub fn show(&mut self, other: Option<Id<Sketch>>) {
        SHOWN.set(other);
        self.change(|_| {});
    }

    pub fn sketch(&mut self) -> &mut Sketch {
        let id = self.id;
        self.rt.state.get_mut(id).unwrap()
    }

    /// Does something with the window, which is drawn anew then.
    pub fn change(&mut self, work: impl FnOnce(&mut Window) + 'static) {
        tasks::spawn(async move { with(move |w, _| work(w)).await });
        testing::settle(&mut self.rt);
    }

    pub fn dark(&mut self) {
        self.change(|w| w.theme = Theme::new(true, Accent::default()));
    }

    /// Where a place of the sketch is in the window.
    pub fn at(&mut self, x: f64, y: f64) -> (f64, f64) {
        let at = self.sketch().eye.to_screen(pt(x, y));
        (at.x, at.y)
    }

    /// Presses at the first place, goes to the others and lets go at the last. They are
    /// places of the sketch.
    pub fn pointer(&mut self, places: &[(f64, f64)]) {
        testing::wait(&mut self.rt, 1.0);
        let places: Vec<(f64, f64)> = places.iter().map(|(x, y)| self.at(*x, *y)).collect();
        self.press(places[0].0, places[0].1);
        for (x, y) in &places[1..] {
            self.go(*x, *y);
        }
        let (x, y) = places[places.len() - 1];
        self.release(x, y);
    }

    pub fn press(&mut self, x: f64, y: f64) {
        self.rt.pointer_move(x as f32, y as f32);
        self.rt.pointer_down(x as f32, y as f32);
    }

    pub fn go(&mut self, x: f64, y: f64) {
        self.rt.pointer_move(x as f32, y as f32);
        self.rt.frame(0.016);
    }

    pub fn release(&mut self, x: f64, y: f64) {
        self.rt.pointer_up(x as f32, y as f32);
        testing::settle(&mut self.rt);
    }

    /// Drags in some steps, as a hand does.
    pub fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.press(from.0, from.1);
        for step in 1..=4 {
            let part = f64::from(step) / 4.0;
            self.go(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
        }
        self.release(to.0, to.1);
    }

    /// A single click, a while after the one before.
    pub fn click(&mut self, x: f64, y: f64) {
        testing::wait(&mut self.rt, 1.0);
        self.press(x, y);
        self.release(x, y);
    }

    pub fn double_click(&mut self, x: f64, y: f64) {
        self.click(x, y);
        self.press(x, y);
        self.release(x, y);
    }

    /// Holds keys down until `hold` says otherwise.
    pub fn hold(&mut self, shift: bool, command: bool, alt: bool) {
        let mods = Mods { shift, cmd: command, ctrl: command, alt, ..Mods::default() };
        self.rt.physical_input(PhysicalInput::Modifiers(mods));
        self.rt.frame(0.016);
    }

    pub fn key(&mut self, shortcut: &str) {
        testing::press(&mut self.rt, shortcut);
        testing::settle(&mut self.rt);
    }

    pub fn write(&mut self, words: &str) {
        testing::write(&mut self.rt, words);
        testing::settle(&mut self.rt);
    }

    /// Presses a button of the sketch by its key.
    pub fn button(&mut self, name: &str) {
        let key = key(self.id, name);
        assert!(self.rt.find(&key).is_some(), "there is no {name}: {:?}", testing::keys(&self.rt));
        testing::click(&mut self.rt, &key);
        testing::settle(&mut self.rt);
    }

    /// Where an element of the sketch is in the window.
    pub fn rect(&self, name: &str) -> [f32; 4] {
        let key = key(self.id, name);
        self.rt.elements().into_iter().find(|one| one.key.as_ref() == Some(&key)).unwrap().rect
    }

    pub fn has(&mut self, name: &str) -> bool {
        let key = key(self.id, name);
        self.rt.find(&key).is_some()
    }

    pub fn middle_drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.rt.pointer_move(from.0 as f32, from.1 as f32);
        self.rt.button_down(from.0 as f32, from.1 as f32, PointerButton::Middle);
        self.go(to.0, to.1);
        self.rt.button_up(to.0 as f32, to.1 as f32, PointerButton::Middle);
        testing::settle(&mut self.rt);
    }

    pub fn menu(&mut self, x: f64, y: f64) {
        self.rt.pointer_move(x as f32, y as f32);
        self.rt.secondary_down(x as f32, y as f32);
        self.rt.secondary_up(x as f32, y as f32);
        testing::settle(&mut self.rt);
    }

    /// Chooses an item of the menu that is open.
    pub fn choose(&mut self, label: &str) {
        let menu = self.rt.state.menu.as_ref().expect("a menu is open");
        let at = menu.labels().iter().position(|one| *one == label);
        let at = at.unwrap_or_else(|| panic!("{label} isn't in {:?}", menu.labels()));
        // In a menu that was gone into, the first item is marked already.
        let inner = self.rt.find("menu-up").is_some();
        for _ in 0..at + usize::from(!inner) {
            testing::press(&mut self.rt, "ArrowDown");
        }
        testing::press(&mut self.rt, "Enter");
        testing::settle(&mut self.rt);
    }

    pub fn elements(&mut self) -> Vec<Value> {
        self.sketch().read()["elements"].as_array().unwrap().clone()
    }

    pub fn picked(&mut self) -> Vec<String> {
        self.sketch().chosen().iter().map(|one| one.id.to_string()).collect()
    }

    /// Paints the window into a file of the folder in `SNAP`, for looking at it.
    pub fn snap(&mut self, name: &str) {
        let Ok(folder) = std::env::var("SNAP") else { return };
        let [width, height] = self.rt.elements()[0].rect[2..] else { return };
        let size = (width as u32, height as u32);
        for _ in 0..3 {
            self.rt.frame(0.2);
        }
        let mut painter = CpuPainter::new(4);
        let mut pixels = vec![0u8; size.0 as usize * size.1 as usize * 4];
        painter.fill_masks(&mut self.rt.text.atlas);
        let nodes = self.rt.spatial_nodes().to_vec();
        let scene = Drawn::new(&self.rt.instances, &self.rt.text.atlas, &self.rt.images, size, self.rt.clear_color());
        let scene = scene.spatial_nodes(&nodes).lcd(false).degraded(true);
        painter.paint(&scene, &mut Target::new(&mut pixels, size.0, size.1)).unwrap();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let file = rune::encode_png_rgba8(size.0, size.1, &pixels).unwrap();
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.png")), file).unwrap();
    }
}

/// Where it is, and how large.
pub fn frame_of(one: &Value) -> [f64; 4] {
    ["x", "y", "width", "height"].map(|name| (one[name].as_f64().unwrap() * 100.0).round() / 100.0)
}
