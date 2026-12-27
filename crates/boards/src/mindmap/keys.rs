//! What the keys do on a mind map.

use huangnotes_base::ui::keys::name;
use huangnotes_base::{Id, Window, window};
use rune::{Key, KeyEvent, Tx};

use super::editing::Where;
use super::moves::neighbour;
use super::{Mindmap, menus};
use crate::board::part::{Board, act};
use crate::board::way::{Way, main_key};

/// True if the key was a command.
pub fn on_key(id: Id<Mindmap>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mut taken = false;
    act(id, w, tx, |mindmap, w, tx| {
        let all = mindmap.content();
        taken = mindmap.base.port.key(event, all, tx.clock())
            || if mindmap.writing() { mindmap.while_writing(event, tx) } else { mindmap.command(id, event, w, tx) };
        mindmap.say(tx);
    });
    if !taken && event.key == Key::Escape {
        // There is nothing more to give up here. The field would only let go of the
        // keyboard, so the key goes to the window without it.
        window::on_key(w, event, tx);
        return true;
    }
    taken
}

impl Mindmap {
    fn while_writing(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match name(&event.key).as_deref() {
            Some("Escape") => self.map.cancel(),
            Some("Enter") if !event.mods.shift => self.map.commit(),
            Some("Tab") if !event.mods.shift => self.add(Where::Inside, tx),
            _ => return false,
        }
        true
    }

    /// Takes a key while nothing is written.
    fn command(&mut self, id: Id<Self>, event: &KeyEvent, w: &mut Window, tx: &mut Tx) -> bool {
        // A key such as End would have left only part of the text marked.
        self.fill_field();
        let (main, shift, alt) = (main_key(event.mods), event.mods.shift, event.mods.alt);
        let edits = !self.readonly && !alt;
        let key = name(&event.key).unwrap_or_default();
        // A text field would open a menu of its own.
        if event.key == Key::ContextMenu || (key == "F10" && shift) {
            let at = self.base.port.outside(self.here().rect.corner());
            menus::open(self, id, at, w, tx);
            return true;
        }
        match &key[..] {
            _ if Way::of(&event.key).is_some() => {
                let way = Way::of(&event.key).unwrap_or(Way::Up);
                if !alt {
                    let layout = self.layout();
                    if let Some(next) = neighbour(&layout, &self.map.selected, way) {
                        self.map.select(next);
                    }
                } else if !self.readonly {
                    self.map.shift(way);
                }
            }
            "Home" => self.map.select(&self.map.root.id.clone()),
            "Space" => self.map.fold(&self.map.selected.clone()),
            "Enter" if main => self.follow(),
            "C" if main && !alt => self.copy(false, tx),
            "X" if main && !alt => self.copy(true, tx),
            "Enter" if edits && shift => {
                let text = format!("{}\n", self.map.topic().text);
                self.edit(Some(text), tx);
            }
            "Enter" if edits => self.add(Where::After, tx),
            "Tab" if edits && !shift => self.add(Where::Inside, tx),
            "F2" if edits => self.edit(None, tx),
            "Delete" | "Backspace" if edits => self.map.remove(),
            "Z" if edits && main && shift => self.map.forth(),
            "Z" if edits && main => self.map.back(),
            "Y" if edits && main => self.map.forth(),
            _ => return false,
        }
        self.show(tx.clock(), false);
        true
    }
}
