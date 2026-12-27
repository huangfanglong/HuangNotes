//! Changes of the structure: lifting, wrapping, splitting and joining blocks.

use serde_json::Value;

use super::marks::line_ends_in;
use super::{Change, Step};
use crate::model::{Fragment, Kind, Match, Node, NodeRange, Pos, Slice};

/// A node to put around others.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrap {
    pub kind: Kind,
    pub attrs: Value,
}

impl From<Kind> for Wrap {
    fn from(kind: Kind) -> Self {
        Self { kind, attrs: Value::Null }
    }
}

fn can_cut(node: &Node, start: usize, end: usize) -> bool {
    let none = Fragment::default();
    (start == 0 || node.can_replace_all(start, node.len(), &none))
        && (end == node.len() || node.can_replace_all(0, end, &none))
}

/// How far out the blocks of a range can be taken.
pub fn lift_target(range: &NodeRange) -> Option<usize> {
    let content = range.content();
    let (mut before, mut after) = (0, 0);
    for depth in (0..=range.depth).rev() {
        let node = range.from.node(depth);
        let index = range.from.index(depth) + before;
        let end = range.to.index_after(depth) - after;
        if depth < range.depth && node.can_replace_all(index, end, &content) {
            return Some(depth);
        }
        if depth == 0 || node.kind().is_isolating() || !can_cut(node, index, end) {
            return None;
        }
        before = usize::from(index > 0);
        after = usize::from(end < node.len());
    }
    None
}

/// What has to go around the blocks of a range so that they are in a node of this kind.
/// `inner` can be another range that gets the innermost of them.
pub fn find_wrapping(range: &NodeRange, wrap: Wrap, inner: &NodeRange) -> Option<Vec<Wrap>> {
    let around = range.parent().match_at(range.start_index()).wrapping(wrap.kind)?;
    let outer = around.first().copied().unwrap_or(wrap.kind);
    if !range.parent().can_replace_with(range.start_index(), range.end_index(), outer) {
        return None;
    }
    let parent = inner.parent();
    let inside = Match::of(wrap.kind).wrapping(parent.child(inner.start_index()).kind())?;
    let last = inside.last().copied().unwrap_or(wrap.kind);
    Match::of(last).through(parent.content(), inner.start_index(), inner.end_index()).filter(|m| m.can_end())?;
    Some(around.into_iter().map(Wrap::from).chain([wrap]).chain(inside.into_iter().map(Wrap::from)).collect())
}

/// Whether the node at a position can be split there, `depth` nodes deep. `after` says
/// what the new ones are, from the outside in, where they aren't like those before.
pub fn can_split(doc: &Node, pos: usize, depth: usize, after: &[Option<Wrap>]) -> bool {
    let at = doc.resolve(pos);
    let Some(base) = at.depth().checked_sub(depth) else { return false };
    let (parent, index) = (at.parent(), at.index(at.depth()));
    let none = Fragment::default();
    let inner = after.last().and_then(|a| a.as_ref()).map_or(parent.kind(), |a| a.kind);
    let rest = parent.content().by_index(index, parent.len());
    if parent.kind().is_isolating()
        || !parent.can_replace_all(index, parent.len(), &none)
        || !Node::may_hold(inner, &rest)
    {
        return false;
    }
    let given = |i: isize| usize::try_from(i).ok().and_then(|i| after.get(i)).and_then(Option::as_ref);
    let mut i = depth as isize - 2;
    for d in (base + 1..at.depth()).rev() {
        let (node, index) = (at.node(d), at.index(d));
        if node.kind().is_isolating() {
            return false;
        }
        let mut rest = node.content().by_index(index, node.len());
        if let Some(child) = given(i + 1) {
            rest = rest.replace(0, Node::with(child.kind, &child.attrs, Fragment::default()));
        }
        let kind = given(i).map_or(node.kind(), |wrap| wrap.kind);
        if !node.can_replace_all(index + 1, node.len(), &none) || !Node::may_hold(kind, &rest) {
            return false;
        }
        i -= 1;
    }
    let index = at.index_after(base);
    let kind = given(0).map_or_else(|| at.node(base + 1).kind(), |wrap| wrap.kind);
    at.node(base).can_replace_with(index, index, kind)
}

fn appends(a: &Node, b: &Node) -> bool {
    let kind = |node: &Node| if node.kind() == Kind::HardBreak { Kind::Text } else { node.kind() };
    let mut fits = Some(a.match_at(a.len()));
    for node in b.content().iter() {
        fits = fits.and_then(|m| m.step(kind(node)));
        if fits.is_none() || !a.allows_marks(node.marks()) {
            return false;
        }
    }
    fits.is_some_and(|m| m.can_end())
}

fn joinable(a: Option<&Node>, b: Option<&Node>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if !a.kind().is_leaf() && appends(a, b))
}

pub fn can_join(doc: &Node, pos: usize) -> bool {
    let at = doc.resolve(pos);
    let index = at.index(at.depth());
    joinable(at.node_before().as_ref(), at.node_after().as_ref())
        && at.parent().can_replace_all(index, index + 1, &Fragment::default())
}

/// The nearest place around a position where two blocks can become one.
pub fn join_point(doc: &Node, mut pos: usize, forward: bool) -> Option<usize> {
    let at = doc.resolve(pos);
    for d in (0..=at.depth()).rev() {
        let mut index = at.index(d);
        let node = at.node(d);
        let (before, after) = if d == at.depth() {
            (at.node_before(), at.node_after())
        } else if forward {
            index += 1;
            (Some(at.node(d + 1).clone()), node.content().get(index).cloned())
        } else {
            (index.checked_sub(1).and_then(|i| node.content().get(i)).cloned(), Some(at.node(d + 1).clone()))
        };
        let text = before.as_ref().is_some_and(|b| b.kind().is_textblock());
        if !text
            && joinable(before.as_ref(), after.as_ref())
            && node.can_replace_all(index, index + 1, &Fragment::default())
        {
            return Some(pos);
        }
        if d > 0 {
            pos = if forward { at.after(d) } else { at.before(d) };
        }
    }
    None
}

/// The nearest place around a position where a node of this kind can go.
pub fn insert_point(doc: &Node, pos: usize, kind: Kind) -> Option<usize> {
    let at = doc.resolve(pos);
    let fits = |d: usize, index: usize| at.node(d).can_replace_with(index, index, kind);
    if fits(at.depth(), at.index(at.depth())) {
        return Some(pos);
    }
    if at.offset == 0 {
        for d in (0..at.depth()).rev() {
            let index = at.index(d);
            if fits(d, index) {
                return Some(at.before(d + 1));
            }
            if index > 0 {
                return None;
            }
        }
    }
    if at.offset == at.parent().content().size() {
        for d in (0..at.depth()).rev() {
            let index = at.index_after(d);
            if fits(d, index) {
                return Some(at.after(d + 1));
            }
            if index < at.node(d).len() {
                return None;
            }
        }
    }
    None
}

/// Whether lines in a text of this kind end with a sign in the text, and whether they can
/// end with a break instead.
fn breaks(kind: Kind) -> Option<bool> {
    match kind {
        Kind::CodeBlock => Some(false),
        kind if kind.is_textblock() => Some(true),
        _ => None,
    }
}

impl Change {
    /// Takes the blocks of a range out of the nodes around them.
    pub fn lift(&mut self, range: &NodeRange, target: usize) {
        let NodeRange { from, to, depth } = range;
        let (gap_from, gap_to) = (from.before(depth + 1), to.after(depth + 1));
        let (mut start, mut end) = (gap_from, gap_to);
        let (mut before, mut open_start, mut splitting) = (Fragment::default(), 0, false);
        for d in (target + 1..=*depth).rev() {
            if splitting || from.index(d) > 0 {
                splitting = true;
                before = from.node(d).copy(before).into();
                open_start += 1;
            } else {
                start -= 1;
            }
        }
        let (mut after, mut open_end) = (Fragment::default(), 0);
        splitting = false;
        for d in (target + 1..=*depth).rev() {
            if splitting || to.after(d + 1) < to.end(d) {
                splitting = true;
                after = to.node(d).copy(after).into();
                open_end += 1;
            } else {
                end += 1;
            }
        }
        let insert = before.size() - open_start;
        let slice = Slice::new(before.append(&after), open_start, open_end);
        self.try_step(Step::Around { from: start, to: end, gap_from, gap_to, slice, insert, structure: true });
    }

    pub fn wrap(&mut self, range: &NodeRange, wraps: &[Wrap]) {
        let content = wraps
            .iter()
            .rev()
            .fold(Fragment::default(), |inner, wrap| Node::with(wrap.kind, &wrap.attrs, inner).into());
        let (from, to) = (range.start(), range.end());
        let slice = Slice::closed(content);
        self.try_step(Step::Around {
            from,
            to,
            gap_from: from,
            gap_to: to,
            slice,
            insert: wraps.len(),
            structure: true,
        });
    }

    /// Makes all texts between two positions into another kind.
    pub fn set_block(&mut self, from: usize, to: usize, kind: Kind, attrs: &dyn Fn(&Node) -> Value) {
        let since = self.steps.len();
        let mut blocks = Vec::new();
        self.doc.between(from, to, &mut |node, pos, _| {
            if node.kind().is_textblock() {
                blocks.push((node.clone(), pos));
            }
            !node.kind().is_textblock()
        });
        for (node, pos) in blocks {
            let attrs = attrs(&node);
            let here = self.doc.resolve(self.moved(pos, true, since));
            let index = here.index(here.depth());
            if node.has_markup(kind, &attrs) || !here.parent().can_replace_with(index, index + 1, kind) {
                continue;
            }
            let convert = breaks(kind);
            if convert == Some(false) {
                self.breaks_to_text(&node, pos, since);
            }
            self.clear_unfit(self.moved(pos, true, since), kind, Match::of(kind), convert.is_none());
            let (start, end) = (self.moved(pos, true, since), self.moved(pos + node.size(), true, since));
            let slice =
                Slice::closed(Node::with(kind, &kind.known(&attrs), Fragment::default()).marked(node.marks().clone()));
            self.try_step(Step::Around {
                from: start,
                to: end,
                gap_from: start + 1,
                gap_to: end - 1,
                slice,
                insert: 1,
                structure: true,
            });
            if convert == Some(true) {
                self.text_to_breaks(&node, pos, since);
            }
        }
    }

    fn text_to_breaks(&mut self, node: &Node, pos: usize, since: usize) {
        let mut at = pos + 1;
        for child in node.content().iter() {
            for i in child
                .text()
                .into_iter()
                .flat_map(|text| text.char_indices())
                .filter(|(_, c)| matches!(c, '\r' | '\n'))
                .map(|(i, _)| i)
            {
                let start = self.moved(at + i, true, since);
                self.replace_with(start, start + 1, Node::new(Kind::HardBreak, Fragment::default()));
            }
            at += child.size();
        }
    }

    fn breaks_to_text(&mut self, node: &Node, pos: usize, since: usize) {
        let mut at = pos + 1;
        for child in node.content().iter() {
            if child.kind() == Kind::HardBreak {
                let start = self.moved(at, true, since);
                self.replace_with(start, start + 1, Node::words("\n"));
            }
            at += child.size();
        }
    }

    pub fn split(&mut self, pos: usize, depth: usize, after: &[Option<Wrap>]) {
        let at = self.doc.resolve(pos);
        let (mut before, mut behind) = (Fragment::default(), Fragment::default());
        for (i, d) in (at.depth() - depth + 1..=at.depth()).enumerate().collect::<Vec<_>>().into_iter().rev() {
            before = at.node(d).copy(before).into();
            behind = match after.get(i).and_then(Option::as_ref) {
                Some(wrap) => Node::with(wrap.kind, &wrap.attrs, behind).into(),
                None => at.node(d).copy(behind).into(),
            };
        }
        let slice = Slice::new(before.append(&behind), depth, depth);
        self.try_step(Step::Replace { from: pos, to: pos, slice, structure: true });
    }

    /// Makes one block of the two around a position. Says whether that was possible.
    pub fn join(&mut self, pos: usize, depth: usize) -> bool {
        let since = self.steps.len();
        let before: Pos = self.doc.resolve(pos - depth);
        let kind = before.parent().kind();
        let convert = breaks(kind);
        if convert == Some(false) {
            let after = self.doc.resolve(pos + depth);
            if after.depth() == 0 {
                return false;
            }
            let (node, at) = (after.parent().clone(), after.before(after.depth()));
            self.breaks_to_text(&node, at, since);
        }
        if kind.is_textblock() {
            let fits = before.parent().match_at(before.index(before.depth()));
            self.clear_unfit(pos + depth - 1, kind, fits, convert.is_none());
        }
        let start = self.moved(pos - depth, true, since);
        let end = self.moved(pos + depth, false, since);
        if !self.try_step(Step::Replace { from: start, to: end, slice: Slice::default(), structure: true }) {
            return false;
        }
        let joined = self.doc.resolve(start);
        if convert == Some(true)
            && joined.depth() > 0
            && joined.parent().content().iter().any(|n| n.text().is_some_and(|t| !line_ends_in(t).is_empty()))
        {
            let (node, at, since) = (joined.parent().clone(), joined.before(joined.depth()), self.steps.len());
            self.text_to_breaks(&node, at, since);
        }
        true
    }
}
