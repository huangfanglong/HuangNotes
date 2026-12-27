//! What a node can hold, and how far a list of nodes already fits.

use super::kind::{BLOCKS, INLINE};
use super::{Fragment, Kind, Node};
use serde_json::Value;

/// A place in what a kind of node can hold: at its beginning, or after something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    of: Kind,
    begun: bool,
}

impl Match {
    pub fn of(kind: Kind) -> Self {
        Self { of: kind, begun: false }
    }

    /// What can come next, the most usual first.
    pub fn next(self) -> &'static [Kind] {
        match (self.of, self.begun) {
            (Kind::ListItem | Kind::TaskItem, false) => &[Kind::Paragraph],
            (
                Kind::Doc | Kind::Blockquote | Kind::TableCell | Kind::TableHeader | Kind::ListItem | Kind::TaskItem,
                _,
            ) => &BLOCKS,
            (Kind::Paragraph | Kind::Heading | Kind::Figure, _) => &INLINE,
            (Kind::CodeBlock, _) => &[Kind::Text],
            (Kind::BulletList | Kind::OrderedList, _) => &[Kind::ListItem],
            (Kind::TaskList, _) => &[Kind::TaskItem],
            (Kind::Table, _) => &[Kind::TableRow],
            (Kind::TableRow, _) => &[Kind::TableCell, Kind::TableHeader],
            _ => &[],
        }
    }

    /// Whether nothing more is needed.
    pub fn can_end(self) -> bool {
        let empty = self.of.is_leaf() || self.of.is_textblock() || self.of == Kind::TableRow;
        self.begun || empty
    }

    pub fn step(self, kind: Kind) -> Option<Self> {
        self.next().contains(&kind).then_some(Self { of: self.of, begun: true })
    }

    pub fn through(self, content: &Fragment, from: usize, to: usize) -> Option<Self> {
        (from..to).try_fold(self, |m, i| m.step(content.get(i)?.kind()))
    }

    pub fn has_inline(self) -> bool {
        self.next().first().is_some_and(|kind| kind.is_inline())
    }

    /// What is made if nothing is said.
    pub fn usual(self) -> Option<Kind> {
        self.next().iter().copied().find(|kind| *kind != Kind::Text)
    }

    /// Whether two kinds of nodes can hold some of the same.
    pub fn is_like(self, other: Self) -> bool {
        self.next().iter().any(|kind| other.next().contains(kind))
    }

    /// What has to come before `after` so that it fits, and at the end if `to_end`.
    pub fn fill(self, after: &Fragment, to_end: bool, start: usize) -> Option<Fragment> {
        fn search(
            at: Match,
            after: &Fragment,
            to_end: bool,
            start: usize,
            seen: &mut Vec<Match>,
            kinds: &mut Vec<Kind>,
        ) -> bool {
            if at.through(after, start, after.len()).is_some_and(|end| !to_end || end.can_end()) {
                return true;
            }
            for &kind in at.next() {
                let next = Match { of: at.of, begun: true };
                if kind == Kind::Text || seen.contains(&next) {
                    continue;
                }
                seen.push(next);
                kinds.push(kind);
                if search(next, after, to_end, start, seen, kinds) {
                    return true;
                }
                kinds.pop();
            }
            false
        }
        let mut kinds = Vec::new();
        let found = search(self, after, to_end, start, &mut vec![self], &mut kinds);
        found.then(|| kinds.into_iter().map(|kind| Node::filled(kind, &Value::Null)).collect::<Vec<_>>().into())
    }

    /// The nodes that have to go around `target` so that it fits here.
    pub fn wrapping(self, target: Kind) -> Option<Vec<Kind>> {
        let mut seen: Vec<Kind> = Vec::new();
        let mut active: Vec<(Self, Vec<Kind>)> = vec![(self, Vec::new())];
        let mut at = 0;
        while at < active.len() {
            let (current, way) = active[at].clone();
            at += 1;
            if current.step(target).is_some() {
                return Some(way);
            }
            for &kind in current.next() {
                let next = Self { of: current.of, begun: true };
                if !kind.is_leaf() && !seen.contains(&kind) && (way.is_empty() || next.can_end()) {
                    seen.push(kind);
                    active.push((Self::of(kind), [&way[..], &[kind]].concat()));
                }
            }
        }
        None
    }
}
