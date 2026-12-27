//! Kinds of paragraphs, quotes, and what can be put between them.

use serde_json::{Value, json};

use super::base::{ANY, carried_marks, usual_text};
use super::marks::over;
use crate::change::{Wrap, find_wrapping, lift_target};
use crate::edit::Edit;
use crate::model::{Fragment, Kind, Match, Node, Slice};
use crate::select::Selection;

fn has(node: &Node, attrs: &Value) -> bool {
    attrs.as_object().is_none_or(|attrs| attrs.iter().all(|(name, value)| node.attrs().get(name) == value))
}

/// Whether what is selected is in nodes of this kind with these properties. Without a
/// kind, any will do.
pub fn is_in(doc: &Node, selection: &Selection, kind: Option<Kind>, attrs: &Value) -> bool {
    let (from, to) = (selection.from(doc), selection.to(doc));
    let (mut covered, mut any) = (0, false);
    doc.between(from, to, &mut |node, pos, _| {
        if !node.is_text() && kind.is_none_or(|kind| node.kind() == kind) && has(node, attrs) {
            any = true;
            covered += to.min(pos + node.size()) - from.max(pos);
        }
        true
    });
    if selection.is_empty(doc) { any } else { covered >= to - from }
}

/// Takes what is selected out of everything, and makes plain paragraphs of it.
pub fn clear_nodes(e: &mut Edit) -> bool {
    let since = e.steps.len();
    for (from, to) in e.ranges() {
        let mut sweeps = 1;
        let (start, end) = (e.moved(from, true, since), e.moved(to, true, since));
        e.doc.between(start, end, &mut |_, pos, _| {
            sweeps = sweeps.max(e.doc.resolve(pos).depth() + 1);
            true
        });
        for _ in 0..sweeps {
            let (before, sweep) = (e.doc.clone(), e.steps.len());
            let (start, end) = (e.moved(from, true, since), e.moved(to, true, since));
            before.between(start, end, &mut |node, pos, _| {
                if node.is_text() {
                    return true;
                }
                let start = e.doc.resolve(e.moved(pos, true, sweep));
                let end = e.doc.resolve(e.moved(pos + node.size(), true, sweep));
                let Some(range) = start.block_range(&end, ANY) else { return true };
                let target = lift_target(&range);
                if node.kind().is_textblock() {
                    let usual = Match::of(start.parent().kind())
                        .through(start.parent().content(), 0, start.index(start.depth()))
                        .and_then(Match::usual);
                    if let (Some(usual), Some(here)) = (usual, e.doc.node_at(range.start()).cloned())
                        && !here.has_markup(usual, &Value::Null)
                        && Node::may_hold(usual, here.content())
                    {
                        e.set_node(range.start(), usual, &Value::Null);
                    }
                }
                if let Some(target) = target {
                    e.lift(&range, target);
                }
                true
            });
            if e.doc == before {
                break;
            }
        }
    }
    true
}

/// Makes the selected texts into another kind, if they can be.
fn set_block(e: &mut Edit, kind: Kind, attrs: &Value) -> bool {
    let ranges = e.ranges();
    let mut fits = false;
    for (from, to) in &ranges {
        e.doc.between(*from, *to, &mut |node, pos, _| {
            if fits {
                return false;
            }
            if node.kind().is_textblock() && !node.has_markup(kind, attrs) {
                let at = e.doc.resolve(pos);
                let index = at.index(at.depth());
                fits = node.kind() == kind || at.parent().can_replace_with(index, index + 1, kind);
            }
            true
        });
    }
    if fits {
        for (from, to) in ranges {
            e.set_block(from, to, kind, &|_| attrs.clone());
        }
    }
    fits
}

/// The properties that a paragraph keeps when it becomes something else.
fn kept(e: &mut Edit) -> Value {
    let selection = e.selection();
    let (anchor, head) = selection.ends(&e.doc);
    let (anchor, head) = (e.doc.resolve(anchor), e.doc.resolve(head));
    if anchor.same_parent(&head) { anchor.parent().attrs().value() } else { Value::Null }
}

pub fn set_kind(e: &mut Edit, kind: Kind, attrs: &Value) -> bool {
    let attrs = match over(&kept(e), attrs) {
        Value::Null => json!({}),
        attrs => attrs,
    };
    let since = e.steps.len();
    if !set_block(e, kind, &attrs) {
        clear_nodes(e);
        set_block(e, kind, &attrs);
    }
    e.steps.len() > since
}

/// Makes the selected texts into this kind, or into plain paragraphs if they are of it.
pub fn toggle_kind(e: &mut Edit, kind: Kind, attrs: &Value) -> bool {
    let selection = e.selection();
    if is_in(&e.doc, &selection, Some(kind), attrs) {
        set_kind(e, Kind::Paragraph, &Value::Null)
    } else {
        set_kind(e, kind, attrs)
    }
}

/// Puts the selected blocks into a node of this kind.
pub fn wrap_in(e: &mut Edit, kind: Kind) -> bool {
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    let Some(range) = from.block_range(&to, ANY) else { return false };
    let Some(wraps) = find_wrapping(&range, Wrap::from(kind), &range) else { return false };
    e.wrap(&range, &wraps);
    true
}

/// Takes the selected blocks out of a node, if they are in one of this kind.
pub fn lift_out_of(e: &mut Edit, kind: Kind) -> bool {
    let selection = e.selection();
    is_in(&e.doc, &selection, Some(kind), &Value::Null) && super::base::lift(e)
}

pub fn toggle_wrap(e: &mut Edit, kind: Kind) -> bool {
    let selection = e.selection();
    if is_in(&e.doc, &selection, Some(kind), &Value::Null) { super::base::lift(e) } else { wrap_in(e, kind) }
}

/// Changes properties of all selected nodes of a kind.
pub fn update_attrs(e: &mut Edit, kind: Kind, attrs: &Value) -> bool {
    let selection = e.selection();
    let empty = selection.is_empty(&e.doc);
    let doc = e.doc.clone();
    let mut any = false;
    for (from, to) in selection.ranges(&doc) {
        let (mut around, mut inside) = (None, Vec::new());
        doc.between(from, to, &mut |node, pos, _| {
            if node.kind() == kind {
                if empty || pos < from {
                    around = Some((node.clone(), pos))
                } else if pos <= to {
                    inside.push((node.clone(), pos))
                }
            }
            true
        });
        for (node, pos) in inside.into_iter().chain(around) {
            any = true;
            e.set_attrs(pos, &over(&node.attrs().value(), attrs));
        }
    }
    any
}

/// Aligns the selected paragraphs. Those that are aligned like this already go back.
pub fn toggle_align(e: &mut Edit, align: &str) -> bool {
    let selection = e.selection();
    let active = is_in(&e.doc, &selection, None, &json!({ "textAlign": align }));
    if active { unset_align(e) } else { set_align(e, align) }
}

pub fn set_align(e: &mut Edit, align: &str) -> bool {
    let attrs = json!({ "textAlign": align });
    let headings = update_attrs(e, Kind::Heading, &attrs);
    update_attrs(e, Kind::Paragraph, &attrs) || headings
}

pub fn unset_align(e: &mut Edit) -> bool {
    let doc = e.doc.clone();
    let mut any = false;
    for (from, to) in e.ranges() {
        doc.between(from, to, &mut |node, pos, _| {
            if matches!(node.kind(), Kind::Paragraph | Kind::Heading) {
                any = true;
                e.set_attrs(pos, &over(&node.attrs().value(), &json!({ "textAlign": null })));
            }
            true
        });
    }
    any
}

/// Goes on in the next line without beginning a paragraph.
pub fn insert_break(e: &mut Edit) -> bool {
    if super::base::exit_code(e) {
        return true;
    }
    let (from, to) = e.selected();
    let (from, to) = (e.doc.resolve(from), e.doc.resolve(to));
    if from.parent().kind().is_isolating() {
        return false;
    }
    let marks = carried_marks(e, &from, &to);
    e.insert_here(vec![Node::new(Kind::HardBreak, Fragment::default())]);
    if let Some(marks) = marks {
        e.ensure_marks(&marks);
    }
    true
}

/// Whether a node of this kind can go in at the caret.
fn can_insert(e: &mut Edit, kind: Kind) -> bool {
    let selection = e.selection();
    let from = e.doc.resolve(selection.from(&e.doc));
    if matches!(selection, Selection::Node(_)) {
        let index = from.index(from.depth());
        return from.parent().can_replace_with(index, index + 1, kind);
    }
    (0..=from.depth()).any(|d| {
        Match::of(from.node(d).kind())
            .through(from.node(d).content(), 0, from.index(d))
            .is_some_and(|m| m.step(kind).is_some())
    })
}

/// Divides scenes, and goes on behind the sign.
pub fn insert_rule(e: &mut Edit) -> bool {
    if !can_insert(e, Kind::HorizontalRule) {
        return false;
    }
    let selection = e.selection();
    let rule = || vec![Node::new(Kind::HorizontalRule, Fragment::default())];
    if matches!(selection, Selection::Node(_)) {
        let to = selection.to(&e.doc);
        e.insert_nodes(to, to, rule());
    } else {
        e.insert_here(rule());
    }
    let (_, to) = e.selected();
    let to = e.doc.resolve(to);
    match to.node_after() {
        Some(node) if node.kind().is_textblock() => e.caret(to.pos + 1),
        Some(node) if node.kind().is_block() => e.select(Selection::Node(to.pos)),
        Some(_) => e.caret(to.pos),
        None => {
            let behind = to.end(to.depth());
            e.insert(behind, Node::new(Kind::Paragraph, Fragment::default()));
            e.caret(behind + 1);
        }
    }
    true
}

/// Puts an empty paragraph at a place and goes there.
pub fn insert_paragraph(e: &mut Edit, pos: usize) -> bool {
    let at = e.doc.resolve(pos);
    let here = Match::of(at.parent().kind()).through(at.parent().content(), 0, at.index(at.depth()));
    let Some(kind) = here.and_then(usual_text) else { return false };
    let since = e.steps.len();
    e.insert(pos, Node::filled(kind, &Value::Null));
    e.select_end_of_new(since, false);
    true
}

/// Deletes the empty node that the caret is in.
pub fn delete_current(e: &mut Edit) -> bool {
    let selection = e.selection();
    let at = e.doc.resolve(selection.ends(&e.doc).0);
    if at.parent().content().size() > 0 {
        return false;
    }
    let kind = at.parent().kind();
    let Some(depth) = (1..=at.depth()).rev().find(|d| at.node(*d).kind() == kind) else { return false };
    e.delete(at.before(depth), at.after(depth));
    true
}

/// Joins an empty or full line behind a quote to the last line in it.
pub fn join_quote_backward(e: &mut Edit) -> bool {
    let Some(cursor) = e.selection().cursor().map(|pos| e.doc.resolve(pos)) else { return false };
    if cursor.offset > 0 || cursor.depth() == 0 {
        return false;
    }
    let depth = cursor.depth() - 1;
    let (parent, index) = (cursor.node(depth), cursor.index(depth));
    if index == 0 {
        return false;
    }
    if parent.kind() == Kind::Blockquote {
        return lift_out_of(e, Kind::Blockquote);
    }
    let previous = parent.child(index - 1);
    if previous.kind() != Kind::Blockquote || !previous.content().last().is_some_and(|node| node.kind().is_textblock())
    {
        return false;
    }
    let target = cursor.before(depth + 1) - 2;
    e.replace(target, cursor.after(depth + 1), &Slice::closed(cursor.parent().content().clone()));
    e.caret(target);
    true
}

/// Puts pictures and the like in, at a place or at the caret, and a line below them to
/// go on writing.
pub fn insert_figures(e: &mut Edit, mut figures: Vec<Node>, at: Option<usize>) -> bool {
    if figures.is_empty() {
        return false;
    }
    figures.push(Node::new(Kind::Paragraph, Fragment::default()));
    match at.map(|at| at.min(e.doc.content().size())) {
        Some(at) => e.insert_nodes(at, at, figures),
        None => e.insert_here(figures),
    }
    true
}
