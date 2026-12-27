//! A sheet on screen, used with a pointer and keys as a person would.
#![allow(dead_code)] // Not every test needs all of it.

use huangnotes_base::testing::{self, settle, wait};
use huangnotes_base::ui::overlays;
use huangnotes_base::{Id, Window};
use huangnotes_sheet::{Sheet, enter, view};
use rune::clipboard::MemoryClipboard;
use rune::{Cx, El, ElementInfo, Key, KeyEvent, Mods, PhysicalInput, Runtime, TextEdit, el};
use serde_json::{Value, json};

pub struct Shown(pub Id<Sheet>);
/// A field outside of the sheet, for the focus to go to.
struct Other(TextEdit);
/// Another page is on screen instead of the sheet.
pub struct Hidden(pub bool);
/// The part of the page that the sheet is in.
pub struct Pane(pub &'static str);
/// The keys that the sheet left to the app.
#[derive(Default)]
pub struct Heard(pub Vec<Key>);

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    let other = rune::text_input(&w.the::<Other>().0, rune::TextStyle::new(14.0, 400.0))
        .key("other")
        .label("Other")
        .single_line()
        .h(20.0)
        .w_full()
        .on_edit(|w: &mut Window| &mut w.the_mut::<Other>().0);
    let hidden = w.has::<Hidden>() && w.the::<Hidden>().0;
    let shown = (w.has::<Shown>() && !hidden).then(|| view(w.the::<Shown>().0, w, cx));
    let pane = rune::col().key(w.the::<Pane>().0).w_full().grow(1.0).min_h(0.0).children(shown);
    let all = rune::col().w_full().h_full().child(other).child(pane);
    el().w_full().h_full().child(all).children(overlays(w))
}

pub struct Screen {
    pub rt: Runtime<Window>,
    pub id: Id<Sheet>,
    pub clipboard: MemoryClipboard,
}

/// Cells written as text, or as they are stored.
pub fn sheet(cells: Value, more: Value) -> Value {
    let mut content = more;
    let named = cells
        .as_object()
        .expect("cells by name")
        .iter()
        .map(|(name, cell)| (name.clone(), if cell.is_string() { json!({ "v": cell }) } else { cell.clone() }));
    content["cells"] = Value::Object(named.collect());
    content
}

pub fn open(cells: Value) -> Screen {
    open_with(&sheet(cells, json!({})), false, (1000.0, 600.0))
}

/// Opens a sheet and gives it the keys.
pub fn open_with(content: &Value, readonly: bool, size: (f32, f32)) -> Screen {
    let mut rt = testing::open(page, size, |w| {
        let id = w.add(Sheet::new(content, readonly));
        w.set(Shown(id));
        w.set(Other(TextEdit::default()));
        w.set(Heard::default());
        w.set(Pane("left"));
        w.keys = Some(|w, event, _| {
            w.the_mut::<Heard>().0.push(event.key.clone());
            false
        });
    });
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    // Whenever a row isn't built again, this builds it all the same and compares the two.
    rt.verify_memos(rune::memo::MemoVerifyMode::STRICT);
    let id = rt.state.the::<Shown>().0;
    rt.update(|_, tx| enter(id, tx));
    settle(&mut rt);
    Screen { rt, id, clipboard }
}

impl Screen {
    pub fn press(&mut self, keys: &[&str]) {
        for key in keys {
            testing::press(&mut self.rt, key);
        }
    }

    pub fn write(&mut self, text: &str) {
        testing::write(&mut self.rt, text);
    }

    /// Lets time go by, so that the next press begins anew.
    pub fn rest(&mut self) {
        wait(&mut self.rt, 0.6);
    }

    /// The element with this key that is on screen.
    pub fn part(&self, key: &str) -> Option<ElementInfo> {
        self.rt.elements().into_iter().find(|part| part.key.as_deref() == Some(key))
    }

    pub fn has(&self, key: &str) -> bool {
        self.part(key).is_some()
    }

    /// Where something is: its left and top edge, its width and height.
    pub fn place(&self, key: &str) -> [f32; 4] {
        self.part(key).unwrap_or_else(|| panic!("nothing is called {key}")).rect
    }

    pub fn middle(&self, key: &str) -> (f32, f32) {
        let [x, y, width, height] = self.place(key);
        (x + width / 2.0, y + height / 2.0)
    }

    pub fn hold(&mut self, mods: Mods) {
        self.rt.physical_input(PhysicalInput::Modifiers(mods));
    }

    pub fn down(&mut self, (x, y): (f32, f32)) {
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        settle(&mut self.rt);
    }

    pub fn move_to(&mut self, (x, y): (f32, f32)) {
        self.rt.pointer_move(x, y);
        settle(&mut self.rt);
    }

    pub fn up(&mut self, (x, y): (f32, f32)) {
        self.rt.pointer_up(x, y);
        settle(&mut self.rt);
    }

    pub fn click_at(&mut self, at: (f32, f32)) {
        self.down(at);
        self.up(at);
    }

    pub fn click(&mut self, key: &str) {
        self.click_at(self.middle(key));
        self.rest();
    }

    pub fn double_click(&mut self, key: &str) {
        let at = self.middle(key);
        self.click_at(at);
        self.click_at(at);
        self.rest();
    }

    pub fn right_click(&mut self, key: &str) {
        let (x, y) = self.middle(key);
        self.rt.pointer_move(x, y);
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        settle(&mut self.rt);
    }

    /// Presses at one point and lets go at another.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.down(from);
        self.move_to(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
        self.move_to(to);
        self.up(to);
        self.rest();
    }

    pub fn drag_between(&mut self, from: &str, to: &str) {
        self.drag(self.middle(from), self.middle(to));
    }

    /// Chooses an entry of the menu that is open, one after the other for menus inside.
    pub fn choose(&mut self, labels: &[&str]) {
        for label in labels {
            let is_it = |part: &ElementInfo| part.role.starts_with("menuitem") && part.label.as_deref() == Some(*label);
            let found = self.rt.elements().into_iter().find(is_it);
            let [x, y, width, height] = found.unwrap_or_else(|| panic!("no entry {label} in {:?}", self.menu())).rect;
            self.click_at((x + width / 2.0, y + height / 2.0));
        }
        settle(&mut self.rt);
    }

    /// The entries of the menu that is open.
    pub fn menu(&self) -> Vec<String> {
        let menu = self.rt.state.menu.as_ref();
        menu.map(|menu| menu.labels().into_iter().map(str::to_owned).collect()).unwrap_or_default()
    }

    /// The words on screen in the element with this key and in all below it.
    pub fn words(&self, key: &str) -> String {
        let Some(part) = self.part(key) else { return format!("nothing is called {key}") };
        let inside = format!("{}/", part.path);
        let all = self.rt.elements().into_iter().filter(|own| own.path == part.path || own.path.starts_with(&inside));
        all.filter_map(|own| own.text).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// What cells show, from left to right.
    pub fn shown(&self, cells: &[&str]) -> Vec<String> {
        cells.iter().map(|cell| self.words(cell)).collect()
    }

    /// The name box: which cells are selected.
    pub fn name(&self) -> String {
        self.words(&format!("name-{}", self.id.number()))
    }

    /// What the bar says that a cell holds.
    pub fn bar(&self) -> String {
        self.words(&format!("bar-field-{}", self.id.number()))
    }

    /// The text that is being typed over a cell.
    pub fn entry(&self) -> String {
        self.words(&format!("cell-field-{}", self.id.number()))
    }

    pub fn content(&self) -> Value {
        self.rt.state.get(self.id).expect("the sheet is open").read()
    }

    /// What is stored in the cells.
    pub fn cells(&self) -> Value {
        self.content()["cells"].clone()
    }

    pub fn edits(&self) -> u64 {
        self.rt.state.get(self.id).expect("the sheet is open").edits()
    }

    /// The text on the clipboard.
    pub fn copied(&self) -> String {
        self.clipboard.text().map(|text| text.to_string()).unwrap_or_default()
    }

    /// Whether the cells have the keys.
    pub fn is_focused(&self) -> bool {
        self.part(&format!("cell-field-{}", self.id.number())).is_some_and(|field| field.focused)
    }

    pub fn key(&mut self, event: KeyEvent) {
        self.rt.key(event);
        settle(&mut self.rt);
    }
}

/// Holds Shift, for `Screen::hold`.
pub const SHIFT: Mods = Mods { shift: true, ..Mods::NONE };
pub const CTRL: Mods = Mods { cmd: true, ctrl: true, ..Mods::NONE };
