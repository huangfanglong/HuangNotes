//! Going back and forth. A step remembers which fields of which elements changed, so that
//! going back doesn't undo what another device did in the meantime.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Map, Value};

use crate::element::{Colour, Element, Name};
use crate::format;
use crate::scene::Scene;

/// What is selected. It comes back together with the elements.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    pub ids: HashSet<Name>,
    /// The groups that are selected as a whole.
    pub groups: HashSet<Name>,
    /// The group whose elements are chosen one by one.
    pub inner: Option<Name>,
}

struct Change {
    id: Name,
    /// Nothing if it was made in this step.
    before: Option<Rc<Element>>,
    after: Rc<Element>,
}

struct Step {
    changes: Vec<Change>,
    background: (Colour, Colour),
    picked: (Picked, Picked),
}

/// More steps than this are never kept.
const MOST: usize = 500;

#[derive(Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    known: HashMap<Name, Rc<Element>>,
    background: Colour,
    picked: Picked,
}

/// Whether two states of an element are the same, whenever each of them came about.
fn same(a: &Rc<Element>, b: &Rc<Element>) -> bool {
    if Rc::ptr_eq(a, b) {
        return true;
    }
    let mut b = (**b).clone();
    (b.version, b.nonce, b.updated) = (a.version, a.nonce, a.updated);
    **a == b
}

/// Only what is different in `to` is changed in `now`.
fn merged(now: &Element, from: &Element, to: &Element) -> Option<Element> {
    const OWN: [&str; 3] = ["version", "versionNonce", "updated"];
    let fields = |one: &Element| match format::write(one) {
        Value::Object(fields) => fields,
        _ => Map::new(),
    };
    let (mut out, from, to) = (fields(now), fields(from), fields(to));
    for (name, value) in &to {
        if !OWN.contains(&name.as_str()) && from.get(name) != Some(value) {
            out.insert(name.clone(), value.clone());
        }
    }
    for name in from.keys().filter(|name| !to.contains_key(*name)) {
        out.remove(name);
    }
    format::read(&Value::Object(out))
}

impl History {
    pub fn new(scene: &Scene, background: &Colour) -> Self {
        let mut history = Self::default();
        history.know(scene, background);
        history
    }

    /// Takes the sketch as it is without a step to go back, because another device changed it.
    pub fn know(&mut self, scene: &Scene, background: &Colour) {
        self.known = scene.all().iter().map(|one| (one.id.clone(), one.clone())).collect();
        self.background = background.clone();
    }

    /// Remembers what was done since the last time. Returns whether that was anything.
    pub fn record(&mut self, scene: &Scene, background: &Colour, picked: &Picked) -> bool {
        let mut changes = Vec::new();
        for one in scene.all() {
            let before = self.known.get(&one.id);
            if before.is_some_and(|before| same(before, one)) || (before.is_none() && one.deleted) {
                continue;
            }
            changes.push(Change { id: one.id.clone(), before: before.cloned(), after: one.clone() });
        }
        let before = std::mem::replace(&mut self.picked, picked.clone());
        if changes.is_empty() && *background == self.background {
            return false;
        }
        for change in &changes {
            self.known.insert(change.id.clone(), change.after.clone());
        }
        let background = (std::mem::replace(&mut self.background, background.clone()), background.clone());
        self.done.push(Step { changes, background, picked: (before, picked.clone()) });
        if self.done.len() > MOST {
            self.done.remove(0);
        }
        self.undone.clear();
        true
    }

    /// Puts what was done last to what was done before it, so that both are one step.
    pub fn join(&mut self) {
        let Some(last) = self.done.pop() else { return };
        let Some(step) = self.done.last_mut() else {
            self.done.push(last);
            return;
        };
        for change in last.changes {
            match step.changes.iter_mut().find(|known| known.id == change.id) {
                Some(known) => known.after = change.after,
                None => step.changes.push(change),
            }
        }
        (step.background.1, step.picked.1) = (last.background.1, last.picked.1);
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Goes one step back, or forth. Returns what is selected then.
    pub fn go(&mut self, scene: &mut Scene, background: &mut Colour, back: bool) -> Option<Picked> {
        let step = if back { self.done.pop() } else { self.undone.pop() }?;
        for change in &step.changes {
            // Before it was made, an element was there as a deleted one.
            let before = change.before.clone().unwrap_or_else(|| {
                let mut none = (*change.after).clone();
                none.deleted = true;
                Rc::new(none)
            });
            let (from, to) = if back { (&change.after, &before) } else { (&before, &change.after) };
            let mut next = match scene.find(&change.id) {
                Some(now) if same(now, from) => (**to).clone(),
                Some(now) => match merged(now, from, to) {
                    Some(next) => next,
                    None => continue,
                },
                // It can only come back as it was.
                None => (**to).clone(),
            };
            next.version = scene.find(&change.id).map_or(next.version, |now| now.version);
            format::touch(&mut next);
            scene.put(Rc::new(next));
        }
        scene.sort_by_index();
        scene.repair();
        let (from, to) =
            if back { (&step.background.1, &step.background.0) } else { (&step.background.0, &step.background.1) };
        if background == from {
            *background = to.clone();
        }
        self.know(scene, background);
        let picked = if back { step.picked.0.clone() } else { step.picked.1.clone() };
        self.picked = picked.clone();
        if back { &mut self.undone } else { &mut self.done }.push(step);
        Some(picked)
    }
}
