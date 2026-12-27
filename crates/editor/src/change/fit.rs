//! Finds a place for a piece of a document where it doesn't fit as it is: nodes are
//! opened, closed, filled or wrapped until as much of it as possible is in.

use super::Step;
use crate::model::{Fragment, Kind, Match, Node, Pos, Slice};
use serde_json::Value;

/// The step that puts a piece between two positions, or nothing if that changes nothing.
pub(super) fn replace_step(doc: &Node, from: usize, to: usize, slice: &Slice) -> Option<Step> {
    if from == to && slice.size() == 0 {
        return None;
    }
    let (start, end) = (doc.resolve(from), doc.resolve(to));
    if fits_as_it_is(&start, &end, slice) {
        return Some(Step::replace(from, to, slice.clone()));
    }
    Fitter::new(&start, &end, slice.clone()).fit()
}

pub(super) fn fits_as_it_is(from: &Pos, to: &Pos, slice: &Slice) -> bool {
    slice.open_start == 0
        && slice.open_end == 0
        && from.start(from.depth()) == to.start(to.depth())
        && from.parent().can_replace_all(from.index(from.depth()), to.index(to.depth()), &slice.content)
}

/// An open node at the end of what is placed, and what can come next in it.
#[derive(Clone, Copy)]
struct Open {
    kind: Kind,
    fits: Match,
}

struct Fitter<'a> {
    from: &'a Pos,
    to: &'a Pos,
    left: Slice,
    frontier: Vec<Open>,
    placed: Fragment,
}

/// How something of the piece can go into one of the open nodes.
struct Found {
    /// How deep in the piece the nodes are, and which of the open nodes takes them.
    piece: usize,
    open: usize,
    parent: Option<Node>,
    before: Option<Fragment>,
    wrap: Option<Vec<Kind>>,
}

struct Close {
    depth: usize,
    fit: Fragment,
    /// Goes on behind the node at this depth.
    past: Option<usize>,
}

impl<'a> Fitter<'a> {
    fn new(from: &'a Pos, to: &'a Pos, left: Slice) -> Self {
        let open = |d: usize| Open { kind: from.node(d).kind(), fits: from.node(d).match_at(from.index_after(d)) };
        let placed = (1..=from.depth()).rev().fold(Fragment::default(), |inner, d| from.node(d).copy(inner).into());
        Self { from, to, left, frontier: (0..=from.depth()).map(open).collect(), placed }
    }

    fn depth(&self) -> usize {
        self.frontier.len() - 1
    }

    fn fit(mut self) -> Option<Step> {
        while self.left.size() > 0 {
            match self.find() {
                Some(found) => self.place(found),
                None => {
                    if !self.open_more() {
                        self.drop_node();
                    }
                }
            }
        }
        // The rest of the text behind may have to come along, without what is around it.
        let inline = self.must_move_inline();
        let placed = self.placed.size() - self.depth() - self.from.depth();
        let moved = inline.map(|pos| self.from.doc().resolve(pos));
        let end = self.close(moved.as_ref().unwrap_or(self.to))?;
        let (mut content, mut open_start, mut open_end) = (self.placed, self.from.depth(), end.depth());
        while open_start > 0 && open_end > 0 && content.len() == 1 {
            let inner = content.first().expect("there is one").content().clone();
            content = inner;
            open_start -= 1;
            open_end -= 1;
        }
        let slice = Slice::new(content, open_start, open_end);
        if let Some(pos) = inline {
            let end = self.to.end(self.to.depth());
            return Some(Step::Around {
                from: self.from.pos,
                to: pos,
                gap_from: self.to.pos,
                gap_to: end,
                slice,
                insert: placed,
                structure: false,
            });
        }
        (slice.size() > 0 || self.from.pos != self.to.pos).then(|| Step::replace(self.from.pos, end.pos, slice))
    }

    fn find(&self) -> Option<Found> {
        let mut start_depth = self.left.open_start;
        let (mut content, mut open_end) = (&self.left.content, self.left.open_end);
        for d in 0..start_depth {
            let node = content.first()?;
            if content.len() > 1 {
                open_end = 0;
            }
            if node.kind().is_isolating() && open_end <= d {
                start_depth = d;
                break;
            }
            content = node.content();
        }
        for wrapping in [false, true] {
            let deepest = if wrapping { self.left.open_start } else { start_depth };
            for piece in (0..=deepest).rev() {
                let parent = piece.checked_sub(1).and_then(|d| content_at(&self.left.content, d).first());
                let nodes = parent.map_or(&self.left.content, Node::content);
                let first = nodes.first();
                for open in (0..=self.depth()).rev() {
                    let Open { kind, fits } = self.frontier[open];
                    let found = |before, wrap| Some(Found { piece, open, parent: parent.cloned(), before, wrap });
                    match first {
                        Some(first) if !wrapping => {
                            if fits.step(first.kind()).is_some() {
                                return found(None, None);
                            }
                            if let Some(before) = fits.fill(&first.clone().into(), false, 0) {
                                return found(Some(before), None);
                            }
                        }
                        None if !wrapping && parent.is_some_and(|p| like(kind, p.kind())) => return found(None, None),
                        Some(first) if wrapping => {
                            if let Some(wrap) = fits.wrapping(first.kind()) {
                                return found(None, Some(wrap));
                            }
                        }
                        _ => {}
                    }
                    if parent.is_some_and(|parent| fits.step(parent.kind()).is_some()) {
                        break;
                    }
                }
            }
        }
        None
    }

    fn open_more(&mut self) -> bool {
        let Slice { content, open_start, open_end } = &self.left;
        if max_open(content, true) <= *open_start {
            return false;
        }
        let more = usize::from(self.left.size() > 1 && max_open(content, false) > *open_end);
        self.left = Slice::new(content.clone(), open_start + 1, open_end + more);
        true
    }

    fn drop_node(&mut self) {
        let Slice { content, open_start, open_end } = &self.left;
        let inner = content_at(content, *open_start);
        self.left = if inner.len() <= 1 && *open_start > 0 {
            let at_end = content.size() - open_start <= open_start + inner.size();
            Slice::new(
                drop_from(content, open_start - 1, 1),
                open_start - 1,
                if at_end { open_start - 1 } else { *open_end },
            )
        } else {
            Slice::new(drop_from(content, *open_start, 1), *open_start, *open_end)
        };
    }

    fn place(&mut self, Found { piece, open, parent, before, wrap }: Found) {
        while self.depth() > open {
            self.close_frontier();
        }
        for kind in wrap.unwrap_or_default() {
            self.open_frontier(kind, &Value::Null, None);
        }
        // After wrapping, nothing goes in yet. The next round finds the new nodes.
        let slice = self.left.clone();
        let nodes = parent.as_ref().map_or(&slice.content, Node::content).clone();
        let open_start = slice.open_start as isize - piece as isize;
        let Open { mut fits, kind } = self.frontier[open];
        let mut add: Vec<Node> = Vec::new();
        if let Some(before) = before {
            fits = fits.through(&before, 0, before.len()).unwrap_or(fits);
            add.extend(before.iter().cloned());
        }
        let mut open_end = (nodes.size() + piece) as isize - (slice.content.size() - slice.open_end) as isize;
        let mut taken = 0;
        while let Some(next) = nodes.get(taken) {
            let Some(after) = fits.step(next.kind()) else { break };
            taken += 1;
            // What is open and empty isn't worth keeping.
            if taken > 1 || open_start == 0 || next.content().size() > 0 {
                fits = after;
                let next = next.marked(next.marks().allowed_in_or_block(kind));
                add.push(close_start(
                    &next,
                    if taken == 1 { open_start } else { 0 },
                    if taken == nodes.len() { open_end } else { -1 },
                ));
            }
        }
        let all = taken == nodes.len();
        if !all {
            open_end = -1;
        }
        let last = add.last().cloned();
        self.placed = add_to(&self.placed, open, &add.into());
        self.frontier[open].fits = fits;
        if all
            && open_end < 0
            && self.frontier.len() > 1
            && parent.as_ref().is_some_and(|p| p.kind() == self.frontier[self.depth()].kind)
        {
            self.close_frontier();
        }
        let mut node = last;
        for _ in 0..open_end.max(0) {
            let Some(current) = node else { break };
            self.frontier.push(Open { kind: current.kind(), fits: current.match_at(current.len()) });
            node = current.content().last().cloned();
        }
        self.left = if !all {
            Slice::new(drop_from(&slice.content, piece, taken), piece, slice.open_end)
        } else if piece == 0 {
            Slice::default()
        } else {
            Slice::new(
                drop_from(&slice.content, piece - 1, 1),
                piece - 1,
                if open_end < 0 { slice.open_end } else { piece - 1 },
            )
        };
    }

    fn must_move_inline(&self) -> Option<usize> {
        let to = self.to;
        if !to.parent().kind().is_textblock() {
            return None;
        }
        let top = self.frontier[self.depth()];
        if !top.kind.is_textblock()
            || content_after_fits(to, to.depth(), top, false).is_none()
            || (to.depth() == self.depth() && self.close_level(to).is_some_and(|level| level.depth == self.depth()))
        {
            return None;
        }
        let mut depth = to.depth();
        let mut after = to.after(depth);
        while depth > 1 {
            depth -= 1;
            if after != to.end(depth) {
                break;
            }
            after += 1;
        }
        Some(after)
    }

    fn close_level(&self, to: &Pos) -> Option<Close> {
        (0..=self.depth().min(to.depth())).rev().find_map(|i| {
            let drop_inner = i < to.depth() && to.end(i + 1) == to.pos + (to.depth() - (i + 1));
            let fit = content_after_fits(to, i, self.frontier[i], drop_inner)?;
            let outer =
                (0..i).rev().all(|d| content_after_fits(to, d, self.frontier[d], true).is_some_and(|f| f.is_empty()));
            outer.then(|| Close { depth: i, fit, past: drop_inner.then(|| to.after(i + 1)) })
        })
    }

    fn close(&mut self, to: &Pos) -> Option<Pos> {
        let Close { depth, fit, past } = self.close_level(to)?;
        while self.depth() > depth {
            self.close_frontier();
        }
        if !fit.is_empty() {
            self.placed = add_to(&self.placed, depth, &fit);
        }
        let to = to.doc().resolve(past.unwrap_or(to.pos));
        for d in depth + 1..=to.depth() {
            let node = to.node(d);
            let add = Match::of(node.kind()).fill(node.content(), true, to.index(d));
            self.open_frontier(node.kind(), &node.attrs().value(), add);
        }
        Some(to)
    }

    fn open_frontier(&mut self, kind: Kind, attrs: &Value, content: Option<Fragment>) {
        let depth = self.depth();
        let top = &mut self.frontier[depth];
        top.fits = top.fits.step(kind).unwrap_or(top.fits);
        self.placed = add_to(&self.placed, depth, &Node::with(kind, attrs, content.unwrap_or_default()).into());
        self.frontier.push(Open { kind, fits: Match::of(kind) });
    }

    fn close_frontier(&mut self) {
        let Some(open) = self.frontier.pop() else { return };
        let add = open.fits.fill(&Fragment::default(), true, 0).unwrap_or_default();
        if !add.is_empty() {
            self.placed = add_to(&self.placed, self.frontier.len(), &add);
        }
    }
}

fn like(a: Kind, b: Kind) -> bool {
    a == b || Match::of(a).is_like(Match::of(b))
}

fn drop_from(content: &Fragment, depth: usize, count: usize) -> Fragment {
    match content.first() {
        Some(first) if depth > 0 => content.replace(0, first.copy(drop_from(first.content(), depth - 1, count))),
        _ => content.by_index(count, content.len()),
    }
}

fn add_to(content: &Fragment, depth: usize, add: &Fragment) -> Fragment {
    match content.last() {
        Some(last) if depth > 0 => {
            content.replace(content.len() - 1, last.copy(add_to(last.content(), depth - 1, add)))
        }
        _ => content.append(add),
    }
}

fn content_at(content: &Fragment, depth: usize) -> &Fragment {
    (0..depth).fold(content, |content, _| content.first().map_or(content, Node::content))
}

fn close_start(node: &Node, open_start: isize, open_end: isize) -> Node {
    if open_start <= 0 {
        return node.clone();
    }
    let mut content = node.content().clone();
    if open_start > 1
        && let Some(first) = content.first()
    {
        let end = if content.len() == 1 { open_end - 1 } else { 0 };
        content = content.replace(0, close_start(first, open_start - 1, end));
    }
    let start = Match::of(node.kind());
    content = start.fill(&content, false, 0).unwrap_or_default().append(&content);
    if open_end <= 0 {
        let after = start.through(&content, 0, content.len()).unwrap_or(start);
        content = content.append(&after.fill(&Fragment::default(), true, 0).unwrap_or_default());
    }
    node.copy(content)
}

fn content_after_fits(to: &Pos, depth: usize, open: Open, past: bool) -> Option<Fragment> {
    let node = to.node(depth);
    let index = if past { to.index_after(depth) } else { to.index(depth) };
    if index == node.len() && !like(open.kind, node.kind()) {
        return None;
    }
    let fit = open.fits.fill(node.content(), true, index)?;
    let marks_fit =
        node.content().iter().skip(index).all(|child| child.marks().iter().all(|mark| open.kind.allows(mark.kind)));
    marks_fit.then_some(fit)
}

pub(super) fn max_open(content: &Fragment, start: bool) -> usize {
    let (mut count, mut content) = (0, content);
    while let Some(node) = if start { content.first() } else { content.last() } {
        if node.kind().is_leaf() {
            break;
        }
        count += 1;
        content = node.content();
    }
    count
}
