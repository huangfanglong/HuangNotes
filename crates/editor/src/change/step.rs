//! The smallest changes. All others are made of them.

use serde_json::Value;

use super::map::{Mapping, StepMap};
use crate::model::{self, Fragment, Mark, Node, Slice, Wrong};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Puts something in place of what is between two positions. `structure` is for steps
    /// that only move the edges of nodes: they fail if there is text by now.
    Replace {
        from: usize,
        to: usize,
        slice: Slice,
        structure: bool,
    },
    /// The same, but keeps what is in a gap and moves it to `insert` in the new piece.
    Around {
        from: usize,
        to: usize,
        gap_from: usize,
        gap_to: usize,
        slice: Slice,
        insert: usize,
        structure: bool,
    },
    AddMark {
        from: usize,
        to: usize,
        mark: Mark,
    },
    RemoveMark {
        from: usize,
        to: usize,
        mark: Mark,
    },
    /// Several changes of marks that belong together.
    Marks(Vec<Self>),
    Attr {
        pos: usize,
        name: String,
        value: Value,
    },
}

use Step::*;

impl Step {
    pub fn replace(from: usize, to: usize, slice: Slice) -> Self {
        Replace { from, to, slice, structure: false }
    }

    pub fn apply(&self, doc: &Node) -> Result<Node, Wrong> {
        match self {
            Replace { from, to, slice, structure } => {
                if *structure && has_content_between(doc, *from, *to) {
                    return Err(Wrong("there is text in the way"));
                }
                doc.replace(*from, *to, slice)
            }
            Around { from, to, gap_from, gap_to, slice, insert, structure } => {
                if *structure && (has_content_between(doc, *from, *gap_from) || has_content_between(doc, *gap_to, *to))
                {
                    return Err(Wrong("there is text in the way"));
                }
                let gap = doc.slice(*gap_from, *gap_to);
                if gap.open_start > 0 || gap.open_end > 0 {
                    return Err(Wrong("the gap isn't a flat range"));
                }
                let slice =
                    slice.insert_at(*insert, &gap.content).ok_or(Wrong("the content doesn't fit into the gap"))?;
                doc.replace(*from, *to, &slice)
            }
            AddMark { from, to, mark } => {
                let old = doc.slice(*from, *to);
                let start = doc.resolve(*from);
                let parent = start.node(start.shared_depth(*to));
                let add = |node: &Node, parent: &Node| {
                    if parent.kind().allows(mark.kind) { node.marks().add(mark) } else { node.marks().clone() }
                };
                doc.replace(
                    *from,
                    *to,
                    &Slice::new(each_inline(&old.content, parent, &add), old.open_start, old.open_end),
                )
            }
            RemoveMark { from, to, mark } => {
                let old = doc.slice(*from, *to);
                let remove = |node: &Node, _: &Node| node.marks().without(mark);
                doc.replace(
                    *from,
                    *to,
                    &Slice::new(each_inline(&old.content, doc, &remove), old.open_start, old.open_end),
                )
            }
            Marks(steps) => steps.iter().try_fold(doc.clone(), |doc, step| step.apply(&doc)),
            Attr { pos, name, value } => {
                let node = doc.node_at(*pos).ok_or(Wrong("there is no node"))?;
                let next = node.copy(Fragment::default()).set(name, value.clone());
                let open = usize::from(!node.kind().is_leaf());
                doc.replace(*pos, pos + 1, &Slice::new(next.into(), 0, open))
            }
        }
    }

    pub fn map(&self) -> StepMap {
        match self {
            Replace { from, to, slice, .. } => StepMap::new(vec![(*from, to - from, slice.size())]),
            Around { from, to, gap_from, gap_to, slice, insert, .. } => {
                StepMap::new(vec![(*from, gap_from - from, *insert), (*gap_to, to - gap_to, slice.size() - insert)])
            }
            _ => StepMap::default(),
        }
    }

    /// The step that takes this one back, given the document before it.
    pub fn invert(&self, doc: &Node) -> Self {
        match self {
            Replace { from, to, slice, .. } => Self::replace(*from, from + slice.size(), doc.slice(*from, *to)),
            Around { from, to, gap_from, gap_to, slice, insert, structure } => {
                let gap = gap_to - gap_from;
                let old = doc.slice(*from, *to).remove_between(gap_from - from, gap_to - from).unwrap_or_default();
                Around {
                    from: *from,
                    to: from + slice.size() + gap,
                    gap_from: from + insert,
                    gap_to: from + insert + gap,
                    slice: old,
                    insert: gap_from - from,
                    structure: *structure,
                }
            }
            AddMark { from, to, mark } => {
                let mut steps = Vec::new();
                doc.between(*from, *to, &mut |node, pos, _| {
                    if node.kind().is_inline() {
                        let added = node.marks().add(mark);
                        if added != *node.marks() {
                            let (from, to) = ((*from).max(pos), (*to).min(pos + node.size()));
                            push(&mut steps, from, to, mark, false);
                            node.marks()
                                .iter()
                                .filter(|m| !added.contains(m))
                                .for_each(|m| push(&mut steps, from, to, m, true));
                        }
                    }
                    true
                });
                one_or_all(steps)
            }
            RemoveMark { from, to, mark } => {
                let mut steps = Vec::new();
                doc.between(*from, *to, &mut |node, pos, _| {
                    if node.kind().is_inline() && node.marks().contains(mark) {
                        push(&mut steps, (*from).max(pos), (*to).min(pos + node.size()), mark, true);
                    }
                    true
                });
                one_or_all(steps)
            }
            Marks(steps) => {
                let mut doc = doc.clone();
                let mut back = Vec::new();
                for step in steps {
                    back.push(step.invert(&doc));
                    doc = step.apply(&doc).unwrap_or(doc);
                }
                back.reverse();
                Marks(back)
            }
            Attr { pos, name, .. } => {
                let value = doc.node_at(*pos).map(|node| node.attrs().get(name).clone()).unwrap_or_default();
                Attr { pos: *pos, name: name.clone(), value }
            }
        }
    }

    /// The same step in a document that has changed meanwhile, unless its place is gone.
    pub fn moved(&self, mapping: &Mapping) -> Option<Self> {
        match self {
            Replace { from, to, slice, structure } => {
                let end = mapping.result(*to, false);
                let start = if from == to && slice.size() == 0 { end } else { mapping.result(*from, true) };
                if start.gone_across && end.gone_across {
                    return None;
                }
                Some(Replace {
                    from: start.pos,
                    to: start.pos.max(end.pos),
                    slice: slice.clone(),
                    structure: *structure,
                })
            }
            Around { from, to, gap_from, gap_to, slice, insert, structure } => {
                let (start, end) = (mapping.result(*from, true), mapping.result(*to, false));
                let gap_from = if from == gap_from { start.pos } else { mapping.map(*gap_from, false) };
                let gap_to = if to == gap_to { end.pos } else { mapping.map(*gap_to, true) };
                if (start.gone_across && end.gone_across) || gap_from < start.pos || gap_to > end.pos {
                    return None;
                }
                Some(Around {
                    from: start.pos,
                    to: end.pos,
                    gap_from,
                    gap_to,
                    slice: slice.clone(),
                    insert: *insert,
                    structure: *structure,
                })
            }
            AddMark { from, to, mark } | RemoveMark { from, to, mark } => {
                let (from, to, mark) = (mapping.map(*from, true), mapping.map(*to, false), mark.clone());
                let add = matches!(self, AddMark { .. });
                (from < to).then_some(if add { AddMark { from, to, mark } } else { RemoveMark { from, to, mark } })
            }
            Marks(steps) => {
                let steps: Vec<_> = steps.iter().filter_map(|step| step.moved(mapping)).collect();
                (!steps.is_empty()).then_some(Marks(steps))
            }
            Attr { pos, name, value } => {
                let to = mapping.result(*pos, true);
                (!to.gone_after).then(|| Attr { pos: to.pos, name: name.clone(), value: value.clone() })
            }
        }
    }

    /// One step for this and the next one, if they go together, as when writing.
    pub fn merge(&self, next: &Self) -> Option<Self> {
        match (self, next) {
            (
                Replace { from, to, slice, structure: false },
                Replace { from: from2, to: to2, slice: slice2, structure: false },
            ) => {
                if from + slice.size() == *from2 && slice.open_end == 0 && slice2.open_start == 0 {
                    let content = slice.content.append(&slice2.content);
                    return Some(Self::replace(
                        *from,
                        to + (to2 - from2),
                        Slice::new(content, slice.open_start, slice2.open_end),
                    ));
                }
                if to2 == from && slice.open_start == 0 && slice2.open_end == 0 {
                    let content = slice2.content.append(&slice.content);
                    return Some(Self::replace(*from2, *to, Slice::new(content, slice2.open_start, slice.open_end)));
                }
                None
            }
            (AddMark { from, to, mark }, AddMark { from: from2, to: to2, mark: mark2 })
                if mark == mark2 && from <= to2 && to >= from2 =>
            {
                Some(AddMark { from: *from.min(from2), to: *to.max(to2), mark: mark.clone() })
            }
            (RemoveMark { from, to, mark }, RemoveMark { from: from2, to: to2, mark: mark2 })
                if mark == mark2 && from <= to2 && to >= from2 =>
            {
                Some(RemoveMark { from: *from.min(from2), to: *to.max(to2), mark: mark.clone() })
            }
            _ => None,
        }
    }
}

fn one_or_all(mut steps: Vec<Step>) -> Step {
    if steps.len() == 1 { steps.remove(0) } else { Marks(steps) }
}

/// Adds a change of a mark, or makes the last one longer.
pub(super) fn push(steps: &mut Vec<Step>, from: usize, to: usize, mark: &Mark, add: bool) {
    match steps.last_mut() {
        Some(AddMark { to: end, mark: last, .. }) if add && *end == from && last == mark => *end = to,
        Some(RemoveMark { to: end, mark: last, .. }) if !add && *end == from && last == mark => *end = to,
        _ if add => steps.push(AddMark { from, to, mark: mark.clone() }),
        _ => steps.push(RemoveMark { from, to, mark: mark.clone() }),
    }
}

fn each_inline(content: &Fragment, parent: &Node, marks: &dyn Fn(&Node, &Node) -> model::Marks) -> Fragment {
    let change = |node: &Node| {
        let node = if node.is_empty() { node.clone() } else { node.copy(each_inline(node.content(), node, marks)) };
        if node.kind().is_inline() { node.marked(marks(&node, parent)) } else { node }
    };
    content.iter().map(change).collect::<Vec<_>>().into()
}

fn has_content_between(doc: &Node, from: usize, to: usize) -> bool {
    let start = doc.resolve(from);
    let (mut dist, mut depth) = (to - from, start.depth());
    while dist > 0 && depth > 0 && start.index_after(depth) == start.node(depth).len() {
        depth -= 1;
        dist -= 1;
    }
    let mut next = start.node(depth).content().get(start.index_after(depth));
    while dist > 0 {
        match next {
            Some(node) if !node.kind().is_leaf() => next = node.content().first(),
            _ => return true,
        }
        dist -= 1;
    }
    false
}
