//! A menu at a control or at the pointer. There is one for the whole window.

use std::rc::Rc;

use rune::text::measure;
use rune::{Align, Color, El, Key, KeyEvent, Side, Tx, col, el, row, text};

use crate::Window;
use crate::fonts::{NORMAL, STRONG, T1, T3, ui};
use crate::icons::glyph;
use crate::theme::Theme;
use crate::ui::bars::within;
use crate::ui::toast::Run;
use crate::ui::{R2, floating, keys, line, pointed};

#[derive(Clone, Default)]
pub struct Item {
    pub label: String,
    pub icon: Option<String>,
    pub shortcut: Option<String>,
    pub checked: Option<bool>,
    pub danger: bool,
    pub disabled: bool,
    pub run: Option<Run>,
    pub items: Vec<Entry>,
}

#[derive(Clone)]
pub enum Entry {
    Item(Item),
    Line,
    Heading(String),
}

impl From<Item> for Entry {
    fn from(item: Item) -> Self {
        Self::Item(item)
    }
}

impl Item {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), ..Self::default() }
    }
    pub fn icon(mut self, icon: &str) -> Self {
        self.icon = Some(icon.into());
        self
    }
    pub fn shortcut(mut self, shortcut: Option<&str>) -> Self {
        self.shortcut = shortcut.map(Into::into);
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn off(mut self, off: bool) -> Self {
        self.disabled = off;
        self
    }
    pub fn run(mut self, run: impl Fn(&mut Window, &mut Tx) + 'static) -> Self {
        self.run = Some(Rc::new(run));
        self
    }
    pub fn items(mut self, items: Vec<Entry>) -> Self {
        self.items = items;
        self
    }
}

/// Where a menu opens.
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    /// In the window.
    Point(f32, f32),
    /// Below a control, along its left or its right edge.
    Below(String),
    BelowRight(String),
}

pub struct Menu {
    entries: Vec<Entry>,
    at: At,
    /// The items that were gone into.
    path: Vec<usize>,
    cursor: Option<usize>,
    /// What had the focus before.
    back: Option<String>,
}

impl Menu {
    fn shown(&self) -> &[Entry] {
        self.path.iter().fold(&self.entries[..], |entries, at| match &entries[*at] {
            Entry::Item(item) => &item.items,
            _ => entries,
        })
    }

    fn heading(&self) -> Option<&str> {
        let (last, before) = self.path.split_last()?;
        let entries = before.iter().fold(&self.entries[..], |entries, at| {
            if let Entry::Item(item) = &entries[*at] { &item.items } else { entries }
        });
        if let Entry::Item(item) = &entries[*last] { Some(&item.label) } else { None }
    }

    /// The places the arrow keys go to.
    fn stops(&self) -> Vec<usize> {
        let usable = |entry: &Entry| matches!(entry, Entry::Item(item) if !item.disabled);
        self.shown().iter().enumerate().filter(|(_, entry)| usable(entry)).map(|(at, _)| at).collect()
    }

    /// For tests, and for what reads the window aloud.
    pub fn labels(&self) -> Vec<&str> {
        self.shown()
            .iter()
            .filter_map(|entry| if let Entry::Item(item) = entry { Some(&item.label[..]) } else { None })
            .collect()
    }
}

impl Window {
    pub fn open_menu(&mut self, at: At, entries: Vec<Entry>, tx: &mut Tx) {
        self.menu = Some(Menu { entries, at, path: Vec::new(), cursor: None, back: tx.focused_path().map(Into::into) });
        tx.focus_when_shown("menu", false);
    }

    /// The same, but once the menu closes the keys go to the element with this key instead of
    /// the one that had them before.
    pub fn open_menu_for(&mut self, back: impl Into<String>, at: At, entries: Vec<Entry>, tx: &mut Tx) {
        self.open_menu(at, entries, tx);
        if let Some(menu) = &mut self.menu {
            menu.back = Some(back.into());
        }
    }

    pub fn close_menu(&mut self, tx: &mut Tx) {
        if let Some(menu) = self.menu.take()
            && let Some(back) = menu.back
        {
            tx.focus(back, false);
        }
    }
}

fn choose(w: &mut Window, at: usize, tx: &mut Tx) {
    let Some(menu) = &mut w.menu else { return };
    let Some(Entry::Item(item)) = menu.shown().get(at) else { return };
    if item.disabled {
        return;
    }
    if !item.items.is_empty() {
        menu.path.push(at);
        menu.cursor = menu.stops().first().copied();
        return;
    }
    let run = item.run.clone();
    w.close_menu(tx);
    if let Some(run) = run {
        run(w, tx);
    }
}

fn up(w: &mut Window) {
    if let Some(menu) = &mut w.menu {
        menu.cursor = menu.path.pop();
    }
}

fn on_key(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(menu) = &mut w.menu else { return false };
    let stops = menu.stops();
    let now = menu.cursor.and_then(|at| stops.iter().position(|stop| *stop == at));
    let last = stops.len().saturating_sub(1);
    let to = match &event.key {
        Key::Down => now.map_or(0, |at| if at == last { 0 } else { at + 1 }),
        Key::Up => now.map_or(last, |at| at.checked_sub(1).unwrap_or(last)),
        Key::Home => 0,
        Key::End => last,
        Key::Escape | Key::Tab => {
            w.close_menu(tx);
            return true;
        }
        Key::Left if !menu.path.is_empty() => {
            up(w);
            return true;
        }
        Key::Enter | Key::Right => {
            if let Some(at) = menu.cursor {
                let deeper = matches!(menu.shown().get(at), Some(Entry::Item(item)) if !item.items.is_empty());
                if event.key == Key::Enter || deeper {
                    choose(w, at, tx);
                }
            }
            return true;
        }
        Key::Text(letter) if letter == " " => {
            if let Some(at) = menu.cursor {
                choose(w, at, tx);
            }
            return true;
        }
        Key::Text(letter) => {
            let starts = |at: &usize| matches!(&menu.shown()[*at], Entry::Item(item) if item.label.to_lowercase().starts_with(&letter.to_lowercase()));
            let after = now.map_or(0, |at| at + 1);
            match (0..stops.len()).map(|i| (after + i) % stops.len()).find(|at| starts(&stops[*at])) {
                Some(at) => at,
                None => return true,
            }
        }
        _ => return true,
    };
    menu.cursor = stops.get(to).copied();
    true
}

pub(super) fn view(t: &Theme, w: &Window) -> Option<El> {
    let menu = w.menu.as_ref()?;
    let mut list = col().w_full().padding(4.0);
    if let Some(label) = menu.heading() {
        let back = row()
            .key("menu-up")
            .role("menuitem")
            .label(label.to_owned())
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(9.0)
            .items_center()
            .radius(R2);
        let back = back.hover_fill(t.tint).on_press(|w: &mut Window| up(w));
        let words = text(label.to_owned()).font(ui(T3, STRONG)).color(t.ink).truncate().a11y_hidden();
        list = list
            .child(back.child(glyph("caret-left", 15.0, t.ink_2)).child(words))
            .child(el().w_full().px(8.0).py(4.0).child(line(t)));
    }
    for (at, entry) in menu.shown().iter().enumerate() {
        list = list.child(match entry {
            Entry::Line => el().w_full().px(8.0).py(4.0).child(line(t)),
            Entry::Heading(words) => text(words.clone()).font(ui(T1, STRONG)).color(t.ink_3).px(9.0).pt(7.0).pb(3.0),
            Entry::Item(item) => one(t, item, at, menu.cursor == Some(at)),
        });
    }
    let wide = menu
        .shown()
        .iter()
        .map(room)
        .fold(0.0, f32::max)
        .max(menu.heading().map_or(0.0, |label| wide(label, T3) + 40.0));
    let place = col().key("menu").role("menu").w((wide + 8.0).ceil().clamp(208.0, 340.0));
    let panel = floating(t, within(t, "menu-list", place, list));
    let panel = panel
        .focusable(true)
        .no_focus_ring()
        .on_key(on_key)
        .modal_tx(true, |w: &mut Window, tx: &mut Tx| w.close_menu(tx));
    Some(match &menu.at {
        At::Point(x, y) => panel.anchored_rect_fit([*x, *y, 0.0, 0.0], Side::Bottom, Align::Start, 0.0),
        At::Below(key) => panel.anchored_fit(key.clone(), Side::Bottom, Align::Start, 4.0),
        At::BelowRight(key) => panel.anchored_fit(key.clone(), Side::Bottom, Align::End, 4.0),
    })
}

fn wide(words: &str, size: f32) -> f32 {
    measure(words, &[], ui(size, NORMAL), None).0
}

/// How wide a line has to be so that nothing of it is cut off.
fn room(entry: &Entry) -> f32 {
    match entry {
        Entry::Line => 0.0,
        Entry::Heading(words) => wide(words, T1) + 18.0,
        Entry::Item(item) => {
            let shortcut = item.shortcut.as_ref().map_or(0.0, |shortcut| wide(&keys::write(shortcut), T1) + 9.0);
            let deeper = if item.items.is_empty() { 0.0 } else { 22.0 };
            wide(&item.label, T3) + shortcut + deeper + 42.0
        }
    }
}

fn one(t: &Theme, item: &Item, at: usize, on: bool) -> El {
    let ink = if item.danger { t.bad } else { t.ink };
    let sign = if item.danger { t.bad } else { t.ink_2 };
    let ground = match (on, item.danger) {
        (true, true) => t.bad_tint,
        (true, false) => t.tint,
        _ => Color::TRANSPARENT,
    };
    let role = if item.checked.is_some() { "menuitemcheckbox" } else { "menuitem" };
    let mut line = row()
        .key(format!("menu-{at}"))
        .role(role)
        .label(item.label.clone())
        .w_full()
        .h(30.0)
        .pl(7.0)
        .pr(9.0)
        .gap(9.0)
        .items_center();
    line = line.radius(R2).fill(ground);
    if let Some(checked) = item.checked {
        line = line.checked(checked);
    }
    let icon = if item.checked == Some(true) { Some("check") } else { item.icon.as_deref() };
    line = line.child(el().size(16.0, 16.0).children(icon.map(|name| glyph(name, 16.0, sign))));
    line = line.child(text(item.label.clone()).font(ui(T3, NORMAL)).color(ink).truncate().grow(1.0).a11y_hidden());
    if let Some(shortcut) = &item.shortcut {
        line = line.child(text(keys::write(shortcut)).font(ui(T1, NORMAL)).color(t.ink_3).a11y_hidden());
    }
    if !item.items.is_empty() {
        line = line.child(glyph("caret-right", 13.0, sign));
    }
    if item.disabled {
        return line.opacity(0.45).disabled(true);
    }
    let line = pointed(line, on, move |w: &mut Window, _: &mut Tx| {
        if let Some(menu) = &mut w.menu {
            menu.cursor = Some(at);
        }
    });
    line.on_press(move |w: &mut Window, tx: &mut Tx| choose(w, at, tx))
}
