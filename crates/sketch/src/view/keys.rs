//! What keys do in a sketch. They are those of Excalidraw.

use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::keys::matches;
use huangnotes_base::{Id, Window, attempt, with};
use rune::{Key, KeyEvent, Tx};

use super::colours::For;
use super::{Open, act, key};
use crate::arrange::Side;
use crate::clipboard;
use crate::gesture::Keys;
use crate::math::pt;
use crate::state::{GRID, Sketch};
use crate::style::Change;
use crate::tool::{ArrowKind, Tool};

pub const ZOOM_STEP: f64 = 0.1;

/// Keys while a text is written. The field gets all others.
pub fn on_text_key(id: Id<Sketch>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mut taken = true;
    act(id, w, tx, |sketch, _, tx| {
        let is = |shortcut: &str| matches(event, shortcut);
        if is("Escape") || is("Mod+Enter") {
            sketch.end_writing(true);
            tx.focus(key(id, "canvas"), false);
        } else if is("Tab") || is("Mod+]") {
            sketch.indent(false);
        } else if is("Shift+Tab") || is("Mod+[") {
            sketch.indent(true);
        } else if let Some(larger) = font_step(event) {
            sketch.restyle(&Change::FontStep(larger));
        } else if !zoom(sketch, event) {
            taken = false;
        }
    });
    taken
}

/// Whether letters are to become larger or smaller.
fn font_step(event: &KeyEvent) -> Option<bool> {
    let held = event.mods.cmd && event.mods.shift;
    match &event.key {
        Key::Command('>' | '.') if held => Some(true),
        Key::Command('<' | ',') if held => Some(false),
        _ => None,
    }
}

fn zoom(sketch: &mut Sketch, event: &KeyEvent) -> bool {
    let shift_digit = |digit: char, sign: &[char]| {
        event.mods.shift && !event.mods.cmd && !event.mods.alt && {
            let Key::Text(text) = &event.key else { return false };
            text.chars().eq([digit]) || text.chars().next().is_some_and(|c| sign.contains(&c))
        }
    };
    match &event.key {
        Key::Command('=' | '+') => sketch.zoom_step(true),
        Key::Command('-' | '_') => sketch.zoom_step(false),
        Key::Command('0') if !event.mods.shift => sketch.zoom_plain(),
        _ if shift_digit('1', &['!']) => sketch.zoom_to_fit(false, 1.0),
        _ if shift_digit('2', &['@', '"']) => sketch.zoom_to_fit(true, 1.0),
        _ if shift_digit('3', &['#', '§', '£']) => sketch.zoom_to_fit(true, crate::state::MOST_ZOOM),
        _ => return false,
    }
    true
}

impl Sketch {
    pub(crate) fn zoom_step(&mut self, closer: bool) {
        let (width, height) = self.room.unwrap_or_default();
        let by = if closer { ZOOM_STEP } else { -ZOOM_STEP };
        let next = ((self.eye.zoom + by) * 100.0).round() / 100.0;
        self.zoom_at(next, pt(width / 2.0, height / 2.0));
    }

    pub(crate) fn zoom_plain(&mut self) {
        let (width, height) = self.room.unwrap_or_default();
        self.zoom_at(1.0, pt(width / 2.0, height / 2.0));
    }

    /// Chooses what to draw with.
    pub(crate) fn choose_tool(&mut self, tool: Tool) {
        if self.multi.is_some() {
            self.finish_line(false, Keys::default());
        }
        if self.writing.is_some() {
            self.finish_writing();
        }
        if tool == Tool::Arrow && self.tool == Tool::Arrow {
            // Once more, and arrows go another way.
            self.style.arrow = match self.style.arrow {
                ArrowKind::Sharp => ArrowKind::Round,
                ArrowKind::Round => ArrowKind::Elbow,
                ArrowKind::Elbow => ArrowKind::Sharp,
            };
        }
        self.finish_cropping();
        self.suggested.clear();
        self.guides.clear();
        self.close();
        if tool != Tool::Select && tool != Tool::Hand {
            self.pick_nothing();
        }
        if let Some(id) = self.in_hand.take().filter(|_| tool != Tool::Image) {
            self.scene.change(&id, |one| one.deleted = true);
        }
        self.tool = tool;
    }

    /// Escape leaves one thing after another.
    fn escape(&mut self) -> bool {
        if self.gesture.is_some() {
            self.cancel();
        } else if self.ui.picking.take().is_some() {
        } else if self.growing.is_some() {
            self.stop_growing();
        } else if self.search.is_some() {
            self.search = None;
        } else if self.multi.is_some() {
            self.finish_line(false, self.ui.keys);
        } else if self.cropping.is_some() {
            self.finish_cropping();
        } else if self.line.as_ref().is_some_and(|line| line.open) {
            self.open_line(false);
            self.settle();
        } else if self.tool != Tool::Select {
            self.choose_tool(Tool::Select);
        } else if let Some(inner) = self.inner.take() {
            // Back to the whole group.
            let members = self.scene.group(&inner);
            self.pick(members.into_iter().map(|one| one.id.clone()));
        } else if !self.picked.is_empty() {
            self.pick_nothing();
        } else {
            return false;
        }
        true
    }

    /// Enter goes into what is selected.
    fn enter(&mut self, keys: Keys) -> bool {
        if self.multi.is_some() {
            self.finish_line(false, keys);
            return true;
        }
        if self.cropping.is_some() {
            self.finish_cropping();
            return true;
        }
        let Some(one) = self.single().cloned() else { return false };
        if one.is_linear() && !one.is_elbow() && (keys.command || !one.is_arrow()) {
            let open = self.line.as_ref().is_some_and(|line| line.open);
            self.open_line(!open);
            return true;
        }
        if one.is_frame() {
            self.begin_naming(&one.id);
            return true;
        }
        if one.is_image() {
            self.begin_cropping();
            return true;
        }
        self.write_in_picked()
    }

    fn arrow_key(&mut self, event: &KeyEvent) -> bool {
        let way = match event.key {
            Key::Left => pt(-1.0, 0.0),
            Key::Right => pt(1.0, 0.0),
            Key::Up => pt(0.0, -1.0),
            Key::Down => pt(0.0, 1.0),
            _ => return false,
        };
        let mods = event.mods;
        if mods.cmd && mods.shift {
            let side = if way.x + way.y < 0.0 { Side::Start } else { Side::End };
            self.align(way.x != 0.0, side);
            return true;
        }
        if mods.cmd {
            return self.grow_chart(way);
        }
        if mods.alt {
            return self.walk_chart(way);
        }
        if self.picked.is_empty() {
            return false;
        }
        let step = match (self.grid, mods.shift) {
            (true, false) => GRID,
            (true, true) => 1.0,
            (false, true) => 5.0,
            (false, false) => 1.0,
        };
        self.nudge(way * step);
        // Holding the key down is one step to undo.
        if self.ui.nudged {
            self.settle_with_last()
        } else {
            self.settle()
        }
        self.ui.nudged = true;
        true
    }

    /// Keys that only change the view. They work in a sketch that can only be read, too.
    fn look_key(&mut self, id: Id<Self>, event: &KeyEvent, w: &mut Window, tx: &mut Tx) -> bool {
        if zoom(self, event) {
            return true;
        }
        let (width, height) = self.room.unwrap_or_default();
        match &event.key {
            Key::PageUp | Key::PageDown => {
                let by = if event.mods.shift { pt(width, 0.0) } else { pt(0.0, height) };
                let sign = if event.key == Key::PageUp { 1.0 } else { -1.0 };
                self.eye.scroll += by * (sign / self.eye.zoom);
            }
            Key::Text(text) if text == " " => self.ui.space = true,
            _ if matches(event, "Mod+F") => self.open_search(id, tx),
            _ if matches(event, "Mod+'") => self.grid = !self.grid,
            _ if matches(event, "Alt+Z") => self.ui.zen = !self.ui.zen,
            _ if matches(event, "Alt+/") => self.ui.numbers = !self.ui.numbers,
            _ if matches(event, "Mod+Shift+E") => self.open_save(id, tx),
            _ if matches(event, "Shift+Alt+C") => self.copy_picture(w),
            Key::Text(text) if text == "?" => self.ui.open = Some(Open::Help),
            _ => return false,
        }
        true
    }

    fn edit_key(&mut self, id: Id<Self>, event: &KeyEvent, w: &mut Window, tx: &mut Tx) -> bool {
        let keys = Keys { shift: event.mods.shift, command: event.mods.cmd, alt: event.mods.alt };
        let is = |shortcut: &str| matches(event, shortcut);
        if self.arrow_key(event) {
            return true;
        }
        self.ui.nudged = false;
        if event.key != Key::Escape {
            self.finish_growing();
        }
        if is("Mod+Z") {
            self.go(true);
        } else if is("Mod+Y") || is("Mod+Shift+Z") {
            self.go(false);
        } else if is("Mod+A") {
            self.pick_all();
        } else if is("Mod+D") {
            self.duplicate();
        } else if is("Delete") || is("Backspace") {
            self.delete_picked();
        } else if is("Mod+Delete") || is("Mod+Backspace") {
            ask_to_clear(id);
        } else if is("Mod+G") {
            self.group();
        } else if is("Mod+Shift+G") {
            self.ungroup();
        } else if is("Mod+Shift+L") {
            let locked = self.is_locked();
            self.lock(!locked);
        } else if is("Mod+K") {
            self.open_link(id, tx);
        } else if is("Mod+C") {
            self.copy(tx);
        } else if is("Mod+X") {
            self.copy(tx);
            self.delete_picked();
        } else if is("Mod+Shift+V") {
            tx.read_clipboard(move |w: &mut Window, content, tx| clipboard::on_paste(id, w, content, true, tx));
        } else if is("Mod+Alt+C") {
            self.copy_style(w);
        } else if is("Mod+Alt+V") {
            self.paste_style(w);
        } else if is("Alt+S") {
            self.snap = !self.snap;
        } else if is("Shift+S") {
            self.ui.picking = Some(For::Stroke);
        } else if is("I") || is("Shift+G") {
            self.ui.picking = Some(For::Background);
        } else if let Some(larger) = font_step(event) {
            self.restyle(&Change::FontStep(larger));
        } else if is("Shift+H") {
            self.flip(true);
        } else if is("Shift+V") {
            self.flip(false);
        } else if is("Shift+F") {
            self.open_faces(id, tx);
        } else if matches!(event.key, Key::Command('[' | '{')) {
            self.shift(false, event.mods.shift);
        } else if matches!(event.key, Key::Command(']' | '}')) {
            self.shift(true, event.mods.shift);
        } else if is("Escape") {
            return self.escape();
        } else if event.key == Key::Enter {
            return self.enter(keys);
        } else {
            return self.letter(id, event, tx);
        }
        true
    }

    /// Single letters choose tools.
    fn letter(&mut self, id: Id<Self>, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Key::Text(text) = &event.key else { return false };
        if event.mods.shift || event.mods.alt || event.mods.cmd {
            return false;
        }
        let Some(c) = text.chars().next().map(|c| c.to_ascii_lowercase()) else { return false };
        if let Some(tool) = Tool::ALL.into_iter().find(|tool| tool.keys().contains(&c)) {
            // The laser pointer goes away as it came.
            let tool = if tool == Tool::Laser && self.tool == tool { Tool::Select } else { tool };
            self.choose_tool(tool);
            if tool == Tool::Image {
                clipboard::choose_picture(id);
            }
            return true;
        }
        match c {
            'q' => self.stay = !self.stay,
            's' => self.open_colours(id, For::Stroke, tx),
            'g' => self.open_colours(id, For::Background, tx),
            _ => return false,
        }
        true
    }
}

pub fn on_key(id: Id<Sketch>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mut taken = false;
    act(id, w, tx, |sketch, w, tx| {
        if sketch.writing.is_some() || sketch.ui.naming.is_some() {
            return;
        }
        taken = sketch.look_key(id, event, w, tx) || (!sketch.readonly && sketch.edit_key(id, event, w, tx));
        sketch.look_at_writing(id, w, tx);
    });
    taken
}

/// Takes everything away, if that is really meant.
pub fn ask_to_clear(id: Id<Sketch>) {
    attempt(async move {
        let question =
            Question::new("Clear the canvas?", "Clear").text("Everything in this sketch goes. You can undo it.");
        if question.danger().confirm().await {
            with(move |w, _| w.get_mut(id).into_iter().for_each(Sketch::clear)).await;
        }
        Ok(())
    });
}
