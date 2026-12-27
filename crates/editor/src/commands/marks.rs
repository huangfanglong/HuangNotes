//! Bold, italic, links and all else that is laid over text.

use serde_json::Value;

use crate::edit::Edit;
use crate::model::{Mark, MarkKind, Node, Pos};
use crate::select::Selection;

fn has(mark: &Mark, attrs: &Value) -> bool {
    attrs.as_object().is_none_or(|attrs| attrs.iter().all(|(name, value)| mark.attrs.get(name) == value))
}

/// Whether all of the selected text has a mark with these properties.
pub fn is_marked(
    doc: &Node,
    selection: &Selection,
    stored: Option<&crate::model::Marks>,
    kind: MarkKind,
    attrs: &Value,
) -> bool {
    if selection.is_empty(doc) {
        let around = doc.resolve(selection.from(doc)).marks();
        return stored.unwrap_or(&around).iter().find(|mark| mark.kind == kind).is_some_and(|mark| has(mark, attrs));
    }
    let (mut all, mut with, mut without) = (0, 0, 0);
    for (from, to) in selection.ranges(doc) {
        doc.between(from, to, &mut |node, pos, _| {
            if node.kind().is_textblock() && !node.kind().allows(kind) {
                return false;
            }
            if !node.is_text() && node.marks().is_empty() {
                return true;
            }
            let size = to.min(pos + node.size()) - from.max(pos);
            all += size;
            for mark in node.marks().iter() {
                if mark.kind == kind {
                    with += if has(mark, attrs) { size } else { 0 };
                } else if mark.kind.excludes(kind) {
                    without += size;
                }
            }
            true
        });
    }
    all > 0 && (if with > 0 { with + without } else { with }) >= all
}

/// The properties of a mark in what is selected, or at the caret.
pub fn mark_at(
    doc: &Node,
    selection: &Selection,
    stored: Option<&crate::model::Marks>,
    kind: MarkKind,
) -> Option<Mark> {
    if selection.is_empty(doc) {
        let around = doc.resolve(selection.head(doc)).marks();
        return stored.and_then(|marks| marks.find(kind)).or_else(|| around.find(kind)).cloned();
    }
    let mut found = None;
    doc.between(selection.from(doc), selection.to(doc), &mut |node, _, _| {
        found = found.take().or_else(|| node.marks().find(kind).cloned());
        true
    });
    found
}

fn can_mark(e: &mut Edit, kind: MarkKind) -> bool {
    if let Some(cursor) = e.selection().cursor() {
        let at = e.doc.resolve(cursor);
        let marks = e.stored().cloned().unwrap_or_else(|| at.marks());
        return at.parent().kind().allows(kind)
            && (marks.has(kind) || !marks.iter().any(|mark| mark.kind.excludes(kind)));
    }
    e.ranges().into_iter().any(|(from, to)| {
        let mut can = false;
        e.doc.between(from, to, &mut |node, _, parent| {
            if !can && node.kind().is_inline() {
                can = parent.kind().allows(kind)
                    && (node.marks().has(kind) || !node.marks().iter().any(|mark| mark.kind.excludes(kind)));
            }
            !can
        });
        can
    })
}

/// Lays a mark over what is selected, or over what will be written at the caret.
pub fn set_mark(e: &mut Edit, kind: MarkKind, attrs: &Value) -> bool {
    e.attempt(|e| {
        let selection = e.selection();
        if selection.is_empty(&e.doc) {
            let old = mark_at(&e.doc, &selection, e.stored(), kind).map_or(Value::Null, |mark| mark.attrs.value());
            e.store_mark(&Mark::with(kind, &over(&old, attrs)));
        } else {
            let doc = e.doc.clone();
            for (from, to) in selection.ranges(&doc) {
                doc.between(from, to, &mut |node, pos, _| {
                    let (start, end) = (from.max(pos), to.min(pos + node.size()));
                    let own: Vec<_> = node.marks().iter().filter(|mark| mark.kind == kind).collect();
                    if own.is_empty() {
                        e.add_mark(start, end, &Mark::with(kind, attrs));
                    }
                    for mark in own {
                        e.add_mark(start, end, &Mark::with(kind, &over(&mark.attrs.value(), attrs)));
                    }
                    true
                });
            }
        }
        can_mark(e, kind)
    })
}

/// Some properties over others.
pub(super) fn over(old: &Value, new: &Value) -> Value {
    let mut all = old.as_object().cloned().unwrap_or_default();
    all.extend(new.as_object().cloned().unwrap_or_default());
    if all.is_empty() { Value::Null } else { Value::Object(all) }
}

/// Where a mark begins and ends that covers a position.
pub fn mark_range(at: &Pos, kind: MarkKind, attrs: Option<&Value>) -> Option<(usize, usize)> {
    let content = at.parent().content();
    let start = at.pos - at.offset;
    let (index, offset) = content.find(at.offset);
    let marked = |index: usize| content.get(index).is_some_and(|node| node.marks().has(kind));
    let (mut first, mut from) = if marked(index) {
        (index, offset)
    } else {
        let index = if offset < at.offset { index } else { index.checked_sub(1)? };
        (index, content.iter().take(index).map(Node::size).sum())
    };
    let own = content.get(first)?.marks().find(kind)?;
    let attrs = attrs.cloned().unwrap_or_else(|| own.attrs.value());
    let same = |index: usize| {
        content.get(index).is_some_and(|node| node.marks().iter().any(|mark| mark.kind == kind && has(mark, &attrs)))
    };
    if !same(first) {
        return None;
    }
    let (mut last, mut to) = (first + 1, from + content.get(first)?.size());
    while first > 0 && same(first - 1) {
        first -= 1;
        from -= content.get(first)?.size();
    }
    while same(last) {
        to += content.get(last)?.size();
        last += 1;
    }
    Some((start + from, start + to))
}

/// Takes a mark off what is selected. `whole` takes it off all around the caret, too.
pub fn unset_mark(e: &mut Edit, kind: MarkKind, whole: bool) -> bool {
    let selection = e.selection();
    if selection.is_empty(&e.doc) && whole {
        let from = e.doc.resolve(selection.from(&e.doc));
        let attrs = from.marks().find(kind).map(|mark| mark.attrs.value());
        if let Some((from, to)) = mark_range(&from, kind, attrs.as_ref()) {
            e.remove_mark(from, to, kind);
        }
    } else {
        for (from, to) in selection.ranges(&e.doc) {
            e.remove_mark(from, to, kind);
        }
    }
    e.unstore_mark(kind);
    true
}

pub fn toggle_mark(e: &mut Edit, kind: MarkKind, attrs: &Value) -> bool {
    let selection = e.selection();
    if is_marked(&e.doc, &selection, e.stored(), kind, attrs) {
        unset_mark(e, kind, false)
    } else {
        set_mark(e, kind, attrs)
    }
}

/// Takes everything off what is selected that is laid over it.
pub fn unset_all_marks(e: &mut Edit) -> bool {
    let selection = e.selection();
    if !selection.is_empty(&e.doc) {
        for (from, to) in selection.ranges(&e.doc) {
            for kind in MarkKind::ALL {
                e.remove_mark(from, to, kind);
            }
        }
    }
    true
}

/// Selects all that a mark covers around the caret.
pub fn extend_mark(e: &mut Edit, kind: MarkKind) -> bool {
    let (from, to) = e.selected();
    if let Some((start, end)) =
        mark_range(&e.doc.resolve(from), kind, None).filter(|(start, end)| *start <= from && *end >= to)
    {
        e.select(Selection::Text { anchor: start, head: end });
    }
    true
}

/// Goes out of a link or of code at the end of a line with a space.
pub fn leave_mark(e: &mut Edit, kind: MarkKind) -> bool {
    let (from, _) = e.selected();
    let at = e.doc.resolve(from);
    if at.offset != at.parent().content().size() || !at.marks().has(kind) {
        return false;
    }
    e.unstore_mark(kind);
    e.write_at(" ", from, from);
    true
}

/// Makes a link of what is selected, if the address can be followed.
pub fn set_link(e: &mut Edit, address: &str) -> bool {
    let set = crate::typing::is_link(address) && set_mark(e, MarkKind::Link, &serde_json::json!({ "href": address }));
    e.no_links |= set;
    set
}

pub fn unset_link(e: &mut Edit) -> bool {
    e.no_links = true;
    unset_mark(e, MarkKind::Link, true)
}
