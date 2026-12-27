//! Laying marks over text and taking them off.

use super::step::{Step, push};
use super::{Change, fit};
use crate::model::{Fragment, Kind, Mark, MarkKind, Match, Node, Slice};

impl Change {
    pub fn add_mark(&mut self, from: usize, to: usize, mark: &Mark) {
        let mut steps = Vec::new();
        self.doc.between(from, to, &mut |node, pos, parent| {
            if node.kind().is_inline() && !node.marks().contains(mark) && parent.kind().allows(mark.kind) {
                push(&mut steps, from.max(pos), to.min(pos + node.size()), mark, true);
            }
            true
        });
        for step in steps {
            self.try_step(step);
        }
    }

    /// Takes off marks that `which` picks.
    pub fn remove_marks(&mut self, from: usize, to: usize, which: &dyn Fn(&Mark) -> bool) {
        struct Found {
            mark: Mark,
            from: usize,
            to: usize,
            step: usize,
        }
        let (mut found, mut step): (Vec<Found>, _) = (Vec::new(), 0);
        self.doc.between(from, to, &mut |node, pos, _| {
            if node.kind().is_inline() {
                step += 1;
                let end = to.min(pos + node.size());
                for mark in node.marks().iter().filter(|mark| which(mark)) {
                    match found.iter_mut().find(|f| f.step + 1 == step && f.mark == *mark) {
                        Some(before) => (before.to, before.step) = (end, step),
                        None => found.push(Found { mark: mark.clone(), from: from.max(pos), to: end, step }),
                    }
                }
            }
            true
        });
        for Found { mark, from, to, .. } in found {
            self.try_step(Step::RemoveMark { from, to, mark });
        }
    }

    pub fn remove_mark(&mut self, from: usize, to: usize, kind: MarkKind) {
        self.remove_marks(from, to, &|mark| mark.kind == kind);
    }

    /// Takes out what a node can't have once it is of another kind.
    pub(super) fn clear_unfit(&mut self, pos: usize, kind: Kind, from: Match, line_ends: bool) {
        let Some(node) = self.doc.node_at(pos).cloned() else { return };
        let (mut later, mut at, mut fits) = (Vec::new(), pos + 1, from);
        for child in node.content().iter() {
            let end = at + child.size();
            match fits.step(child.kind()) {
                None => later.push(Step::replace(at, end, Slice::default())),
                Some(next) => {
                    fits = next;
                    for mark in child.marks().iter().filter(|mark| !kind.allows(mark.kind)) {
                        self.try_step(Step::RemoveMark { from: at, to: end, mark: mark.clone() });
                    }
                    if let Some(text) = child.text().filter(|_| line_ends && kind != Kind::CodeBlock) {
                        let space = || Slice::closed(Node::text_with(" ".into(), child.marks().allowed_in(kind)));
                        for (i, end) in line_ends_in(text) {
                            later.push(Step::replace(at + i, at + end, space()));
                        }
                    }
                }
            }
            at = end;
        }
        if !fits.can_end() {
            let more = fits.fill(&Fragment::default(), true, 0).unwrap_or_default();
            if let Some(step) = fit::replace_step(&self.doc, at, at, &Slice::closed(more)) {
                self.try_step(step);
            }
        }
        for step in later.into_iter().rev() {
            self.try_step(step);
        }
    }
}

/// Where lines end in a text. What Windows writes there counts as one.
pub(super) fn line_ends_in(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let len = match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            _ => 0,
        };
        if len > 0 {
            out.push((i, i + len));
        }
        i += len.max(1);
    }
    out
}
