//! What is selected: text, a whole node, cells of a table, everything, or a place
//! between two blocks where a line can be begun.

use crate::change::Mapping;
use crate::model::{Fragment, Kind, Match, Node, Pos, Slice};
use crate::table::{self, Grid};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// From where it was begun to where it ends now. Both are the same for a caret.
    Text {
        anchor: usize,
        head: usize,
    },
    /// The node that begins here.
    Node(usize),
    /// Between blocks that no caret can go in.
    Gap(usize),
    /// All cells in the rectangle between two, given by where these begin.
    Cells {
        anchor: usize,
        head: usize,
    },
    All,
}

use Selection::{All, Cells, Gap, Text};

impl Selection {
    pub fn caret(pos: usize) -> Self {
        Text { anchor: pos, head: pos }
    }

    /// The pieces of the document that are selected, the main one first.
    pub fn ranges(&self, doc: &Node) -> Vec<(usize, usize)> {
        match *self {
            Text { anchor, head } => vec![(anchor.min(head), anchor.max(head))],
            Self::Node(pos) => vec![(pos, pos + doc.node_at(pos).map_or(0, Node::size))],
            Gap(pos) => vec![(pos, pos)],
            All => vec![(0, doc.content().size())],
            Cells { anchor, head } => {
                let (grid, start) = Grid::around(doc, head);
                let mut cells = grid.cells(grid.between(anchor - start, head - start));
                cells.retain(|cell| cell + start != head);
                cells.insert(0, head - start);
                let inside = |cell: usize| {
                    (start + cell + 1, start + cell + doc.node_at(start + cell).map_or(1, Node::size) - 1)
                };
                cells.into_iter().map(inside).collect()
            }
        }
    }

    pub fn from(&self, doc: &Node) -> usize {
        self.ranges(doc)[0].0
    }

    pub fn to(&self, doc: &Node) -> usize {
        self.ranges(doc)[0].1
    }

    /// Where it was begun, and where it moves when it is extended.
    pub fn ends(&self, doc: &Node) -> (usize, usize) {
        match *self {
            Text { anchor, head } => (anchor, head),
            _ => (self.from(doc), self.to(doc)),
        }
    }

    pub fn head(&self, doc: &Node) -> usize {
        self.ends(doc).1
    }

    pub fn is_empty(&self, doc: &Node) -> bool {
        self.ranges(doc).iter().all(|(from, to)| from == to)
    }

    /// Where the caret is, if there is one in text.
    pub fn cursor(&self) -> Option<usize> {
        match *self {
            Text { anchor, head } if anchor == head => Some(head),
            _ => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self, Text { .. })
    }

    /// The node that is selected as a whole.
    pub fn node<'a>(&self, doc: &'a Node) -> Option<&'a Node> {
        match self {
            Self::Node(pos) => doc.node_at(*pos),
            _ => None,
        }
    }

    /// The next place for a caret from here on, or a node that can be selected.
    pub fn find(pos: &Pos, forward: bool, text_only: bool) -> Option<Self> {
        if pos.parent().kind().is_textblock() {
            return Some(Self::caret(pos.pos));
        }
        let depth = pos.depth();
        find_in(pos.parent(), pos.pos, pos.index(depth), forward, text_only).or_else(|| {
            (0..depth).rev().find_map(|d| {
                let index = pos.index(d);
                let (at, index) = if forward { (pos.after(d + 1), index + 1) } else { (pos.before(d + 1), index) };
                find_in(pos.node(d), at, index, forward, text_only)
            })
        })
    }

    /// The same, but in the other direction if there is nothing in this one.
    pub fn near(pos: &Pos, forward: bool) -> Self {
        Self::find(pos, forward, false).or_else(|| Self::find(pos, !forward, false)).unwrap_or(All)
    }

    pub fn near_at(doc: &Node, pos: usize, forward: bool) -> Self {
        Self::near(&doc.resolve(pos), forward)
    }

    pub fn at_start(doc: &Node) -> Self {
        find_in(doc, 0, 0, true, false).unwrap_or(All)
    }

    pub fn at_end(doc: &Node) -> Self {
        find_in(doc, doc.content().size(), doc.len(), false, false).unwrap_or(All)
    }

    /// Text between two places, or between those closest to them where text can be.
    pub fn between(doc: &Node, anchor: usize, head: usize) -> Self {
        let (mut start, mut end) = (doc.resolve(anchor), doc.resolve(head));
        let bias = anchor >= head;
        let look =
            |pos: &Pos, forward: bool| Self::find(pos, forward, true).or_else(|| Self::find(pos, !forward, true));
        if !end.parent().kind().is_textblock() {
            match look(&end, bias) {
                Some(found) => end = doc.resolve(found.head(doc)),
                None => return Self::near(&end, bias),
            }
        }
        if !start.parent().kind().is_textblock() {
            if anchor == head {
                start = doc.resolve(end.pos);
            } else {
                let found = look(&start, !bias).map_or(end.pos, |found| found.ends(doc).0);
                start = doc.resolve(if (found < end.pos) == (anchor < head) { found } else { end.pos });
            }
        }
        Text { anchor: start.pos, head: end.pos }
    }

    /// Where it is after a change of the document that it was in.
    pub fn moved(&self, old: &Node, doc: &Node, mapping: &Mapping) -> Self {
        match *self {
            Text { anchor, head } => {
                let head = doc.resolve(mapping.map(head, true));
                if !head.parent().kind().is_textblock() {
                    return Self::near(&head, true);
                }
                let anchor = doc.resolve(mapping.map(anchor, true));
                let anchor = if anchor.parent().kind().is_textblock() { anchor.pos } else { head.pos };
                Text { anchor, head: head.pos }
            }
            Self::Node(pos) => {
                let to = mapping.result(pos, true);
                if to.gone { Self::near_at(doc, to.pos, true) } else { Self::Node(to.pos) }
            }
            Gap(pos) => {
                let pos = doc.resolve(mapping.map(pos, true));
                if gap_fits(&pos) { Gap(pos.pos) } else { Self::near(&pos, true) }
            }
            Cells { anchor, head } => {
                let to = (doc.resolve(mapping.map(anchor, true)), doc.resolve(mapping.map(head, true)));
                if !(table::at_cell(&to.0) && table::at_cell(&to.1) && table::same_table(&to.0, &to.1)) {
                    return Self::between(doc, to.0.pos, to.1.pos);
                }
                let depth = to.0.depth() - 1;
                let before = old.resolve(anchor);
                if !before.node(before.depth() - 1).is(to.0.node(depth)) {
                    let (rows, columns) = table::whole(old, anchor, head);
                    if rows {
                        return table::rows(doc, to.0.pos, to.1.pos);
                    }
                    if columns {
                        return table::columns(doc, to.0.pos, to.1.pos);
                    }
                }
                Cells { anchor: to.0.pos, head: to.1.pos }
            }
            All => All,
        }
    }

    /// The same as a mark in the history, which can lie in a document that isn't there now.
    pub(crate) fn marked(&self, mapping: &Mapping) -> Self {
        let map = |pos| mapping.map(pos, true);
        match *self {
            Text { anchor, head } => Text { anchor: map(anchor), head: map(head) },
            Self::Node(pos) => {
                let to = mapping.result(pos, true);
                if to.gone { Self::caret(to.pos) } else { Self::Node(to.pos) }
            }
            Gap(pos) => Gap(map(pos)),
            Cells { anchor, head } => Cells { anchor: map(anchor), head: map(head) },
            All => All,
        }
    }

    /// The selection in this document that comes closest to it.
    pub fn fitted(&self, doc: &Node) -> Self {
        let size = doc.content().size();
        match *self {
            Text { anchor, head } => Self::between(doc, anchor.min(size), head.min(size)),
            Self::Node(pos) => {
                let pos = doc.resolve(pos.min(size));
                let fits = pos.node_after().is_some_and(|node| node.kind().is_selectable());
                if fits { Self::Node(pos.pos) } else { Self::near(&pos, true) }
            }
            Gap(pos) => {
                let pos = doc.resolve(pos.min(size));
                if gap_fits(&pos) { Gap(pos.pos) } else { Self::near(&pos, true) }
            }
            Cells { anchor, head } => {
                let ends = (doc.resolve(anchor.min(size)), doc.resolve(head.min(size)));
                let fits = table::at_cell(&ends.0) && table::at_cell(&ends.1) && table::same_table(&ends.0, &ends.1);
                if fits { self.clone() } else { Self::near(&ends.1, true) }
            }
            All => All,
        }
    }

    /// A copy of what is selected.
    pub fn content(&self, doc: &Node) -> Slice {
        match *self {
            Text { anchor, head } => doc.slice_with_parents(anchor.min(head), anchor.max(head)),
            Self::Node(pos) => doc.node_at(pos).map_or_else(Slice::default, |node| Slice::closed(node.clone())),
            Gap(_) => Slice::default(),
            All => doc.slice_with_parents(0, doc.content().size()),
            Cells { anchor, head } => table::cut_out(doc, anchor, head),
        }
    }
}

fn find_in(node: &Node, mut pos: usize, index: usize, forward: bool, text_only: bool) -> Option<Selection> {
    if node.kind().is_textblock() {
        return Some(Selection::caret(pos));
    }
    let mut look = |child: &Node| {
        if !child.kind().is_leaf() {
            let (at, first) = if forward { (pos + 1, 0) } else { (pos - 1, child.len()) };
            if let Some(found) = find_in(child, at, first, forward, text_only) {
                return Some(found);
            }
        } else if !text_only && child.kind().is_selectable() {
            return Some(Selection::Node(if forward { pos } else { pos - child.size() }));
        }
        if forward {
            pos += child.size()
        } else {
            pos -= child.size()
        }
        None
    };
    if forward {
        node.content().iter().skip(index).find_map(look)
    } else {
        node.content().iter().take(index).rev().find_map(&mut look)
    }
}

/// Whether a caret can stand between two blocks here.
pub fn gap_fits(pos: &Pos) -> bool {
    let parent = pos.parent();
    if parent.kind().is_textblock() || !closed(pos, false) || !closed(pos, true) {
        return false;
    }
    let here = Match::of(parent.kind()).through(parent.content(), 0, pos.index(pos.depth()));
    here.and_then(Match::usual).is_some_and(Kind::is_textblock)
}

/// Whether no text begins or ends right at this side of it.
fn closed(pos: &Pos, after: bool) -> bool {
    for depth in (0..=pos.depth()).rev() {
        let parent = pos.node(depth);
        let next = if after {
            parent.content().get(pos.index_after(depth))
        } else {
            pos.index(depth).checked_sub(1).map(|i| parent.child(i))
        };
        let Some(mut node) = next else {
            if parent.kind().is_isolating() {
                return true;
            }
            continue;
        };
        loop {
            let kind = node.kind();
            if (node.is_empty() && !kind.is_textblock()) || kind.is_leaf() || kind.is_isolating() {
                return true;
            }
            if kind.is_textblock() {
                return false;
            }
            node = if after { node.child(0) } else { node.child(node.len() - 1) };
        }
    }
    true
}

/// The next place between two blocks for a caret, beginning at a position.
pub fn find_gap(doc: &Node, from: usize, forward: bool, mut must_move: bool) -> Option<usize> {
    let mut start = doc.resolve(from);
    let step = |pos: usize| if forward { pos + 1 } else { pos - 1 };
    'search: loop {
        if !must_move && gap_fits(&start) {
            return Some(start.pos);
        }
        let mut pos = start.pos;
        let mut depth = start.depth();
        let mut next = loop {
            let parent = start.node(depth);
            let child = if forward {
                Some(start.index_after(depth)).filter(|i| *i < parent.len())
            } else {
                start.index(depth).checked_sub(1)
            };
            if let Some(child) = child {
                break parent.child(child).clone();
            }
            depth = depth.checked_sub(1)?;
            pos = step(pos);
            if gap_fits(&doc.resolve(pos)) {
                return Some(pos);
            }
        };
        loop {
            let inside = if forward { next.content().first() } else { next.content().last() };
            let Some(inside) = inside.cloned() else {
                if next.kind().is_leaf() && !next.is_text() && !next.kind().is_selectable() {
                    start = doc.resolve(if forward { pos + next.size() } else { pos - next.size() });
                    must_move = false;
                    continue 'search;
                }
                return None;
            };
            next = inside;
            pos = step(pos);
            if gap_fits(&doc.resolve(pos)) {
                return Some(pos);
            }
        }
    }
}

impl Node {
    /// What is between two positions, with everything around it up to the document.
    pub fn slice_with_parents(&self, from: usize, to: usize) -> Slice {
        if from == to {
            return Slice::default();
        }
        let (start, end) = (self.resolve(from), self.resolve(to));
        let content: Fragment = self.content().cut(start.pos, end.pos);
        Slice::new(content, start.depth(), end.depth())
    }
}
