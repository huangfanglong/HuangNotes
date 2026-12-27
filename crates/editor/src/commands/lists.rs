//! Lists and tasks.

use serde_json::{Value, json};

use super::base::{self, ANY, carried_marks, fitting, join_text_backward, join_text_forward};
use super::blocks::{clear_nodes, is_in, lift_out_of};
use crate::change::{Step, Wrap, can_join, can_split, find_wrapping, lift_target};
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Match, Node, NodeRange, Pos, Slice};
use crate::select::Selection;

const ITEMS: [(Kind, &[Kind]); 2] =
    [(Kind::ListItem, &[Kind::BulletList, Kind::OrderedList]), (Kind::TaskItem, &[Kind::TaskList])];

/// What a list of this kind is made of.
pub fn item_of(list: Kind) -> Kind {
    if list == Kind::TaskList { Kind::TaskItem } else { Kind::ListItem }
}

/// Puts the selected blocks into a list.
pub fn wrap_in_list(e: &mut Edit, list: Kind) -> bool {
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let Some(range) = from.block_range(&to, ANY) else { return false };
    let (mut joins, mut outer, mut inner) = (false, range, range);
    let (insert, end);
    if range.depth >= 2
        && Match::of(from.node(range.depth - 1).kind()).is_like(Match::of(list))
        && range.start_index() == 0
    {
        if from.index(range.depth - 1) == 0 {
            return false;
        }
        insert = e.doc.resolve(range.start() - 2);
        outer = NodeRange { from: &insert, to: &insert, depth: range.depth };
        if range.end_index() < range.parent().len() {
            end = e.doc.resolve(to.end(range.depth));
            inner = NodeRange { from: &from, to: &end, depth: range.depth };
        }
        joins = true;
    }
    let Some(wraps) = find_wrapping(&outer, Wrap::from(list), &inner) else { return false };
    let content =
        wraps.iter().rev().fold(Fragment::default(), |inner, wrap| Node::with(wrap.kind, &wrap.attrs, inner).into());
    let (start, end) = (inner.start(), inner.end());
    let before = if joins { 2 } else { 0 };
    let slice = Slice::closed(content);
    e.try_step(Step::Around {
        from: start - before,
        to: end,
        gap_from: start,
        gap_to: end,
        slice,
        insert: wraps.len(),
        structure: true,
    });
    let found = wraps.iter().rposition(|wrap| wrap.kind == list).map_or(0, |i| i + 1);
    let depth = wraps.len() - found;
    let mut split = start + wraps.len() - before;
    let parent = inner.parent();
    for i in inner.start_index()..inner.end_index() {
        if i > inner.start_index() && depth > 0 && can_split(&e.doc, split, depth, &[]) {
            e.split(split, depth, &[]);
            split += 2 * depth;
        }
        split += parent.child(i).size();
    }
    true
}

/// The innermost list around the selection, by its depth.
fn list_around(at: &Pos, fits: impl Fn(Kind) -> bool) -> Option<usize> {
    (1..=at.depth()).rev().find(|d| fits(at.node(*d).kind()))
}

fn numbered_alike(a: &Node, b: &Node) -> bool {
    let kind = |node: &Node| match node.attrs().get("type").as_str() {
        None | Some("1") => None,
        Some(kind) => Some(kind.to_owned()),
    };
    kind(a) == kind(b)
}

/// Makes one list of the one around the caret and one of the same kind beside it.
fn join_lists(e: &mut Edit, list: Kind) {
    for forward in [false, true] {
        let (from, _) = e.selected();
        let at = e.doc.resolve(from);
        let Some(depth) = list_around(&at, |kind| kind == list) else { return };
        let (pos, node) = (at.before(depth), at.node(depth));
        // The node that is asked about is the one that the position beside it lies in.
        let (join, other) = if forward {
            let after = at.after(depth);
            (after, e.doc.node_at(after).cloned())
        } else {
            let before = e.doc.resolve(pos.saturating_sub(1));
            if before.depth() + 1 < depth {
                continue;
            }
            (pos, if before.depth() + 1 == depth { None } else { e.doc.node_at(before.before(depth)).cloned() })
        };
        if other.is_some_and(|other| other.kind() == node.kind() && numbered_alike(&other, node))
            && can_join(&e.doc, join)
        {
            e.join(join, 1);
        }
    }
}

/// The items of a list as those of another kind. Items that can't be turned are divided.
fn converted(list: &Node, kind: Kind, item: Kind) -> Option<Vec<Node>> {
    let make = |content: &[Node]| Node::new(item, content.to_vec());
    let fits = |content: &[Node]| Node::may_hold(item, &content.to_vec().into());
    let mut out = Vec::new();
    for source in list.content().iter() {
        let mut pending: Vec<Node> = Vec::new();
        let flush = |pending: &mut Vec<Node>, out: &mut Vec<Node>| {
            if !pending.is_empty() {
                out.push(make(pending));
                pending.clear();
            }
        };
        for child in source.content().iter() {
            let (next, nested) = if child.kind().is_list() {
                let items = converted(child, kind, item)?;
                (Node::with(kind, &fitting(kind, child), items.clone().into()), Some(items))
            } else {
                (child.clone(), None)
            };
            pending.push(next);
            if fits(&pending) {
                continue;
            }
            let next = pending.pop()?;
            if !pending.is_empty() && !fits(&pending) {
                return None;
            }
            flush(&mut pending, &mut out);
            match nested {
                Some(items) => out.extend(items),
                None if fits(std::slice::from_ref(&next)) => pending.push(next),
                None => return None,
            }
        }
        flush(&mut pending, &mut out);
    }
    Some(out)
}

/// Makes a list of the selected blocks, another kind of list of a list, and plain
/// paragraphs of a list that is of this kind already.
pub fn toggle_list(e: &mut Edit, list: Kind) -> bool {
    let item = item_of(list);
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let Some(range) = from.block_range(&to, ANY) else { return false };
    let around = list_around(&from, Kind::is_list);
    let all = from.pos == 0 && to.pos == e.doc.content().size();
    let only = if all && e.doc.len() == 1 {
        e.doc.content().first().filter(|node| node.kind().is_list()).cloned()
    } else {
        None
    };
    let current = match around {
        Some(depth) => Some((from.node(depth).clone(), from.before(depth))),
        None => only.clone().map(|node| (node, 0)),
    };
    let inside = around.is_some_and(|depth| range.depth >= 1 && range.depth as isize - depth as isize <= 1);
    if let Some((node, pos)) = current.filter(|_| inside || only.is_some()) {
        if node.kind() == list {
            if only.is_some() {
                let within = Selection::between(&e.doc, 1, node.size() - 1);
                e.select(within);
            }
            return lift_item(e, item);
        }
        if Node::may_hold(list, node.content()) {
            e.set_node(pos, list, &Value::Null);
            join_lists(e, list);
            return true;
        }
        if node.content().first().is_some_and(|first| first.kind() != item) {
            let Some(items) =
                converted(&node, list, item).map(Fragment::from).filter(|items| Node::may_hold(list, items))
            else {
                return false;
            };
            let selection = e.selection();
            let (anchor, head) = selection.ends(&e.doc);
            let (anchor, head) = (e.doc.resolve(anchor), e.doc.resolve(head));
            let next = Node::new(list, items);
            e.replace_with(pos, pos + node.size(), next.clone());
            if anchor.parent().kind().is_textblock() && head.parent().kind().is_textblock() {
                let find = |text: &Node| {
                    let mut found = None;
                    next.descendants(&mut |node, pos, _| {
                        if found.is_none() && node.is(text) {
                            found = Some(pos);
                        }
                        found.is_none()
                    });
                    found
                };
                if let (Some(a), Some(b)) = (find(anchor.parent()), find(head.parent())) {
                    e.select(Selection::Text { anchor: pos + a + 2 + anchor.offset, head: pos + b + 2 + head.offset });
                }
            }
            join_lists(e, list);
            return true;
        }
    }
    let since = e.steps.len();
    if wrap_in_list(e, list) || (clear_nodes(e) && wrap_in_list(e, list)) {
        join_lists(e, list);
    }
    e.steps.len() > since
}

/// Divides an item of a list. An empty one at the end leads out of an inner list.
pub fn split_item(e: &mut Edit, item: Kind) -> bool {
    e.attempt(|e| split_item_now(e, item))
}

fn split_item_now(e: &mut Edit, item: Kind) -> bool {
    let selection = e.selection();
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let depth = from.depth();
    if selection.node(&e.doc).is_some_and(|node| node.kind().is_block()) || depth < 2 || !from.same_parent(&to) {
        return false;
    }
    let own = from.node(depth - 1).clone();
    if own.kind() != item {
        return false;
    }
    if from.parent().content().size() == 0 && own.len() == from.index_after(depth - 1) {
        if depth == 2
            || depth < 3
            || from.node(depth - 3).kind() != item
            || from.index(depth - 2) != from.node(depth - 2).len() - 1
        {
            return false;
        }
        let before = if from.index(depth - 1) > 0 {
            1
        } else if from.index(depth - 2) > 0 {
            2
        } else {
            3
        };
        let mut wrap = Fragment::default();
        for d in (depth - 3..=depth - before).rev() {
            wrap = from.node(d).copy(wrap).into();
        }
        let after = if from.index_after(depth - 1) < from.node(depth - 2).len() {
            1
        } else if from.index_after(depth - 2) < from.node(depth - 3).len() {
            2
        } else {
            3
        };
        let line = Node::with(Kind::Paragraph, &fitting(Kind::Paragraph, from.parent()), Fragment::default());
        wrap = wrap.append(&Node::new(item, line).into());
        let start = from.before(depth - (before - 1));
        e.replace(start, from.after(depth - after), &Slice::new(wrap, 4 - before, 0));
        let mut found = None;
        e.doc.between(start, e.doc.content().size(), &mut |node, pos, _| {
            if found.is_none() && node.kind().is_textblock() && node.content().size() == 0 {
                found = Some(pos + 1);
            }
            found.is_none()
        });
        if let Some(pos) = found {
            e.select_near(pos, true);
        }
        return true;
    }
    let at_end = to.pos == from.end(depth);
    let next = at_end.then(|| Wrap { kind: Kind::Paragraph, attrs: fitting(Kind::Paragraph, from.parent()) });
    let at_start = from.offset == 0 && from.index(depth - 1) == 0;
    // A task that was done stays done above a new one.
    let new_item = Wrap::from(item);
    let trailing = if at_start { Wrap { kind: item, attrs: own.attrs().value() } } else { new_item.clone() };
    let mut kinds = vec![Some(trailing)];
    kinds.extend(next.map(Some));
    let marks = carried_marks(e, &from, &to);
    let since = e.steps.len();
    e.delete(from.pos, to.pos);
    let pos = e.moved(from.pos, true, since);
    if !can_split(&e.doc, pos, 2, &[]) {
        return false;
    }
    e.split(pos, 2, &kinds);
    if at_start {
        e.set_node(from.before(depth - 1), item, &new_item.attrs);
    }
    if let Some(marks) = marks {
        e.ensure_marks(&marks);
    }
    true
}

fn holds(item: Kind) -> impl Fn(&Node) -> bool {
    move |node: &Node| node.content().first().is_some_and(|first| first.kind() == item)
}

/// Takes the selected items one level out.
pub fn lift_item(e: &mut Edit, item: Kind) -> bool {
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let holds = holds(item);
    let Some(range) = from.block_range(&to, &holds) else { return false };
    if range.depth > 0 && from.node(range.depth - 1).kind() == item {
        e.attempt(|e| lift_to_outer(e, &range))
    } else {
        e.attempt(|e| lift_out(e, &range))
    }
}

fn lift_to_outer(e: &mut Edit, range: &NodeRange) -> bool {
    let (since, end, end_of_list) = (e.steps.len(), range.end(), range.to.end(range.depth));
    let item = range.parent().child(range.end_index() - 1).kind();
    let (from, to);
    let mut range = *range;
    if end < end_of_list {
        let inner = Node::new(item, range.parent().copy(Fragment::default()));
        let slice = Slice::new(inner.into(), 1, 0);
        e.try_step(Step::Around {
            from: end - 1,
            to: end_of_list,
            gap_from: end,
            gap_to: end_of_list,
            slice,
            insert: 1,
            structure: true,
        });
        from = e.doc.resolve(range.from.pos);
        to = e.doc.resolve(end_of_list);
        range = NodeRange { from: &from, to: &to, depth: range.depth };
    }
    let Some(target) = lift_target(&range) else { return false };
    e.lift(&range, target);
    let after = e.doc.resolve(e.moved(end, false, since) - 1);
    if can_join(&e.doc, after.pos) && after.node_before().map(|n| n.kind()) == after.node_after().map(|n| n.kind()) {
        e.join(after.pos, 1);
    }
    true
}

fn lift_out(e: &mut Edit, range: &NodeRange) -> bool {
    let since = e.steps.len();
    let list = range.parent();
    let mut pos = range.end();
    for i in (range.start_index() + 1..range.end_index()).rev() {
        pos -= list.child(i).size();
        e.delete(pos - 1, pos + 1);
    }
    let start = e.doc.resolve(range.start());
    let Some(item) = start.node_after() else { return false };
    if e.moved(range.end(), true, since) != range.start() + item.size() {
        return false;
    }
    let (at_start, at_end) = (range.start_index() == 0, range.end_index() == list.len());
    let Some(depth) = start.depth().checked_sub(1) else { return false };
    let (parent, before) = (start.node(depth), start.index(depth));
    let rest = if at_end { item.content().clone() } else { item.content().append(&list.clone().into()) };
    if !parent.can_replace_all(before + usize::from(!at_start), before + 1, &rest) {
        return false;
    }
    let (from, to) = (start.pos, start.pos + item.size());
    let empty = || Fragment::from(list.copy(Fragment::default()));
    let around = if at_start { Fragment::default() } else { empty() }.append(&if at_end {
        Fragment::default()
    } else {
        empty()
    });
    let (before, after) = (usize::from(at_start), usize::from(at_end));
    let slice = Slice::new(around, 1 - before, 1 - after);
    e.try_step(Step::Around {
        from: from - before,
        to: to + after,
        gap_from: from + 1,
        gap_to: to - 1,
        slice,
        insert: 1 - before,
        structure: false,
    });
    true
}

/// Puts the selected items into the one before them.
pub fn sink_item(e: &mut Edit, item: Kind) -> bool {
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let holds = holds(item);
    let Some(range) = from.block_range(&to, &holds) else { return false };
    let Some(before) =
        range.start_index().checked_sub(1).map(|i| range.parent().child(i)).filter(|node| node.kind() == item)
    else {
        return false;
    };
    let list = range.parent().kind();
    let nested = before.content().last().is_some_and(|last| last.kind() == list);
    let inner = if nested { Fragment::from(Node::new(item, Fragment::default())) } else { Fragment::default() };
    let open = if nested { 3 } else { 1 };
    let slice = Slice::new(Node::new(item, Node::new(list, inner)).into(), open, 0);
    let (start, end) = (range.start(), range.end());
    e.try_step(Step::Around {
        from: start - open,
        to: end,
        gap_from: start,
        gap_to: end,
        slice,
        insert: 1,
        structure: true,
    })
}

/// Before an inner list, the items in it go one level out when the one above is joined
/// to them. Only where one of these has a list of its own.
pub fn hoist_nested(e: &mut Edit) -> bool {
    ITEMS.into_iter().rev().any(|(item, lists)| hoist(e, item, lists))
}

fn hoist(e: &mut Edit, item: Kind, lists: &[Kind]) -> bool {
    let selection = e.selection();
    if !selection.is_empty(&e.doc) {
        return false;
    }
    let at = e.doc.resolve(selection.from(&e.doc));
    if !at.parent().kind().is_textblock() || at.offset != at.parent().content().size() {
        return false;
    }
    let Some(depth) = (1..=at.depth()).rev().find(|d| at.node(*d).kind() == item) else { return false };
    let Some(next) = at.node(depth).content().get(at.index(depth) + 1).filter(|next| lists.contains(&next.kind()))
    else {
        return false;
    };
    if !next.content().iter().any(|child| child.kind() == item && child.len() > 1) {
        return false;
    }
    let after = at.after(at.depth());
    let Some(nested) = e.doc.resolve(after).node_after().filter(|node| lists.contains(&node.kind())) else {
        return false;
    };
    let (insert, since) = (at.after(depth), e.steps.len());
    e.delete(after, after + nested.size());
    let insert = e.moved(insert, true, since);
    e.insert(insert, nested.content().clone());
    true
}

fn item_around(at: &Pos, item: Kind) -> Option<(usize, usize)> {
    let depth = (1..=at.depth()).rev().find(|d| at.node(*d).kind() == item)?;
    Some((at.pos - (at.depth() - depth), depth))
}

/// How deep the item lies that comes next.
fn next_depth(e: &Edit, at: &Pos, item: Kind) -> Option<usize> {
    let (pos, _) = item_around(at, item)?;
    let next = pos + 4;
    if next > e.doc.content().size() {
        return None;
    }
    let next = e.doc.resolve(next);
    (1..=next.depth()).rev().find(|d| next.node(*d).kind() == item)
}

/// What the delete key does at the end of an item.
pub fn delete_in_list(e: &mut Edit) -> bool {
    let mut done = false;
    for (item, _) in ITEMS {
        done |= e.attempt(|e| delete_in(e, item));
    }
    done
}

fn delete_in(e: &mut Edit, item: Kind) -> bool {
    let selection = e.selection();
    if !is_in(&e.doc, &selection, Some(item), &Value::Null) {
        return false;
    }
    let (from, to) = e.selected();
    let at = e.doc.resolve(selection.ends(&e.doc).0);
    let Some(depth) = (1..=e.doc.resolve(from).depth()).rev().find(|d| e.doc.resolve(from).node(*d).kind() == item)
    else {
        return false;
    };
    let inside = e.doc.resolve(e.doc.resolve(from).before(depth) + 1);
    if at.pos + 1 != inside.end(inside.depth()) || from != to {
        return false;
    }
    let own = item_around(&e.doc.resolve(from), item).map(|(_, depth)| depth);
    let next = next_depth(e, &e.doc.resolve(from), item);
    match (next, own) {
        (Some(next), Some(own)) if next > own => {
            let pos = (from + 4).min(e.doc.content().size());
            let there = Selection::fitted(&Selection::caret(pos), &e.doc);
            e.select(there);
            lift_out_of(e, item) && base::join_backward(e)
        }
        (Some(next), Some(own)) if next < own => join_text_forward(e),
        _ => base::join_item_forward(e),
    }
}

/// What backspace does at the beginning of an item, or of a line behind a list.
pub fn backspace_in_list(e: &mut Edit) -> bool {
    let mut done = false;
    for (item, lists) in ITEMS {
        done |= e.attempt(|e| backspace_in(e, item, lists));
    }
    done
}

fn backspace_in(e: &mut Edit, item: Kind, lists: &[Kind]) -> bool {
    let selection = e.selection();
    let (from, to) = e.selected();
    if from != to {
        return false;
    }
    let (from, inside) = (e.doc.resolve(from), is_in(&e.doc, &selection, Some(item), &Value::Null));
    if !inside && lists.contains(&e.doc.resolve(from.pos.saturating_sub(2)).parent().kind()) {
        let depth = from.depth();
        let list = e.doc.resolve(from.before(depth) - 1);
        let mut last = None;
        list.parent().descendants(&mut |node, pos, _| {
            if node.kind() == item {
                last = Some(pos);
            }
            true
        });
        let Some(last) = last else { return false };
        let inner = e.doc.resolve(list.start(list.depth()) + last + 1);
        let target = inner.end(inner.depth());
        let line = from.parent().clone();
        e.delete(from.before(depth), from.after(depth));
        e.insert(target, line);
        e.caret(target + 1);
        join_text_backward(e);
        return true;
    }
    if !inside || from.offset > 0 || from.depth() == 0 {
        return false;
    }
    let depth = from.depth() - 1;
    if from.node(depth).kind() != item || from.index(depth) != 0 {
        return false;
    }
    lift_item(e, item)
}

/// Puts the line behind a list into its last item.
pub fn sink_line(e: &mut Edit) -> bool {
    ITEMS.into_iter().any(|(item, lists)| {
        let selection = e.selection();
        let Some(cursor) = selection.cursor().map(|pos| e.doc.resolve(pos)) else { return false };
        if cursor.offset > 0 || cursor.depth() == 0 || is_in(&e.doc, &selection, Some(item), &Value::Null) {
            return false;
        }
        let depth = cursor.depth() - 1;
        let Some(previous) = cursor.index(depth).checked_sub(1).map(|i| cursor.node(depth).child(i)) else {
            return false;
        };
        let Some(last) =
            previous.content().last().filter(|last| lists.contains(&previous.kind()) && last.kind() == item)
        else {
            return false;
        };
        let line = Fragment::from(cursor.parent().clone());
        if !last.can_replace_all(last.len(), last.len(), &line) {
            return false;
        }
        let (start, end) = (cursor.before(depth + 1), cursor.after(depth + 1));
        e.delete(start, end);
        e.insert(start - 2, line);
        e.caret(start - 1);
        true
    })
}

/// Marks a task as done or as still to do.
pub fn check_task(e: &mut Edit, pos: usize, done: bool) -> bool {
    if e.doc.node_at(pos).is_none_or(|node| node.kind() != Kind::TaskItem) {
        return false;
    }
    e.set_attrs(pos, &json!({ "checked": done }));
    true
}
