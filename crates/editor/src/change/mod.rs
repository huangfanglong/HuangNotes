//! Changes of a document. Each is made of steps, which can be taken back and moved
//! past other steps. Like the model, a port of ProseMirror's rules.

mod blocks;
mod fit;
mod map;
mod marks;
mod range;
mod step;

pub use blocks::{Wrap, can_join, can_split, find_wrapping, insert_point, join_point, lift_target};
pub use map::{Mapping, StepMap};
pub use step::Step;

use crate::model::{Fragment, Kind, Marks, Node, Slice, Wrong};
use serde_json::Value;

/// A document on the way from one state to another.
#[derive(Clone)]
pub struct Change {
    pub doc: Node,
    pub steps: Vec<Step>,
    /// The document before each step.
    pub docs: Vec<Node>,
    pub mapping: Mapping,
}

impl Change {
    pub fn new(doc: Node) -> Self {
        Self { doc, steps: Vec::new(), docs: Vec::new(), mapping: Mapping::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The document as it was.
    pub fn before(&self) -> &Node {
        self.docs.first().unwrap_or(&self.doc)
    }

    /// Takes a step if it is possible. A step that isn't leaves everything as it is.
    pub fn step(&mut self, step: Step) -> Result<(), Wrong> {
        let doc = step.apply(&self.doc)?;
        self.mapping.push(step.map(), None);
        self.docs.push(std::mem::replace(&mut self.doc, doc));
        self.steps.push(step);
        Ok(())
    }

    pub(crate) fn try_step(&mut self, step: Step) -> bool {
        self.step(step).is_ok()
    }

    /// The steps of another change after its own.
    pub fn extend(&mut self, more: &Self) {
        for step in &more.steps {
            self.try_step(step.clone());
        }
    }

    /// Where a position is after the steps from `since` on. `forward` decides on which
    /// side of something new it ends up.
    pub fn moved(&self, pos: usize, forward: bool, since: usize) -> usize {
        self.mapping.from(since).map(pos, forward)
    }

    /// From where to where the document is different after the steps from `since` on.
    pub fn touched(&self, since: usize) -> Option<(usize, usize)> {
        let mut all: Option<(usize, usize)> = None;
        for (i, map) in self.mapping.maps().iter().enumerate().skip(since) {
            map.for_each(&mut |_, (from, to)| {
                let (from, to) = (self.moved(from, false, i + 1), self.moved(to, true, i + 1));
                all = Some(all.map_or((from, to), |(start, end)| (start.min(from), end.max(to))));
            });
        }
        all
    }

    pub fn replace(&mut self, from: usize, to: usize, slice: &Slice) {
        if let Some(step) = fit::replace_step(&self.doc, from, to, slice) {
            self.try_step(step);
        }
    }

    pub fn replace_with(&mut self, from: usize, to: usize, content: impl Into<Fragment>) {
        self.replace(from, to, &Slice::closed(content));
    }

    pub fn delete(&mut self, from: usize, to: usize) {
        self.replace(from, to, &Slice::default());
    }

    pub fn insert(&mut self, pos: usize, content: impl Into<Fragment>) {
        self.replace_with(pos, pos, content);
    }

    /// Puts text in place of what is there, with these marks.
    pub fn insert_text(&mut self, text: &str, from: usize, to: usize, marks: Marks) {
        if text.is_empty() {
            return self.delete_range(from, to);
        }
        self.replace_range_with(from, to, Node::text_with(text.into(), marks));
    }

    /// Changes one property of a node.
    pub fn set_attr(&mut self, pos: usize, name: &str, value: Value) {
        self.try_step(Step::Attr { pos, name: name.into(), value });
    }

    /// Changes kind and properties of a node and keeps what is in it.
    pub fn set_node(&mut self, pos: usize, kind: Kind, attrs: &Value) {
        let Some(node) = self.doc.node_at(pos).cloned() else { return };
        let next = Node::with(kind, attrs, Fragment::default()).marked(node.marks().clone());
        if node.kind().is_leaf() {
            return self.replace_with(pos, pos + node.size(), next);
        }
        let end = pos + node.size();
        let slice = Slice::closed(next);
        self.try_step(Step::Around {
            from: pos,
            to: end,
            gap_from: pos + 1,
            gap_to: end - 1,
            slice,
            insert: 1,
            structure: true,
        });
    }
}
