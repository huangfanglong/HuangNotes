//! What the keys do that every text editor has: dividing, joining and deleting.

use serde_json::Value;

use crate::change::{Step, Wrap, can_join, can_split, join_point, lift_target};
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Match, Node, Pos, Slice};
use crate::select::Selection;

pub(super) const ANY: &dyn Fn(&Node) -> bool = &|_| true;

/// The kind of text that is usual at a place.
pub(super) fn usual_text(at: Match) -> Option<Kind> {
    at.next().iter().copied().find(|kind| kind.is_textblock())
}

/// The properties of a node that one of another kind has as well.
pub(super) fn fitting(kind: Kind, node: &Node) -> Value {
    kind.known(&node.attrs().value())
}

pub fn delete_selection(e: &mut Edit) -> bool {
    let selection = e.selection();
    if selection.is_empty(&e.doc) {
        return false;
    }
    let ranges = selection.ranges(&e.doc);
    let (from, to) = (e.doc.resolve(ranges[0].0), e.doc.resolve(ranges[0].1));
    let marks = if selection.is_text() { from.marks_across(&to) } else { None };
    let since = e.steps.len();
    for (from, to) in ranges {
        let (from, to) = (e.moved(from, true, since), e.moved(to, true, since));
        e.delete_range(from, to);
    }
    let left = e.selection();
    if !left.is_empty(&e.doc) {
        let from = left.from(&e.doc);
        e.select_near(from, true);
    }
    if let Some(marks) = marks {
        e.ensure_marks(&marks);
    }
    true
}

fn at_block_start(e: &mut Edit) -> Option<Pos> {
    let cursor = e.selection().cursor()?;
    Some(e.doc.resolve(cursor)).filter(|pos| pos.offset == 0)
}

fn at_block_end(e: &mut Edit) -> Option<Pos> {
    let cursor = e.selection().cursor()?;
    Some(e.doc.resolve(cursor)).filter(|pos| pos.offset == pos.parent().content().size())
}

/// The place before a block that has something before it.
fn cut_before(pos: &Pos) -> Option<Pos> {
    if pos.parent().kind().is_isolating() {
        return None;
    }
    for d in (0..pos.depth()).rev() {
        if pos.index(d) > 0 {
            return Some(pos.doc().resolve(pos.before(d + 1)));
        }
        if pos.node(d).kind().is_isolating() {
            break;
        }
    }
    None
}

fn cut_after(pos: &Pos) -> Option<Pos> {
    if pos.parent().kind().is_isolating() {
        return None;
    }
    for d in (0..pos.depth()).rev() {
        if pos.index(d) + 1 < pos.node(d).len() {
            return Some(pos.doc().resolve(pos.after(d + 1)));
        }
        if pos.node(d).kind().is_isolating() {
            break;
        }
    }
    None
}

/// Whether text lies at the beginning or the end of a node.
fn has_text_at(node: &Node, end: bool, only: bool) -> bool {
    let mut scan = Some(node);
    while let Some(node) = scan {
        if node.kind().is_textblock() {
            return true;
        }
        if node.kind().is_isolating() || only && node.len() != 1 {
            return false;
        }
        scan = if end { node.content().last() } else { node.content().first() };
    }
    false
}

/// Deletes a block that is empty, if that leaves less than before.
fn delete_empty(e: &mut Edit, from: usize, to: usize) -> bool {
    let before = e.steps.len();
    e.delete(from, to);
    matches!(e.steps.get(before), Some(Step::Replace { from, to, slice, .. }) if slice.size() < to - from)
}

pub fn join_backward(e: &mut Edit) -> bool {
    let Some(cursor) = at_block_start(e) else { return false };
    let Some(cut) = cut_before(&cursor) else {
        let Some(range) = cursor.block_range(&cursor, ANY) else { return false };
        let Some(target) = lift_target(&range) else { return false };
        e.lift(&range, target);
        return true;
    };
    let before = cut.node_before().expect("something is before it");
    if e.attempt(|e| delete_barrier(e, &cut, false)) {
        return true;
    }
    if cursor.parent().content().size() == 0 && (has_text_at(&before, true, false) || before.kind().is_selectable()) {
        for depth in (1..=cursor.depth()).rev() {
            let since = e.steps.len();
            let deleted = e.attempt(|e| {
                if !delete_empty(e, cursor.before(depth), cursor.after(depth)) {
                    return false;
                }
                if has_text_at(&before, true, false) {
                    let at = e.doc.resolve(e.moved(cut.pos, false, since));
                    if let Some(found) = Selection::find(&at, false, false) {
                        e.select(found);
                    }
                } else {
                    e.select(Selection::Node(cut.pos - before.size()));
                }
                true
            });
            if deleted {
                return true;
            }
            if depth == 1 || cursor.node(depth - 1).len() > 1 {
                break;
            }
        }
    }
    if before.kind().is_leaf() && cut.depth() + 1 == cursor.depth() {
        e.delete(cut.pos - before.size(), cut.pos);
        return true;
    }
    false
}

pub fn join_forward(e: &mut Edit) -> bool {
    let Some(cursor) = at_block_end(e) else { return false };
    let Some(cut) = cut_after(&cursor) else { return false };
    let after = cut.node_after().expect("something is after it");
    if e.attempt(|e| delete_barrier(e, &cut, true)) {
        return true;
    }
    if cursor.parent().content().size() == 0 && (has_text_at(&after, false, false) || after.kind().is_selectable()) {
        let (depth, since) = (cursor.depth(), e.steps.len());
        let deleted = e.attempt(|e| {
            if !delete_empty(e, cursor.before(depth), cursor.after(depth)) {
                return false;
            }
            let at = e.moved(cut.pos, true, since);
            if has_text_at(&after, false, false) {
                if let Some(found) = Selection::find(&e.doc.resolve(at), true, false) {
                    e.select(found);
                }
            } else {
                e.select(Selection::Node(at));
            }
            true
        });
        if deleted {
            return true;
        }
    }
    if after.kind().is_leaf() && cut.depth() + 1 == cursor.depth() {
        e.delete(cut.pos, cut.pos + after.size());
        return true;
    }
    false
}

/// Joins the texts on both sides of a place, without anything that is around them.
fn join_texts_around(e: &mut Edit, cut: &Pos) -> bool {
    let inner = |node: Node, last: bool| {
        let (mut node, mut deep) = (node, 1);
        while !node.kind().is_textblock() {
            if node.kind().is_isolating() {
                return None;
            }
            let next = if last { node.content().last() } else { node.content().first() };
            node = next?.clone();
            deep += 1;
        }
        Some(deep)
    };
    let Some(before) = cut.node_before().and_then(|node| inner(node, true)) else { return false };
    let Some(after) = cut.node_after().and_then(|node| inner(node, false)) else { return false };
    let (from, to) = (cut.pos - before, cut.pos + after);
    e.attempt(|e| {
        let since = e.steps.len();
        e.delete(from, to);
        match e.steps.get(since) {
            Some(Step::Replace { from: start, slice, .. }) if *start == from && slice.size() < to - from => {}
            Some(Step::Around { from: start, .. }) if *start == from => {}
            _ => return false,
        }
        e.caret(from);
        true
    })
}

pub fn join_text_backward(e: &mut Edit) -> bool {
    at_block_start(e).as_ref().and_then(cut_before).is_some_and(|cut| join_texts_around(e, &cut))
}

pub fn join_text_forward(e: &mut Edit) -> bool {
    at_block_end(e).as_ref().and_then(cut_after).is_some_and(|cut| join_texts_around(e, &cut))
}

fn join_or_clear(e: &mut Edit, at: &Pos) -> bool {
    let (Some(before), Some(after)) = (at.node_before(), at.node_after()) else { return false };
    if !(before.kind() == after.kind() || Match::of(before.kind()).is_like(Match::of(after.kind()))) {
        return false;
    }
    let index = at.index(at.depth());
    let none = Fragment::default();
    if before.content().size() == 0 && at.parent().can_replace_all(index - 1, index, &none) {
        e.delete(at.pos - before.size(), at.pos);
        return true;
    }
    if !at.parent().can_replace_all(index, index + 1, &none)
        || !(after.kind().is_textblock() || can_join(&e.doc, at.pos))
    {
        return false;
    }
    e.join(at.pos, 1);
    true
}

/// Does away with what separates two blocks, in the way that keeps most of both.
fn delete_barrier(e: &mut Edit, cut: &Pos, forward: bool) -> bool {
    let before = cut.node_before().expect("something is before it");
    let after = cut.node_after().expect("something is after it");
    let isolated = before.kind().is_isolating() || after.kind().is_isolating();
    if !isolated && e.attempt(|e| join_or_clear(e, cut)) {
        return true;
    }
    let index = cut.index(cut.depth());
    let can_delete = !isolated && cut.parent().can_replace_all(index, index + 1, &Fragment::default());
    if can_delete {
        let fits = before.match_at(before.len());
        if let Some(around) = fits.wrapping(after.kind())
            && fits.step(around.first().copied().unwrap_or(after.kind())).is_some_and(Match::can_end)
        {
            let end = cut.pos + after.size();
            let wrap = around
                .iter()
                .rev()
                .fold(Fragment::default(), |inner, kind| Node::with(*kind, &Value::Null, inner).into());
            let slice = Slice::new(before.copy(wrap).into(), 1, 0);
            let insert = around.len();
            e.try_step(Step::Around {
                from: cut.pos - 1,
                to: end,
                gap_from: cut.pos,
                gap_to: end,
                slice,
                insert,
                structure: true,
            });
            let join_at = e.doc.resolve(end + 2 * around.len());
            if join_at.node_after().is_some_and(|node| node.kind() == before.kind()) && can_join(&e.doc, join_at.pos) {
                e.join(join_at.pos, 1);
            }
            return true;
        }
    }
    let hold = after.kind().is_isolating() || (forward && isolated);
    if let Some(selected) = if hold { None } else { Selection::find(cut, true, false) } {
        let (from, to) = (e.doc.resolve(selected.from(&e.doc)), e.doc.resolve(selected.to(&e.doc)));
        if let Some(range) = from.block_range(&to, ANY)
            && let Some(target) = lift_target(&range).filter(|target| *target >= cut.depth())
        {
            e.lift(&range, target);
            return true;
        }
    }
    if can_delete && has_text_at(&after, false, true) && has_text_at(&before, true, false) {
        let mut wrap = vec![before.clone()];
        while !wrap[wrap.len() - 1].kind().is_textblock() {
            let next = wrap[wrap.len() - 1].content().last().expect("text lies at its end").clone();
            wrap.push(next);
        }
        let at = &wrap[wrap.len() - 1];
        let (mut after_text, mut after_depth) = (after.clone(), 1);
        while !after_text.kind().is_textblock() {
            let first = after_text.content().first().expect("text lies at its beginning").clone();
            after_text = first;
            after_depth += 1;
        }
        if at.can_replace_all(at.len(), at.len(), after_text.content()) {
            let end = wrap.iter().rev().fold(Fragment::default(), |inner, node| node.copy(inner).into());
            let (from, to) = (cut.pos - wrap.len(), cut.pos + after.size());
            let (gap_from, gap_to) = (cut.pos + after_depth, cut.pos + after.size() - after_depth);
            let slice = Slice::new(end, wrap.len(), 0);
            e.try_step(Step::Around { from, to, gap_from, gap_to, slice, insert: 0, structure: true });
            return true;
        }
    }
    false
}

fn select_beside(e: &mut Edit, forward: bool) -> bool {
    let selection = e.selection();
    if !selection.is_empty(&e.doc) {
        return false;
    }
    let head = e.doc.resolve(selection.head(&e.doc));
    let cut = if head.parent().kind().is_textblock() {
        let edge = if forward { head.parent().content().size() } else { 0 };
        if head.offset != edge {
            return false;
        }
        let Some(cut) = (if forward { cut_after(&head) } else { cut_before(&head) }) else { return false };
        cut
    } else {
        head
    };
    let node = if forward { cut.node_after() } else { cut.node_before() };
    let Some(node) = node.filter(|node| node.kind().is_selectable()) else { return false };
    e.select(Selection::Node(if forward { cut.pos } else { cut.pos - node.size() }));
    true
}

pub fn select_before(e: &mut Edit) -> bool {
    select_beside(e, false)
}

pub fn select_after(e: &mut Edit) -> bool {
    select_beside(e, true)
}

pub fn lift(e: &mut Edit) -> bool {
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let Some(range) = from.block_range(&to, ANY) else { return false };
    let Some(target) = lift_target(&range) else { return false };
    e.lift(&range, target);
    true
}

fn in_one_code_block(e: &mut Edit) -> Option<Pos> {
    let selection = e.selection();
    let (anchor, head) = selection.ends(&e.doc);
    let (anchor, head) = (e.doc.resolve(anchor), e.doc.resolve(head));
    (head.parent().kind() == Kind::CodeBlock && head.same_parent(&anchor)).then_some(head)
}

pub fn newline_in_code(e: &mut Edit) -> bool {
    if in_one_code_block(e).is_none() {
        return false;
    }
    e.write("\n");
    true
}

/// Goes on with a new line below a code block.
pub fn exit_code(e: &mut Edit) -> bool {
    let Some(head) = in_one_code_block(e) else { return false };
    let depth = head.depth() - 1;
    let (above, after) = (head.node(depth), head.index_after(depth));
    let Some(kind) = usual_text(above.match_at(after)).filter(|kind| above.can_replace_with(after, after, *kind))
    else {
        return false;
    };
    let pos = head.after(depth + 1);
    e.replace_with(pos, pos, Node::filled(kind, &Value::Null));
    e.select_near(pos, true);
    true
}

/// Begins a new line beside a node that is selected.
pub fn create_paragraph_near(e: &mut Edit) -> bool {
    let selection = e.selection();
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    if matches!(selection, Selection::All) || from.parent().kind().is_textblock() || to.parent().kind().is_textblock() {
        return false;
    }
    let depth = to.depth();
    let Some(kind) = usual_text(to.parent().match_at(to.index_after(depth))) else { return false };
    let side = if from.offset == 0 && to.index(depth) < to.parent().len() { from.pos } else { to.pos };
    e.insert(side, Node::filled(kind, &Value::Null));
    e.caret(side + 1);
    true
}

/// Takes an empty line out of what it is in.
pub fn lift_empty_block(e: &mut Edit) -> bool {
    let Some(cursor) = e.selection().cursor().map(|pos| e.doc.resolve(pos)) else { return false };
    if cursor.parent().content().size() > 0 {
        return false;
    }
    let depth = cursor.depth();
    if depth > 1 && cursor.after(depth) != cursor.end(depth - 1) {
        let before = cursor.before(depth);
        if can_split(&e.doc, before, 1, &[]) {
            e.split(before, 1, &[]);
            return true;
        }
    }
    let Some(range) = cursor.block_range(&cursor, ANY) else { return false };
    let Some(target) = lift_target(&range) else { return false };
    e.lift(&range, target);
    true
}

/// Divides a paragraph. The new one is aligned like it, and its marks go on.
pub fn split_block(e: &mut Edit) -> bool {
    e.attempt(split_text)
}

fn split_text(e: &mut Edit) -> bool {
    let selection = e.selection();
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let marks = carried_marks(e, &from, &to);
    if selection.node(&e.doc).is_some_and(|node| node.kind().is_block()) {
        if from.offset == 0 || !can_split(&e.doc, from.pos, 1, &[]) {
            return false;
        }
        e.split(from.pos, 1, &[]);
        return true;
    }
    if from.depth() == 0 || !from.parent().kind().is_block() {
        return false;
    }
    let depth = from.depth();
    let at_end = to.offset == to.parent().content().size();
    let usual = usual_text(from.node(depth - 1).match_at(from.index_after(depth - 1)));
    let like = |kind: Kind| Some(Wrap { kind, attrs: fitting(kind, from.parent()) });
    let mut kinds: Vec<Option<Wrap>> = usual.filter(|_| at_end).map(|kind| vec![like(kind)]).unwrap_or_default();
    let since = e.steps.len();
    if selection.is_text() {
        e.delete_selection();
    }
    let pos = e.moved(from.pos, true, since);
    let mut can = can_split(&e.doc, pos, 1, &kinds);
    if kinds.is_empty()
        && !can
        && let Some(usual) = usual
        && can_split(&e.doc, pos, 1, &[Some(usual.into())])
    {
        can = true;
        kinds = vec![like(usual)];
    }
    if can {
        e.split(pos, 1, &kinds);
        if let Some(usual) = usual.filter(|usual| !at_end && from.offset == 0 && from.parent().kind() != *usual) {
            let first = e.moved(from.before(depth), true, since);
            let index = {
                let at = e.doc.resolve(first);
                at.index(at.depth())
            };
            if from.node(depth - 1).can_replace_with(index, index + 1, usual) {
                e.set_node(first, usual, &Value::Null);
            }
        }
        if let Some(marks) = marks {
            e.ensure_marks(&marks);
        }
    }
    can
}

/// The marks that go on in the next line.
pub(super) fn carried_marks(e: &Edit, from: &Pos, to: &Pos) -> Option<crate::model::Marks> {
    let marks = e.stored().cloned().or_else(|| (to.offset > 0).then(|| from.marks()))?;
    Some(marks.without_kind(crate::model::MarkKind::Link))
}

pub fn select_all(e: &mut Edit) -> bool {
    e.select(Selection::All);
    true
}

pub fn select_parent(e: &mut Edit) -> bool {
    let (from, to) = e.selected();
    let from = e.doc.resolve(from);
    let same = from.shared_depth(to);
    if same == 0 {
        return false;
    }
    let pos = from.before(same);
    e.select(Selection::Node(pos));
    true
}

/// Joins the block after the caret to the one that it is in, two levels deep.
pub(super) fn join_item_forward(e: &mut Edit) -> bool {
    let (from, _) = e.selected();
    let Some(point) = join_point(&e.doc, from, true) else { return false };
    let at = e.doc.resolve(point);
    let (Some(before), Some(after)) = (at.node_before(), at.node_after()) else { return false };
    if before.kind().is_isolating() || after.kind().is_isolating() {
        return false;
    }
    e.join(point, 2)
}

/// Where backspace deletes to: accents that were typed after their letter go one by one,
/// as people who write such letters are used to.
pub fn usual_side(at: &Pos, letter: usize) -> usize {
    let Some(before) = at.node_before().filter(Node::is_text) else { return letter };
    let text = before.text().unwrap_or_default();
    match text.chars().next_back() {
        Some(c) if matches!(c, '\u{300}'..='\u{36f}' | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}' | '\u{900}'..='\u{dff}') => {
            at.pos - c.len_utf8()
        }
        _ => letter,
    }
}
