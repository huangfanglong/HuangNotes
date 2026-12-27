//! Undoing and redoing. Changes from other devices lie between those made here and stay
//! when these are undone. A port of prosemirror-history (MIT licence, by Marijn
//! Haverbeke and others).

use std::rc::Rc;

use crate::change::{Change, Mapping, Step, StepMap};
use crate::edit::{Edit, Past};
use crate::model::Node;
use crate::select::Selection;

const DEPTH: usize = 100;
const OVERFLOW: usize = 20;
/// Letters written with less time between them are undone together.
const PAUSE: u64 = 500;

#[derive(Clone, Debug)]
struct Item {
    map: StepMap,
    /// Takes the change back. Nothing for a change that isn't undone.
    step: Option<Step>,
    /// What was selected before. Something that is undone at once begins here.
    selection: Option<Selection>,
    mirror: Option<usize>,
}

impl Item {
    fn passing(map: StepMap) -> Self {
        Self { map, step: None, selection: None, mirror: None }
    }

    fn merge(&self, next: &Self) -> Option<Self> {
        if next.selection.is_some() {
            return None;
        }
        let step = next.step.as_ref()?.merge(self.step.as_ref()?)?;
        Some(Self { map: step.map().invert(), step: Some(step), selection: self.selection.clone(), mirror: None })
    }
}

#[derive(Clone, Debug, Default)]
struct Branch {
    items: Rc<Vec<Item>>,
    events: usize,
}

struct Popped {
    rest: Branch,
    change: Change,
    selection: Selection,
}

impl Branch {
    fn pop(&self, doc: &Node) -> Option<Popped> {
        if self.events == 0 {
            return None;
        }
        let end = self.items.iter().rposition(|item| item.selection.is_some())?;
        let mut remap: Option<Mapping> = None;
        let mut from = 0;
        let mut change = Change::new(doc.clone());
        let (mut after, mut before): (Vec<Item>, Vec<Item>) = (Vec::new(), Vec::new());
        for (i, item) in self.items.iter().enumerate().rev() {
            let Some(step) = &item.step else {
                let remap = remap.get_or_insert_with(|| {
                    let maps = self.remapping(end, i + 1);
                    from = maps.len();
                    maps
                });
                debug_assert!(remap.len() >= from);
                from -= 1;
                before.push(item.clone());
                continue;
            };
            if let Some(remap) = &mut remap {
                before.push(Item::passing(item.map.clone()));
                let mut map = None;
                if let Some(step) = step.moved(&remap.from(from))
                    && change.try_step(step)
                {
                    let made = change.mapping.maps().last().expect("the step just taken").clone();
                    after.push(Item { mirror: Some(after.len() + before.len()), ..Item::passing(made.clone()) });
                    map = Some(made);
                }
                from -= 1;
                if let Some(map) = map {
                    remap.push(map, Some(from));
                }
            } else {
                change.try_step(step.clone());
            }
            if let Some(selection) = &item.selection {
                let selection =
                    remap.as_ref().map_or_else(|| selection.clone(), |remap| selection.marked(&remap.from(from)));
                before.reverse();
                let items = self.items[..end].iter().cloned().chain(before).chain(after).collect();
                let rest = Self { items: Rc::new(items), events: self.events - 1 };
                return Some(Popped { rest, change, selection });
            }
        }
        None
    }

    fn remapping(&self, from: usize, to: usize) -> Mapping {
        let mut maps = Mapping::default();
        for (i, item) in self.items.iter().enumerate().take(to).skip(from) {
            let mirror = item
                .mirror
                .filter(|offset| i as isize - *offset as isize >= from as isize)
                .map(|offset| maps.len() - offset);
            maps.push(item.map.clone(), mirror);
        }
        maps
    }

    fn add(mut self, change: &Change, mut selection: Option<Selection>) -> Self {
        let items = Rc::make_mut(&mut self.items);
        let mut mergeable = !items.is_empty();
        for (i, step) in change.steps.iter().enumerate() {
            let back = step.invert(&change.docs[i]);
            let item = Item {
                map: change.mapping.maps()[i].clone(),
                step: Some(back),
                selection: selection.take(),
                mirror: None,
            };
            self.events += usize::from(item.selection.is_some());
            match items.last().filter(|_| mergeable).and_then(|last| last.merge(&item)) {
                Some(merged) => *items.last_mut().expect("the one it was merged with") = merged,
                None => items.push(item),
            }
            mergeable = true;
        }
        let overflow = self.events.saturating_sub(DEPTH);
        if overflow > OVERFLOW {
            let begins = items.iter().enumerate().filter(|(_, item)| item.selection.is_some());
            if let Some(cut) = begins.map(|(i, _)| i).nth(overflow) {
                items.drain(..cut);
                self.events -= overflow;
            }
        }
        self
    }

    fn pass(&mut self, change: &Change) {
        if self.events > 0 {
            let items = Rc::make_mut(&mut self.items);
            items.extend(change.mapping.maps().iter().cloned().map(Item::passing));
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct History {
    done: Branch,
    undone: Branch,
    /// What the last change covered. What is written elsewhere is undone by itself.
    ranges: Option<Vec<(usize, usize)>>,
    /// When it was, or nothing if the next one is undone by itself in any case.
    time: Option<u64>,
    composing: Option<u32>,
    selection_moved: bool,
}

/// What an undoing leaves in the history.
#[derive(Clone, Debug)]
pub struct Back {
    history: History,
    redo: bool,
}

fn new_ranges(change: &Change) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for map in change.mapping.maps().iter().rev() {
        map.for_each(&mut |_, new| out.push(new));
        if !out.is_empty() {
            break;
        }
    }
    out
}

fn map_ranges(ranges: &Option<Vec<(usize, usize)>>, mapping: &Mapping) -> Option<Vec<(usize, usize)>> {
    let map = |(from, to): &(usize, usize)| (mapping.map(*from, true), mapping.map(*to, false));
    ranges.as_ref().map(|ranges| ranges.iter().map(map).filter(|(from, to)| from <= to).collect())
}

impl History {
    fn is_beside_last(&self, change: &Change) -> bool {
        let Some(ranges) = &self.ranges else { return false };
        let Some(first) = change.mapping.maps().first() else { return true };
        let mut beside = false;
        first.for_each(&mut |(start, end), _| beside |= ranges.iter().any(|(from, to)| start <= *to && end >= *from));
        beside
    }

    /// Takes notice of an edit. `before` is what was selected, `after` the edit that this
    /// one tidied up behind.
    pub(crate) fn note(&mut self, edit: &Edit, before: &Selection, after: Option<&Edit>) {
        if let Past::Back(back) = &edit.past {
            *self = back.history.clone();
            return;
        }
        if edit.begin {
            (self.ranges, self.time) = (None, None);
        }
        if edit.steps.is_empty() {
            self.selection_moved |= edit.reselected;
            return;
        }
        match after.map(|after| &after.past) {
            Some(Past::Back(back)) => {
                if back.redo {
                    self.done = std::mem::take(&mut self.done).add(edit, None);
                    self.ranges = Some(new_ranges(edit));
                } else {
                    self.undone = std::mem::take(&mut self.undone).add(edit, None);
                    self.ranges = None;
                }
            }
            Some(Past::Outside) => self.pass(edit),
            _ if edit.is_outside() => self.pass(edit),
            _ => {
                let new = match self.time {
                    None => true,
                    // A word that an input method writes is undone as a whole.
                    Some(_) if after.is_some() || (edit.composing.is_some() && self.composing == edit.composing) => {
                        false
                    }
                    Some(time) => time + PAUSE < edit.time || !self.is_beside_last(edit),
                };
                self.ranges =
                    if after.is_some() { map_ranges(&self.ranges, &edit.mapping) } else { Some(new_ranges(edit)) };
                self.done = std::mem::take(&mut self.done).add(edit, new.then(|| before.clone()));
                self.undone = Branch::default();
                self.time = Some(edit.time);
                self.composing = edit.composing.or(self.composing);
                self.selection_moved = false;
            }
        }
    }

    fn pass(&mut self, edit: &Edit) {
        self.done.pass(edit);
        self.undone.pass(edit);
        self.ranges = map_ranges(&self.ranges, &edit.mapping);
    }

    /// The edit that takes the last one back, or brings back the last one that was taken.
    pub(crate) fn back(&self, doc: &Node, selected: &Selection, redo: bool, time: u64) -> Option<Edit> {
        let popped = if redo { &self.undone } else { &self.done }.pop(doc)?;
        let before = if self.selection_moved { from_changes(&popped.change, doc, selected) } else { selected.clone() };
        let selection = popped.selection.fitted(&popped.change.doc);
        let other = if redo { &self.done } else { &self.undone }.clone().add(&popped.change, Some(before));
        let (done, undone) = if redo { (other, popped.rest) } else { (popped.rest, other) };
        let history = Self { done, undone, ranges: None, time: None, composing: None, selection_moved: true };
        let mut edit = Edit::new(doc.clone(), selected.clone(), None, time);
        *edit = popped.change;
        edit.select(selection);
        edit.past = Past::Back(Box::new(Back { history, redo }));
        Some(edit)
    }

    pub fn can(&self, redo: bool) -> bool {
        if redo { self.undone.events > 0 } else { self.done.events > 0 }
    }
}

/// Where the first change was, to go there when it is brought back.
fn from_changes(change: &Change, doc: &Node, otherwise: &Selection) -> Selection {
    for (step, map) in change.steps.iter().zip(change.mapping.maps()) {
        let mut end = None;
        map.for_each(&mut |(_, to), _| end = Some(to));
        let end = end.or(match step {
            Step::AddMark { to, .. } | Step::RemoveMark { to, .. } => Some(*to),
            Step::Marks(steps) => steps.first().and_then(|step| match step {
                Step::AddMark { to, .. } | Step::RemoveMark { to, .. } => Some(*to),
                _ => None,
            }),
            _ => None,
        });
        if let Some(end) = end.filter(|end| *end <= doc.content().size()) {
            return Selection::near_at(doc, end, true);
        }
    }
    otherwise.clone()
}
