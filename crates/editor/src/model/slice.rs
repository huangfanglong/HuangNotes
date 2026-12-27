//! A piece cut out of a document, and putting it in somewhere else.

use super::node::push;
use super::{Fragment, Match, Node, Pos};

/// A piece of a document. The nodes at its edges can be open: then they were cut
/// through, and join with those at the place where the piece goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slice {
    pub content: Fragment,
    pub open_start: usize,
    pub open_end: usize,
}

/// Something that can't be put there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wrong(pub &'static str);

type Result<T> = std::result::Result<T, Wrong>;

impl Slice {
    pub fn new(content: Fragment, open_start: usize, open_end: usize) -> Self {
        Self { content, open_start, open_end }
    }

    pub fn closed(content: impl Into<Fragment>) -> Self {
        Self::new(content.into(), 0, 0)
    }

    pub fn size(&self) -> usize {
        self.content.size().saturating_sub(self.open_start + self.open_end)
    }

    /// As open as it can be, but not into nodes whose edges hold.
    pub fn open(content: Fragment, into_isolating: bool) -> Self {
        let goes = |node: &&Node| !node.kind().is_leaf() && (into_isolating || !node.kind().is_isolating());
        let count = |side: &dyn Fn(&Fragment) -> Option<&Node>| {
            let mut n = 0;
            let mut next = side(&content).filter(goes);
            while let Some(node) = next {
                n += 1;
                next = side(node.content()).filter(goes);
            }
            n
        };
        let (start, end) = (count(&|f| f.first()), count(&|f| f.last()));
        Self::new(content, start, end)
    }

    /// Puts something in, if it fits there.
    pub(crate) fn insert_at(&self, pos: usize, what: &Fragment) -> Option<Self> {
        let content = insert(
            &self.content,
            pos + self.open_start,
            what,
            self.open_start as isize + 1,
            self.open_end as isize + 1,
            None,
        )?;
        Some(Self::new(content, self.open_start, self.open_end))
    }

    pub(crate) fn remove_between(&self, from: usize, to: usize) -> Result<Self> {
        Ok(Self::new(
            remove(&self.content, from + self.open_start, to + self.open_start)?,
            self.open_start,
            self.open_end,
        ))
    }
}

fn remove(content: &Fragment, from: usize, to: usize) -> Result<Fragment> {
    const UNEVEN: Wrong = Wrong("only whole nodes can be taken out");
    let ((index, offset), (index_to, offset_to)) = (content.find(from), content.find(to));
    let child = content.get(index);
    if offset == from || child.is_some_and(Node::is_text) {
        if offset_to != to && !content.get(index_to).is_some_and(Node::is_text) {
            return Err(UNEVEN);
        }
        return Ok(content.cut(0, from).append(&content.cut(to, content.size())));
    }
    let child = child.filter(|_| index == index_to).ok_or(UNEVEN)?;
    Ok(content.replace(index, child.copy(remove(child.content(), from - offset - 1, to - offset - 1)?)))
}

fn insert(
    content: &Fragment,
    dist: usize,
    what: &Fragment,
    open_start: isize,
    open_end: isize,
    parent: Option<&Node>,
) -> Option<Fragment> {
    let (index, offset) = content.find(dist);
    let child = content.get(index);
    if offset == dist || child.is_some_and(Node::is_text) {
        if parent.is_some_and(|parent| open_start <= 0 && open_end <= 0 && !parent.can_replace_all(index, index, what))
        {
            return None;
        }
        return Some(content.cut(0, dist).append(what).append(&content.cut(dist, content.size())));
    }
    let child = child?;
    let start = if index == 0 { open_start - 1 } else { 0 };
    let end = if index == content.len() - 1 { open_end - 1 } else { 0 };
    let inner = insert(child.content(), dist - offset - 1, what, start, end, Some(child))?;
    Some(content.replace(index, child.copy(inner)))
}

impl Node {
    /// The document with a piece in place of what is between two positions.
    pub fn replace(&self, from: usize, to: usize, slice: &Slice) -> Result<Self> {
        let (from, to) = (self.resolve(from), self.resolve(to));
        if slice.open_start > from.depth() {
            return Err(Wrong("the piece is deeper than its place"));
        }
        if (from.depth() - slice.open_start) as isize != to.depth() as isize - slice.open_end as isize {
            return Err(Wrong("the piece is open on one side only"));
        }
        outer(&from, &to, slice, 0)
    }
}

fn outer(from: &Pos, to: &Pos, slice: &Slice, depth: usize) -> Result<Node> {
    let (index, node) = (from.index(depth), from.node(depth));
    if index == to.index(depth) && depth < from.depth() - slice.open_start {
        let inner = outer(from, to, slice, depth + 1)?;
        return Ok(node.copy(node.content().replace(index, inner)));
    }
    if slice.content.size() == 0 {
        return close(node, two_way(from, to, depth)?);
    }
    if slice.open_start == 0 && slice.open_end == 0 && from.depth() == depth && to.depth() == depth {
        let content = from.parent().content();
        return close(
            from.parent(),
            content.cut(0, from.offset).append(&slice.content).append(&content.cut(to.offset, content.size())),
        );
    }
    let (start, end) = prepare(slice, from);
    close(node, three_way(from, &start, &end, to, depth)?)
}

fn check_join(main: &Node, sub: &Node) -> Result<()> {
    let like = main.kind() == sub.kind() || Match::of(sub.kind()).is_like(Match::of(main.kind()));
    if like { Ok(()) } else { Err(Wrong("nodes of these kinds can't be joined")) }
}

fn joinable<'a>(before: &'a Pos, after: &Pos, depth: usize) -> Result<&'a Node> {
    check_join(before.node(depth), after.node(depth))?;
    Ok(before.node(depth))
}

fn add_range(start: Option<&Pos>, end: Option<&Pos>, depth: usize, target: &mut Vec<Node>) {
    let node = end.or(start).expect("one of them is given").node(depth);
    let mut first = 0;
    let last = end.map_or(node.len(), |end| end.index(depth));
    if let Some(start) = start {
        first = start.index(depth);
        if start.depth() > depth {
            first += 1;
        } else if start.text_offset() > 0 {
            push(target, start.node_after().expect("the rest of the text"));
            first += 1;
        }
    }
    for i in first..last {
        push(target, node.child(i).clone());
    }
    if let Some(end) = end.filter(|end| end.depth() == depth && end.text_offset() > 0) {
        push(target, end.node_before().expect("the text before"));
    }
}

fn close(node: &Node, content: Fragment) -> Result<Node> {
    if Node::may_hold(node.kind(), &content) { Ok(node.copy(content)) } else { Err(Wrong("a node can't hold that")) }
}

fn three_way(from: &Pos, start: &Pos, end: &Pos, to: &Pos, depth: usize) -> Result<Fragment> {
    let open_start = if from.depth() > depth { Some(joinable(from, start, depth + 1)?) } else { None };
    let open_end = if to.depth() > depth { Some(joinable(end, to, depth + 1)?) } else { None };
    let mut content = Vec::new();
    add_range(None, Some(from), depth, &mut content);
    match (open_start, open_end) {
        (Some(a), Some(b)) if start.index(depth) == end.index(depth) => {
            check_join(a, b)?;
            push(&mut content, close(a, three_way(from, start, end, to, depth + 1)?)?);
        }
        _ => {
            if let Some(a) = open_start {
                push(&mut content, close(a, two_way(from, start, depth + 1)?)?);
            }
            add_range(Some(start), Some(end), depth, &mut content);
            if let Some(b) = open_end {
                push(&mut content, close(b, two_way(end, to, depth + 1)?)?);
            }
        }
    }
    add_range(Some(to), None, depth, &mut content);
    Ok(Fragment::new(content))
}

fn two_way(from: &Pos, to: &Pos, depth: usize) -> Result<Fragment> {
    let mut content = Vec::new();
    add_range(None, Some(from), depth, &mut content);
    if from.depth() > depth {
        let node = joinable(from, to, depth + 1)?;
        push(&mut content, close(node, two_way(from, to, depth + 1)?)?);
    }
    add_range(Some(to), None, depth, &mut content);
    Ok(Fragment::new(content))
}

/// Puts the piece into the nodes around its place, so that all are equally deep.
fn prepare(slice: &Slice, along: &Pos) -> (Pos, Pos) {
    let extra = along.depth() - slice.open_start;
    let mut node = along.node(extra).copy(slice.content.clone());
    for depth in (0..extra).rev() {
        node = along.node(depth).copy(node.into());
    }
    (node.resolve(slice.open_start + extra), node.resolve(node.content().size() - slice.open_end - extra))
}
