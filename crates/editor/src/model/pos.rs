//! A position with everything around it.

use super::{Fragment, Kind, Marks, Node};

struct Level {
    node: Node,
    index: usize,
    /// Where the child begins that the position is in or before.
    child: usize,
}

/// A position in a document that is known, and what it is in.
pub struct Pos {
    pub pos: usize,
    /// Counted from where its innermost node begins.
    pub offset: usize,
    path: Vec<Level>,
}

impl Node {
    /// Panics for a position outside, like an index into a list.
    pub fn resolve(&self, pos: usize) -> Pos {
        assert!(pos <= self.content().size(), "position {pos} in a document of {}", self.content().size());
        let mut path = Vec::new();
        let (mut node, mut start, mut offset) = (self.clone(), 0, pos);
        loop {
            let (index, at) = node.content().find(offset);
            let inside = offset - at;
            let next = if inside > 0 { node.content().get(index).cloned() } else { None };
            path.push(Level { node, index, child: start + at });
            match next {
                Some(next) if !next.is_text() => {
                    node = next;
                    offset = inside - 1;
                    start += at + 1;
                }
                _ => return Pos { pos, offset, path },
            }
        }
    }
}

impl Pos {
    pub fn depth(&self) -> usize {
        self.path.len() - 1
    }

    pub fn node(&self, depth: usize) -> &Node {
        &self.path[depth].node
    }

    pub fn parent(&self) -> &Node {
        self.node(self.depth())
    }

    pub fn doc(&self) -> &Node {
        self.node(0)
    }

    pub fn index(&self, depth: usize) -> usize {
        self.path[depth].index
    }

    pub fn index_after(&self, depth: usize) -> usize {
        self.index(depth) + usize::from(depth != self.depth() || self.text_offset() > 0)
    }

    /// Where the node at this depth begins, inside of it.
    pub fn start(&self, depth: usize) -> usize {
        if depth == 0 { 0 } else { self.path[depth - 1].child + 1 }
    }

    pub fn end(&self, depth: usize) -> usize {
        self.start(depth) + self.node(depth).content().size()
    }

    /// Right before the node at this depth, which isn't the document.
    pub fn before(&self, depth: usize) -> usize {
        if depth == self.depth() + 1 { self.pos } else { self.path[depth - 1].child }
    }

    pub fn after(&self, depth: usize) -> usize {
        if depth == self.depth() + 1 { self.pos } else { self.path[depth - 1].child + self.node(depth).size() }
    }

    /// How far it is inside of a text.
    pub fn text_offset(&self) -> usize {
        self.pos - self.path[self.depth()].child
    }

    pub fn node_after(&self) -> Option<Node> {
        let child = self.parent().content().get(self.index(self.depth()))?;
        let inside = self.text_offset();
        Some(if inside > 0 { child.cut(inside, child.size()) } else { child.clone() })
    }

    pub fn node_before(&self) -> Option<Node> {
        let (index, inside) = (self.index(self.depth()), self.text_offset());
        if inside > 0 {
            return Some(self.parent().child(index).cut(0, inside));
        }
        self.parent().content().get(index.checked_sub(1)?).cloned()
    }

    /// The marks that a text gets which is written here.
    pub fn marks(&self) -> Marks {
        let (parent, index) = (self.parent().content(), self.index(self.depth()));
        if parent.size() == 0 {
            return Marks::NONE;
        }
        if self.text_offset() > 0 {
            return parent.get(index).expect("the text it is in").marks().clone();
        }
        let before = index.checked_sub(1).and_then(|i| parent.get(i));
        let (main, other) = if before.is_some() { (before, parent.get(index)) } else { (parent.get(index), None) };
        Self::carried(main.map(Node::marks).cloned().unwrap_or_default(), other)
    }

    /// The marks of what is replaced from here to `end`.
    pub fn marks_across(&self, end: &Self) -> Option<Marks> {
        let after = self.parent().content().get(self.index(self.depth()))?;
        if after.kind().is_block() {
            return None;
        }
        Some(Self::carried(after.marks().clone(), end.parent().content().get(end.index(end.depth()))))
    }

    /// Without those that end here and don't grow.
    fn carried(marks: Marks, next: Option<&Node>) -> Marks {
        let stays =
            |mark: &&super::Mark| mark.kind.is_inclusive() || next.is_some_and(|node| node.marks().contains(mark));
        if marks.iter().all(|mark| stays(&mark)) {
            marks
        } else {
            marks.iter().filter(stays).cloned().collect::<Vec<_>>().into()
        }
    }

    /// How deep the innermost node lies that holds this and another position.
    pub fn shared_depth(&self, pos: usize) -> usize {
        (1..=self.depth()).rev().find(|d| self.start(*d) <= pos && self.end(*d) >= pos).unwrap_or(0)
    }

    /// The blocks between two positions, as deep down as possible.
    pub fn block_range<'a>(&'a self, other: &'a Self, fits: &dyn Fn(&Node) -> bool) -> Option<NodeRange<'a>> {
        if other.pos < self.pos {
            return other.block_range(self, fits);
        }
        let inline = self.parent().kind().is_textblock() || self.pos == other.pos;
        let deepest = self.depth().checked_sub(usize::from(inline))?;
        let depth = (0..=deepest).rev().find(|d| other.pos <= self.end(*d) && fits(self.node(*d)))?;
        Some(NodeRange { from: self, to: other, depth })
    }

    pub fn same_parent(&self, other: &Self) -> bool {
        self.pos - self.offset == other.pos - other.offset
    }

    /// The innermost node around it of a kind, and how deep it lies.
    pub fn around(&self, fits: impl Fn(Kind) -> bool) -> Option<usize> {
        (0..=self.depth()).rev().find(|d| fits(self.node(*d).kind()))
    }
}

/// Some neighbours in a node, given by a position in the first and one in the last.
#[derive(Clone, Copy)]
pub struct NodeRange<'a> {
    pub from: &'a Pos,
    pub to: &'a Pos,
    pub depth: usize,
}

impl NodeRange<'_> {
    pub fn start(&self) -> usize {
        self.from.before(self.depth + 1)
    }
    pub fn end(&self) -> usize {
        self.to.after(self.depth + 1)
    }
    pub fn parent(&self) -> &Node {
        self.from.node(self.depth)
    }
    pub fn start_index(&self) -> usize {
        self.from.index(self.depth)
    }
    pub fn end_index(&self) -> usize {
        self.to.index_after(self.depth)
    }
    pub fn content(&self) -> Fragment {
        self.parent().content().by_index(self.start_index(), self.end_index())
    }
}
