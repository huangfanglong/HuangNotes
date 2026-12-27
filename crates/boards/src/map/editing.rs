//! What a writer does to a relation map.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::types::GraphEdge;
use serde_json::Value;

use super::cards::CARD;
use super::plan::{Place, Plan, Text, free_spots};
use crate::board::ids::new_id;
use crate::board::space::{Point, Rect, Size, round};
use crate::board::undo::Undo;

/// Arrow keys pressed within this many seconds are one step to undo.
const TOGETHER: f64 = 0.9;

pub type Picked = HashSet<String>;

/// Two notes and what the first is to the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    pub from: String,
    pub to: String,
    pub label: String,
}

impl Ends {
    pub fn of(edge: &GraphEdge) -> Self {
        Self { from: edge.from.clone(), to: edge.to.clone(), label: edge.label.clone() }
    }

    pub fn turned(&self) -> Self {
        Self { from: self.to.clone(), to: self.from.clone(), label: self.label.clone() }
    }
}

/// What can be seen of the map, and what of it is selected.
#[derive(Clone)]
pub struct Shown {
    plan: Rc<Plan>,
    picked: Picked,
}

/// Relations belong to the notes. They are changed in the library, not in the content, but
/// undo treats them like everything else here.
#[derive(Clone)]
pub enum Step {
    Shown { before: Shown, after: Shown },
    Added { id: String, ends: Ends },
    Removed { id: String, ends: Ends },
    Renamed { id: String, before: String, after: String },
    Turned { id: String, before: Ends },
}

/// What the library has to do with a relation. It takes a moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Work {
    /// Adds a relation, or one that was there before and had this id.
    Bring {
        ends: Ends,
        before: Option<String>,
    },
    Take {
        id: String,
    },
    Rename {
        id: String,
        label: String,
    },
    /// Lets it start at its other end.
    Turn {
        id: String,
        ends: Ends,
    },
}

#[derive(Default)]
pub struct Editing {
    pub plan: Rc<Plan>,
    /// Selected notes and texts, by their ids.
    pub picked: Picked,
    /// The selected relation.
    pub relation: Option<String>,
    /// The free text that is being written.
    pub writing: Option<Text>,
    pub undo: Undo<Step>,
    /// Rises with every change that has to be saved.
    pub edits: u64,
    stored: Value,
    /// Relations that were removed and came back have a new id.
    renewed: HashMap<String, String>,
    nudged: Option<f64>,
}

impl Editing {
    pub fn new(content: &Value) -> Self {
        let mut map = Self::default();
        map.read(content);
        map
    }

    pub fn read(&mut self, content: &Value) {
        self.stored = content.clone();
        self.plan = Rc::new(Plan::read(content));
        // Undoing further would take back what another device did.
        self.undo.clear();
        let here: HashSet<&String> =
            self.plan.places.iter().map(|one| &one.note).chain(self.plan.texts.iter().map(|one| &one.id)).collect();
        self.picked.retain(|id| here.contains(id));
    }

    /// The content to store, with the text that is still being written.
    pub fn content(&self) -> Value {
        match &self.writing {
            Some(text) => self.with(text).write(&self.stored),
            None => self.plan.write(&self.stored),
        }
    }

    pub fn pick(&mut self, ids: impl IntoIterator<Item = String>) {
        self.relation = None;
        self.picked = ids.into_iter().collect();
    }

    /// Adds one to the selection or takes it out.
    pub fn toggle(&mut self, id: &str) {
        self.relation = None;
        if !self.picked.remove(id) {
            self.picked.insert(id.to_owned());
        }
    }

    pub fn pick_relation(&mut self, id: Option<String>) {
        self.picked.clear();
        self.relation = id;
    }

    fn show(&mut self, Shown { plan, picked }: Shown) {
        self.plan = plan;
        self.picked = picked;
        self.nudged = None;
        self.edits += 1;
    }

    fn shown(&self) -> Shown {
        Shown { plan: self.plan.clone(), picked: self.picked.clone() }
    }

    fn apply(&mut self, plan: Plan, picked: Picked, join: bool) {
        let (before, after) = (self.shown(), Shown { plan: Rc::new(plan), picked });
        self.show(after.clone());
        if join {
            self.undo.extend(|step| {
                if let Step::Shown { after: last, .. } = step {
                    *last = after;
                }
            });
        } else {
            self.undo.push(Step::Shown { before, after });
        }
    }

    /// Puts notes on the map, near `at` where there is room. Returns the new ones.
    pub fn add(&mut self, notes: &[String], at: Point, taken: &[Rect]) -> Vec<String> {
        let mut seen = HashSet::new();
        let fresh: Vec<String> =
            notes.iter().filter(|note| !self.plan.has(note) && seen.insert(*note)).cloned().collect();
        if fresh.is_empty() {
            self.pick(notes.iter().cloned());
            return fresh;
        }
        let spots = free_spots(fresh.len(), at, Size::new(CARD, 60.0), taken);
        let mut plan = Plan::clone(&self.plan);
        plan.places.extend(fresh.iter().cloned().zip(spots).map(|(note, at)| Place::new(note, at)));
        self.apply(plan, fresh.iter().cloned().collect(), false);
        fresh
    }

    pub fn move_by(&mut self, by: Point) {
        if by != Point::default() {
            self.apply(self.plan.shifted(&self.picked, by), self.picked.clone(), false);
        }
    }

    /// Moves by a step of the arrow keys.
    pub fn nudge(&mut self, by: Point, now: f64) {
        if self.picked.is_empty() {
            return;
        }
        let join = self.nudged.is_some_and(|last| now - last < TOGETHER) && self.undo.can_undo();
        self.apply(self.plan.shifted(&self.picked, by), self.picked.clone(), join);
        self.nudged = Some(now);
    }

    /// Puts all cards where they were computed to be.
    pub fn arrange(&mut self, middles: &[Point]) {
        let mut plan = Plan::clone(&self.plan);
        plan.places.iter_mut().zip(middles).for_each(|(place, at)| place.at = *at);
        self.apply(plan, self.picked.clone(), false);
    }

    /// Takes what is selected off the map and returns how many cards there were.
    pub fn remove(&mut self) -> usize {
        let cards = self.plan.places.iter().filter(|place| self.picked.contains(&place.note)).count();
        if !self.picked.is_empty() {
            self.apply(self.plan.without(&self.picked), Picked::new(), false);
        }
        cards
    }

    /// The plan with a text as it is written now. Without words it is gone.
    fn with(&self, text: &Text) -> Rc<Plan> {
        let (words, texts) = (text.text.trim(), &self.plan.texts);
        let at = texts.iter().position(|one| one.id == text.id);
        if words.is_empty() {
            return match at {
                Some(_) => Rc::new(self.plan.without(&Picked::from([text.id.clone()]))),
                None => self.plan.clone(),
            };
        }
        if at.is_some_and(|at| texts[at].text == words) {
            return self.plan.clone();
        }
        let (mut plan, mut next) = (Plan::clone(&self.plan), text.clone());
        next.text = words.to_owned();
        match at {
            Some(at) => plan.texts[at] = next,
            None => plan.texts.push(next),
        }
        Rc::new(plan)
    }

    /// Starts writing a new text at this place.
    pub fn add_text(&mut self, at: Point) {
        self.finish_text();
        self.writing = Some(Text::new(new_id(), Point::new(round(at.x), round(at.y))));
    }

    pub fn edit_text(&mut self, id: &str) {
        self.finish_text();
        self.writing = self.plan.texts.iter().find(|one| one.id == id).cloned();
    }

    pub fn write(&mut self, text: &str) {
        if let Some(writing) = &mut self.writing {
            writing.text = text.to_owned();
            self.edits += 1;
        }
    }

    /// Keeps what was written. True if that changed something.
    pub fn finish_text(&mut self) -> bool {
        let Some(text) = self.writing.take() else { return false };
        let plan = self.with(&text);
        if Rc::ptr_eq(&plan, &self.plan) {
            return false;
        }
        let there = plan.texts.iter().any(|one| one.id == text.id);
        self.apply(Plan::clone(&plan), there.then_some(text.id).into_iter().collect(), false);
        true
    }

    /// Goes back to the text from before. Redo brings back what was written.
    pub fn cancel_text(&mut self) {
        if self.finish_text() {
            self.back();
        }
    }

    /// The id that a relation has now.
    pub fn current(&self, id: &str) -> String {
        let mut now = id;
        while let Some(next) = self.renewed.get(now) {
            now = next;
        }
        now.to_owned()
    }

    /// The id that a relation had at first. What is drawn for it keeps this name, and so the
    /// keyboard.
    pub fn origin(&self, id: &str) -> String {
        let mut first = id;
        while let Some((before, _)) = self.renewed.iter().find(|(_, next)| *next == first) {
            first = before;
        }
        first.to_owned()
    }

    /// Whether another relation has taken the place of this one.
    pub fn is_replaced(&self, id: &str) -> bool {
        self.renewed.contains_key(id)
    }

    /// A relation came back with another id.
    pub fn renew(&mut self, before: &str, id: &str) {
        self.renewed.insert(self.current(before), id.to_owned());
    }

    /// The arrow keys begin a new step.
    pub fn rest(&mut self) {
        self.nudged = None;
    }

    /// Takes the last step back. Gives what the library has to do for that. Until
    /// `undo.finish`, no other step can be taken.
    pub fn back(&mut self) -> Option<Work> {
        let work = match self.undo.undo()? {
            Step::Shown { before, .. } => {
                self.show(before);
                return None;
            }
            Step::Added { id, .. } => Work::Take { id },
            Step::Removed { id, ends } => Work::Bring { ends, before: Some(id) },
            Step::Renamed { id, before, .. } => Work::Rename { id, label: before },
            Step::Turned { id, before } => Work::Turn { id, ends: before },
        };
        self.undo.begin();
        Some(work)
    }

    /// Takes the next step once more, like `back`.
    pub fn forth(&mut self) -> Option<Work> {
        let work = match self.undo.redo()? {
            Step::Shown { after, .. } => {
                self.show(after);
                return None;
            }
            Step::Added { id, ends } => Work::Bring { ends, before: Some(id) },
            Step::Removed { id, .. } => Work::Take { id },
            Step::Renamed { id, after, .. } => Work::Rename { id, label: after },
            Step::Turned { id, before } => Work::Turn { id, ends: before.turned() },
        };
        self.undo.begin();
        Some(work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stored() -> Value {
        json!({ "type": "map", "notes": ["mai", "jo"],
            "places": [{ "note": "mai", "x": 0, "y": 0 }, { "note": "jo", "x": 300, "y": 0 }],
            "texts": [{ "id": "t", "x": 0, "y": 200, "text": "Harbour" }] })
    }

    fn open() -> Editing {
        Editing::new(&stored())
    }

    fn ids(all: &[&str]) -> Vec<String> {
        all.iter().map(|id| (*id).to_owned()).collect()
    }

    fn picked(map: &Editing) -> Vec<&str> {
        let mut out: Vec<&str> = map.picked.iter().map(String::as_str).collect();
        out.sort_unstable();
        out
    }

    fn first(map: &Editing) -> Point {
        map.plan.places[0].at
    }

    #[test]
    fn notes_are_added_where_there_is_room_and_each_only_once() {
        let mut map = open();
        let taken = [Rect::new(-84.0, -30.0, 168.0, 60.0)];
        assert_eq!(map.add(&ids(&["han", "jo", "han"]), Point::default(), &taken), ["han"]);
        assert_eq!(map.plan.places.len(), 3);
        assert_ne!(map.plan.places[2].at, Point::default());
        assert_eq!(map.content()["notes"], json!(["mai", "jo", "han"]));
        assert_eq!(picked(&map), ["han"]);
        assert!(map.add(&ids(&["jo"]), Point::default(), &[]).is_empty());
        assert_eq!(picked(&map), ["jo"]);
    }

    #[test]
    fn the_selection_moves_and_arrow_keys_in_a_row_are_one_step() {
        let mut map = open();
        map.pick(ids(&["mai", "t"]));
        map.move_by(Point::new(10.0, 5.0));
        (0..4).for_each(|i| map.nudge(Point::new(8.0, 0.0), f64::from(i) * 0.1));
        assert_eq!((first(&map), map.plan.texts[0].at), (Point::new(42.0, 5.0), Point::new(42.0, 205.0)));
        map.back();
        assert_eq!(first(&map), Point::new(10.0, 5.0));
        map.back();
        assert_eq!(map.content(), stored());
        map.forth();
        map.forth();
        assert_eq!(first(&map), Point::new(42.0, 5.0));
        // After a while it is another step.
        map.nudge(Point::new(8.0, 0.0), 5.0);
        map.nudge(Point::new(8.0, 0.0), 6.0);
        map.back();
        assert_eq!(first(&map), Point::new(50.0, 5.0));
    }

    #[test]
    fn cards_are_taken_off_and_counted() {
        let mut map = open();
        map.pick(ids(&["mai", "t"]));
        assert_eq!(map.remove(), 1);
        assert_eq!((&map.content()["notes"], &map.content()["texts"]), (&json!(["jo"]), &json!([])));
        assert_eq!(map.edits, 1);
        map.back();
        assert_eq!((map.content(), picked(&map)), (stored(), vec!["mai", "t"]));
    }

    #[test]
    fn texts_are_written_and_empty_ones_dropped() {
        let mut map = open();
        map.add_text(Point::new(1.0, 1.0));
        map.finish_text();
        assert!(!map.undo.can_undo());
        map.add_text(Point::new(1.4, 1.0));
        map.write("The island ");
        assert_eq!(map.content()["texts"].as_array().unwrap().len(), 2);
        map.finish_text();
        assert_eq!((&map.plan.texts[1].text[..], map.plan.texts[1].at), ("The island", Point::new(1.0, 1.0)));
        assert_eq!(map.picked.len(), 1);
        map.edit_text(&map.plan.texts[1].id.clone());
        assert!(!map.finish_text());
        map.edit_text("t");
        map.write("");
        map.finish_text();
        assert_eq!(map.plan.texts.iter().map(|one| &one.text[..]).collect::<Vec<_>>(), ["The island"]);
        map.back();
        map.back();
        assert_eq!(map.content(), stored());
    }

    #[test]
    fn redo_gives_back_an_abandoned_text() {
        let mut map = open();
        map.edit_text("t");
        map.write("Something long");
        map.cancel_text();
        assert_eq!(map.content(), stored());
        map.forth();
        assert_eq!(map.plan.texts[0].text, "Something long");
    }

    #[test]
    fn the_arrow_keys_begin_a_new_step_after_an_undo() {
        let mut map = open();
        map.pick(ids(&["mai"]));
        map.move_by(Point::new(100.0, 0.0));
        map.nudge(Point::new(8.0, 0.0), 0.1);
        map.back();
        map.nudge(Point::new(0.0, 8.0), 0.2);
        map.back();
        assert_eq!(first(&map), Point::new(100.0, 0.0));
        map.back();
        assert_eq!(map.content(), stored());
    }

    #[test]
    fn the_selection_stays_when_another_device_changed_the_map() {
        let mut map = open();
        map.pick(ids(&["mai", "jo"]));
        map.move_by(Point::new(5.0, 0.0));
        let edits = map.edits;
        map.read(&json!({ "type": "map", "places": [{ "note": "jo", "x": 0, "y": 0 }], "texts": [], "notes": ["jo"] }));
        assert_eq!((picked(&map), map.undo.can_undo(), map.edits), (vec!["jo"], false, edits));
    }
}
