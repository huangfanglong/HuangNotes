//! What the keys do on a relation map.

use std::collections::HashSet;

use huangnotes_base::ui::keys::name;
use huangnotes_base::{Id, Window};
use rune::{Key, KeyEvent, Tx};

use super::card::{about_key, text_key};
use super::editing::Ends;
use super::pointer::About;
use super::{RelationMap, menus};
use crate::board::part::{Board, act};
use crate::board::space::Point;
use crate::board::way::{Way, main_key};
use crate::host::Where;

/// How far one press of an arrow key moves things, and how many of these steps Shift makes.
const STEP: f64 = 8.0;
const FAR: f64 = 5.0;

/// True if the key was a command.
pub fn on_key(id: Id<RelationMap>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mut taken = false;
    act(id, w, tx, |map, w, tx| {
        let all = map.content();
        taken = map.base.port.key(event, all, tx.clock()) || map.command(id, event, w, tx);
    });
    taken
}

/// What the keyboard has gone to is selected and in view.
pub fn on_focus(id: Id<RelationMap>, w: &mut Window, about: &str, tx: &mut Tx) {
    if !tx.focus_visible() {
        return;
    }
    act(id, w, tx, |map, _, tx| {
        let About { item, relation, .. } = about_key(map, Some(about));
        if let Some(edge) = relation {
            map.map.pick_relation(edge.id);
        } else if let Some(item) = item {
            if !map.map.picked.contains(&item) {
                map.map.pick([item.clone()]);
            }
            map.show(&HashSet::from([item]), tx.clock());
        }
    });
}

impl RelationMap {
    fn command(&mut self, id: Id<Self>, event: &KeyEvent, w: &mut Window, tx: &mut Tx) -> bool {
        let about = about_key(self, tx.focused());
        let (main, shift, alt) = (main_key(event.mods), event.mods.shift, event.mods.alt);
        let key = name(&event.key).unwrap_or_default();
        let step = Way::of(&event.key).filter(|_| !alt && !main);
        let edits = key == "Enter" || key == "F2";
        let selected = !self.map.picked.is_empty() || self.map.relation.is_some();
        if event.key == Key::ContextMenu || (key == "F10" && shift) {
            return self.menu_at(id, about, w, tx);
        }
        let About { item, relation, .. } = about;
        let card = item.as_ref().filter(|item| self.map.plan.has(item));
        match &key[..] {
            "Enter" if card.is_some() => self.open(&card.cloned().unwrap_or_default(), Where::Beside),
            "Escape" if selected => self.map.pick([]),
            "A" if main => {
                let all: Vec<String> = self.items().all().map(|(id, _)| id.to_owned()).collect();
                self.map.pick(all);
            }
            _ if self.readonly => return false,
            _ if step.is_some() && !self.map.picked.is_empty() => {
                let far = if shift { FAR * STEP } else { STEP };
                let by = match step {
                    Some(Way::Left) => Point::new(-far, 0.0),
                    Some(Way::Right) => Point::new(far, 0.0),
                    Some(Way::Up) => Point::new(0.0, -far),
                    _ => Point::new(0.0, far),
                };
                self.map.nudge(by, tx.clock());
                if let Some(item) = item {
                    self.show(&HashSet::from([item]), tx.clock());
                }
            }
            _ if edits && item.is_some() && card.is_none() => {
                self.write(|map| map.edit_text(&item.unwrap_or_default()), tx);
            }
            _ if edits && relation.is_some() => {
                if let Some(edge) = relation {
                    self.ask_words(Ends::of(&edge), Some(edge), tx);
                }
            }
            "Delete" | "Backspace" if selected => self.remove(w, tx),
            "Z" if main => self.step(shift),
            "Y" if main => self.step(true),
            _ => return false,
        }
        true
    }

    /// The menu of what has the keyboard, below it.
    fn menu_at(&mut self, id: Id<Self>, about: About, w: &mut Window, tx: &mut Tx) -> bool {
        let items = self.items();
        let port = &self.base.port;
        let rect = match (&about.item, &about.relation) {
            (Some(item), _) => items.around(&HashSet::from([item.clone()])),
            (None, Some(edge)) => {
                items.lines(|id, rect| self.now(id, rect)).iter().find(|line| line.edge == edge).map(|line| line.label)
            }
            _ => None,
        };
        let place = rect.map_or(port.centre(), |rect| Point::new(rect.x, rect.bottom()));
        let at = port.outside(place);
        menus::open(self, id, about, at, place, w, tx);
        true
    }

    /// The keys while a text is written.
    pub(super) fn while_writing(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(text) = self.map.writing.as_ref().map(|text| text.id.clone()) else { return false };
        match event.key {
            Key::Escape => self.map.cancel_text(),
            Key::Enter if !event.mods.shift => {
                self.map.finish_text();
            }
            _ => return false,
        }
        // The keyboard goes on with the text, or with the map if there is none.
        let there = self.map.plan.texts.iter().any(|one| one.id == text);
        self.focus(there.then(|| text_key(&text)).as_deref(), tx);
        true
    }
}
