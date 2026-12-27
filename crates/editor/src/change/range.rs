//! Replacing and deleting what somebody selected. More than the plain steps, this asks
//! what was meant: a heading copied as a whole stays one, and a list that is selected
//! from its first to its last letter goes completely.

use super::fit::fits_as_it_is;
use super::{Change, Step, insert_point};
use crate::model::{Fragment, Match, Node, Pos, Slice};

/// The depths at which a range covers all of a node.
fn covered(from: &Pos, to: &Pos) -> Vec<usize> {
    let mut out = Vec::new();
    for d in (0..=from.depth().min(to.depth())).rev() {
        let start = from.start(d);
        if start + (from.depth() - d) < from.pos
            || to.end(d) > to.pos + (to.depth() - d)
            || from.node(d).kind().is_isolating()
            || to.node(d).kind().is_isolating()
        {
            break;
        }
        let neighbours = d == from.depth()
            && d == to.depth()
            && d > 0
            && from.parent().kind().is_textblock()
            && to.parent().kind().is_textblock()
            && to.start(d - 1) + 1 == start;
        if start == to.start(d) || neighbours {
            out.push(d);
        }
    }
    out
}

fn close_fragment(
    content: &Fragment,
    depth: usize,
    old_open: usize,
    new_open: usize,
    parent: Option<&Node>,
) -> Fragment {
    let mut content = content.clone();
    if depth < old_open
        && let Some(first) = content.first().cloned()
    {
        content = content
            .replace(0, first.copy(close_fragment(first.content(), depth + 1, old_open, new_open, Some(&first))));
    }
    if let Some(parent) = parent.filter(|_| depth > new_open) {
        let start = Match::of(parent.kind());
        let filled = start.fill(&content, false, 0).unwrap_or_default().append(&content);
        let end = start.through(&filled, 0, filled.len()).and_then(|m| m.fill(&Fragment::default(), true, 0));
        content = filled.append(&end.unwrap_or_default());
    }
    content
}

impl Change {
    pub fn replace_range(&mut self, from: usize, to: usize, slice: &Slice) {
        if slice.size() == 0 {
            return self.delete_range(from, to);
        }
        let (start, end) = (self.doc.resolve(from), self.doc.resolve(to));
        if fits_as_it_is(&start, &end, slice) {
            self.try_step(Step::replace(from, to, slice.clone()));
            return;
        }
        // Positive depths can grow to the end of their node, negative ones only begin with it.
        let mut targets: Vec<isize> = covered(&start, &end).into_iter().map(|d| d as isize).collect();
        if targets.last() == Some(&0) {
            targets.pop();
        }
        let mut preferred = -(start.depth() as isize + 1);
        targets.insert(0, preferred);
        for d in (1..=start.depth()).rev() {
            let pos = start.pos as isize - 1 - (start.depth() - d) as isize;
            let kind = start.node(d).kind();
            if kind.is_defining() || kind.is_isolating() {
                break;
            }
            if targets.contains(&(d as isize)) {
                preferred = d as isize;
            } else if start.before(d) as isize == pos {
                targets.insert(1, -(d as isize));
            }
        }
        let preferred_at = targets.iter().position(|t| *t == preferred).unwrap_or(0);
        let mut left: Vec<Node> = Vec::new();
        let mut content = slice.content.clone();
        for _ in 0..=slice.open_start {
            let Some(node) = content.first().cloned() else { break };
            content = node.content().clone();
            left.push(node);
        }
        let mut preferred_depth = slice.open_start;
        for d in (0..slice.open_start).rev() {
            let Some(node) = left.get(d) else { break };
            let defining = node.kind().is_defining();
            if defining && !node.same_markup(start.node(preferred.unsigned_abs() - 1)) {
                preferred_depth = d;
            } else if defining || !node.kind().is_textblock() {
                break;
            }
        }
        for j in (0..=slice.open_start).rev() {
            let open = (j + preferred_depth + 1) % (slice.open_start + 1);
            let Some(insert) = left.get(open) else { continue };
            for i in 0..targets.len() {
                let target = targets[(i + preferred_at) % targets.len()];
                let (expand, depth) = (target >= 0, target.unsigned_abs());
                let (parent, index) = (start.node(depth - 1), start.index(depth - 1));
                if parent.can_replace_with(index, index, insert.kind()) && parent.allows_marks(insert.marks()) {
                    let content = close_fragment(&slice.content, 0, slice.open_start, open, None);
                    let to = if expand { end.after(depth) } else { to };
                    return self.replace(start.before(depth), to, &Slice::new(content, open, slice.open_end));
                }
            }
        }
        let (steps, mut from, mut to) = (self.steps.len(), from, to);
        for target in targets.into_iter().rev() {
            self.replace(from, to, slice);
            if self.steps.len() > steps {
                break;
            }
            if let Ok(depth) = usize::try_from(target) {
                from = start.before(depth);
                to = end.after(depth);
            }
        }
    }

    pub fn replace_range_with(&mut self, mut from: usize, mut to: usize, node: Node) {
        if node.kind().is_block()
            && from == to
            && self.doc.resolve(from).parent().content().size() > 0
            && let Some(point) = insert_point(&self.doc, from, node.kind())
        {
            (from, to) = (point, point);
        }
        self.replace_range(from, to, &Slice::closed(node));
    }

    pub fn delete_range(&mut self, mut from: usize, mut to: usize) {
        let (mut start, mut end) = (self.doc.resolve(from), self.doc.resolve(to));
        let texts = start.parent().kind().is_textblock() && end.parent().kind().is_textblock();
        if texts && start.start(start.depth()) != end.start(end.depth()) && start.offset == 0 && end.offset == 0 {
            let shared = start.shared_depth(to);
            let isolated = |pos: &Pos| (shared + 1..=pos.depth()).any(|d| pos.node(d).kind().is_isolating());
            if !isolated(&start) && !isolated(&end) {
                for d in (1..=start.depth()).rev() {
                    if from != start.start(d) {
                        break;
                    }
                    from = start.before(d);
                }
                for d in (1..=end.depth()).rev() {
                    if to != end.start(d) {
                        break;
                    }
                    to = end.before(d);
                }
                (start, end) = (self.doc.resolve(from), self.doc.resolve(to));
            }
        }
        let covered = covered(&start, &end);
        for (i, &depth) in covered.iter().enumerate() {
            let last = i + 1 == covered.len();
            if (last && depth == 0) || Match::of(start.node(depth).kind()).can_end() {
                return self.delete(start.start(depth), end.end(depth));
            }
            let none = Fragment::default();
            if depth > 0
                && (last
                    || start.node(depth - 1).can_replace_all(start.index(depth - 1), end.index_after(depth - 1), &none))
            {
                return self.delete(start.before(depth), end.after(depth));
            }
        }
        for d in 1..=start.depth().min(end.depth()) {
            if from - start.start(d) == start.depth() - d
                && to > start.end(d)
                && end.end(d) - to != end.depth() - d
                && start.start(d - 1) == end.start(d - 1)
                && start.node(d - 1).can_replace_all(start.index(d - 1), end.index(d - 1), &Fragment::default())
            {
                return self.delete(start.before(d), to);
            }
        }
        self.delete(from, to);
    }
}
