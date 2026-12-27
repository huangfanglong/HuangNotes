//! Relation maps.

mod ask;
mod card;
mod cards;
mod editing;
mod items;
mod keys;
mod menus;
mod plan;
mod pointer;
mod relations;
mod tidy;
mod view;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use huangnotes_base::spelling::Spelling;
use huangnotes_base::types::{Changes, GraphEdge};
use huangnotes_base::{Id, Window, attempt, tasks, with};
use rune::{El, TextEdit, Tx};
use serde_json::Value;

use crate::board::glide::{Glide, Places};
use crate::board::known::refresh;
use crate::board::part::{Base, Board, act, fit, settle};
use crate::board::picker::Picker;
use crate::board::space::{Point, Rect};
use crate::host::Where;
use ask::Asking;
use cards::Typesetter;
use editing::{Editing, Work};
use items::Items;
use plan::{Plan, Text};
use pointer::Pointer;

pub use view::view;

/// An open relation map.
pub struct RelationMap {
    map: Editing,
    title: String,
    spelling: Spelling,
    readonly: bool,
    base: Base,
    glide: Glide,
    pointer: Pointer,
    /// The field of the text that is being written.
    field: TextEdit,
    /// The list that is open, and what it is for.
    picker: Option<Picker>,
    asking: Asking,
    set: Typesetter,
    items: RefCell<Option<(State, Rc<Items>)>>,
    /// The items for which everything has gone to its place.
    placed: Option<Rc<Items>>,
    /// Known once it is on screen.
    own: Option<Id<Self>>,
}

/// What the items depend on.
struct State {
    plan: Rc<Plan>,
    writing: Option<Text>,
    known: u64,
}

impl RelationMap {
    pub fn new(content: &Value, title: &str, readonly: bool) -> Self {
        Self {
            map: Editing::new(content),
            title: title.into(),
            spelling: Spelling::default(),
            readonly,
            base: Base::new(0.7),
            glide: Glide::default(),
            pointer: Pointer::default(),
            field: TextEdit::default(),
            picker: None,
            asking: Asking::default(),
            set: Typesetter::default(),
            items: RefCell::default(),
            placed: None,
            own: None,
        }
    }

    /// Another device changed it. What was in view stays in view.
    pub fn replace(&mut self, content: &Value) {
        let empty = self.items().is_empty();
        self.map.read(content);
        if empty {
            let (all, middle) = (self.content(), self.middle());
            self.base.port.open(all, middle);
        }
        // Whoever has the content has no window at hand, so the rest follows in a moment.
        if let Some(id) = self.own {
            tasks::spawn(async move { with(move |w, tx| settle(id, w, tx.clock())).await });
        }
    }

    /// What is to be stored, with the text that is still being written.
    pub fn read(&self) -> Value {
        self.map.content()
    }

    /// Rises with every change that has to be saved.
    pub fn edits(&self) -> u64 {
        self.map.edits
    }

    /// For a note that can no longer be edited, or can be again.
    pub fn set_readonly(&mut self, readonly: bool) {
        if readonly {
            self.map.finish_text();
        }
        self.readonly = readonly;
    }

    pub fn set_spelling(&mut self, spelling: Spelling) {
        self.spelling = spelling;
    }

    /// Has the field of the text that is being written mark misspelled words.
    fn mark_words(&self, field: El) -> El {
        let items = self.items();
        let texts = items.texts.iter().filter(|one| !one.open).map(|one| &*one.text);
        self.spelling.mark(field, &self.field.text, texts.chain(items.cards.iter().map(|card| &*card.name)))
    }

    /// The note was renamed.
    pub fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }

    fn items(&self) -> Rc<Items> {
        let mut items = self.items.borrow_mut();
        let (map, known) = (&self.map, &self.base.known);
        match &*items {
            Some((state, items))
                if Rc::ptr_eq(&state.plan, &map.plan)
                    && state.known == known.version
                    && state.writing == map.writing =>
            {
                items.clone()
            }
            _ => {
                let state = State { plan: map.plan.clone(), writing: map.writing.clone(), known: known.version };
                let new = Rc::new(Items::new(map, known, &self.set));
                *items = Some((state, new.clone()));
                new
            }
        }
    }

    /// Where something is drawn now, on its way or under the pointer.
    fn now(&self, id: &str, rect: Rect) -> Rect {
        let settled = self.placed.as_ref().is_some_and(|placed| Rc::ptr_eq(placed, &self.items()));
        let at = if settled { self.glide.at(id) } else { None }.unwrap_or(rect.corner());
        let lift = self.pointer.lift().filter(|_| self.map.picked.contains(id)).unwrap_or_default();
        Rect::at(at.plus(lift), rect.size())
    }

    fn there(&self, note: &str) -> bool {
        self.base.known.notes.contains_key(note)
    }

    fn open(&mut self, note: &str, place: Where) {
        if self.there(note) {
            self.base.open(note, place);
        }
    }

    fn show(&mut self, ids: &HashSet<String>, now: f64) {
        if let Some(all) = self.items().around(ids) {
            self.base.port.show(all, now, false);
        }
    }

    fn add_notes(&mut self, notes: &[String], at: Point, now: f64) {
        let taken: Vec<Rect> = self.items().all().map(|(_, rect)| rect).collect();
        self.map.add(notes, at, &taken);
        self.show(&self.map.picked.clone(), now);
    }

    /// Opens the field for a text, or for a new one at a place.
    fn write(&mut self, start: impl FnOnce(&mut Editing), tx: &mut Tx) {
        start(&mut self.map);
        if let (Some(text), Some(id)) = (&self.map.writing, self.own) {
            self.field.replace_text(text.text.clone());
            self.field.set_caret(self.field.text.len());
            tx.focus_when_shown(view::field_key(id), false);
        }
    }

    /// Gives the keyboard to something on the map, or to the map itself.
    fn focus(&self, on: Option<&str>, tx: &mut Tx) {
        let Some(id) = self.own else { return };
        match on {
            Some(key) => tx.focus_in(view::board_key(id), key, true),
            None => tx.focus(view::board_key(id), false),
        }
    }

    /// Takes a step back or forth.
    fn step(&mut self, forth: bool) {
        let work: Option<Work> = if forth { self.map.forth() } else { self.map.back() };
        if let (Some(work), Some(id)) = (work, self.own) {
            relations::carry_out(id, work);
        }
    }

    /// Takes off what is selected.
    fn remove(&mut self, w: &mut Window, tx: &mut Tx) {
        let edge = self.map.relation.as_ref().and_then(|id| self.items().relation(id).cloned());
        if let (Some(edge), Some(id)) = (edge, self.own) {
            attempt(async move {
                relations::unrelate(id, edge).await?;
                with(|w, _| w.toast("The relation is gone from both notes.")).await;
                Ok(())
            });
        } else {
            match self.map.remove() {
                0 => {}
                1 => w.toast("Taken off the map. The note itself stays."),
                count => w.toast(format!("{count} notes were taken off the map. The notes themselves stay.")),
            }
        }
        // What had the keyboard is gone.
        self.focus(None, tx);
    }

    fn turn(&self, edge: GraphEdge) {
        if let Some(id) = self.own {
            attempt(relations::turn(id, edge));
        }
    }

    fn tidy_up(&mut self, now: f64) {
        let items = self.items();
        let cards: Vec<Rect> = items.cards.iter().map(|card| card.rect).collect();
        let at = |id: &str| items.cards.iter().position(|card| card.id == id);
        let relation = |edge: &'_ GraphEdge| Some((at(&edge.from)?, at(&edge.to)?));
        let relations: Vec<tidy::Relation> = items
            .relations
            .iter()
            .filter_map(|edge| relation(edge).map(|(from, to)| (from, to, &edge.label[..])))
            .collect();
        let texts: Vec<Rect> = items.texts.iter().map(|text| text.rect).collect();
        self.map.arrange(&tidy::tidy(&cards, &relations, &texts));
        fit(self, now);
    }
}

impl Board for RelationMap {
    fn base(&mut self) -> &mut Base {
        &mut self.base
    }

    fn content(&self) -> Option<Rect> {
        self.items().bounds()
    }

    fn middle(&self) -> Point {
        self.items().bounds().map(Rect::middle).unwrap_or_default()
    }

    fn settle(&mut self, now: f64) {
        let items = self.items();
        if self.placed.as_ref().is_none_or(|placed| !Rc::ptr_eq(placed, &items)) {
            let still = self.map.writing.is_some() || self.base.port.motionless.get();
            let goal: Places = items.all().map(|(id, rect)| (id.to_owned(), rect.corner())).collect();
            self.glide.to(goal, now, still, |_| None);
            self.placed = Some(items);
        }
        self.base.known.follow(self.map.plan.places.iter().map(|place| place.note.clone()).collect());
    }

    fn step(&mut self, now: f64) {
        let drifting = self.base.port.drifting();
        self.base.port.step(now);
        self.glide.step(now);
        if drifting {
            self.drag_on(now);
        }
    }

    fn moves(&self) -> bool {
        self.base.port.moves() || self.glide.moves()
    }
}

/// Call it when something in the library changed, for the notes on the map and their
/// relations.
pub fn changed(id: Id<RelationMap>, w: &mut Window, changes: &Changes) {
    if w.get(id).is_some_and(|map| map.base.known.concerns(changes)) {
        tasks::spawn(refresh(id));
    }
}

/// Gives the keyboard to the map.
pub fn focus(id: Id<RelationMap>, tx: &mut Tx) {
    tx.focus_when_shown(view::board_key(id), false);
}

fn mount(id: Id<RelationMap>, w: &mut Window, tx: &mut Tx) {
    act(id, w, tx, |map, _, _| {
        map.own = Some(id);
        map.base.known.again();
    });
}
