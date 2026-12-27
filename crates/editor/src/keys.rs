//! What the keys do that change a text. Where one does nothing here, it is a matter of
//! the page: a letter is deleted, for example.

use serde_json::Value;

use crate::commands::*;
use crate::edit::Edit;
use crate::model::{Kind, Node};
use crate::select::Selection;
use crate::state::{Applied, State};
use crate::{table, typing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Enter,
    /// A new line in the same paragraph.
    Break,
    Backspace,
    Delete,
    Tab,
    BackTab,
}

/// Does what a key is for. Says nothing if there was nothing to do.
pub fn press(state: &mut State, key: Press) -> Option<Applied> {
    match key {
        Press::Enter => enter(state),
        Press::Break => state.run(insert_break),
        Press::Backspace => backspace(state),
        Press::Delete => state.run(|e| {
            hoist_nested(e)
                || table::delete_if_whole(e)
                || table::clear_cells(e)
                || delete_in_list(e)
                || delete_selection(e)
                || delete_current(e)
                || join_forward(e)
                || select_after(e)
        }),
        Press::Tab => state.run(|e| {
            table::tab(e, true)
                || sink_item(e, Kind::TaskItem)
                || indent_code(e, true)
                || sink_line(e)
                || sink_item(e, Kind::ListItem)
        }),
        Press::BackTab => state.run(|e| {
            table::next_cell(e, false)
                || lift_item(e, Kind::TaskItem)
                || indent_code(e, false)
                || lift_item(e, Kind::ListItem)
        }),
    }
}

/// Whether the tabulator does something here. In plain text it has no use.
pub fn takes_tab(state: &State) -> bool {
    let from = state.doc().resolve(state.selection().from(state.doc()));
    from.depth() != 1 || from.parent().kind() == Kind::CodeBlock
}

fn enter(state: &mut State) -> Option<Applied> {
    if let Some(done) = state.run(|e| leave_caption(e) || split_item(e, Kind::TaskItem)) {
        return Some(done);
    }
    if let Some(done) = typing::enter(state, 0).or_else(|| state.run(leave_code)) {
        return Some(done);
    }
    if let Some(done) = typing::enter(state, 1).or_else(|| state.run(|e| split_item(e, Kind::ListItem))) {
        return Some(done);
    }
    typing::enter(state, 2).or_else(|| {
        state.run(|e| newline_in_code(e) || create_paragraph_near(e) || lift_empty_block(e) || split_block(e))
    })
}

fn backspace(state: &mut State) -> Option<Applied> {
    if let Some(done) = state.run(|e| table::delete_if_whole(e) || table::clear_cells(e) || plain_from_code(e)) {
        return Some(done);
    }
    state.undo_typed().or_else(|| {
        state.run(|e| {
            backspace_in_list(e)
                || join_quote_backward(e)
                || plain_at_start(e)
                || delete_selection(e)
                || join_backward(e)
                || select_before(e)
        })
    })
}

/// The return key in a caption goes on below the picture.
fn leave_caption(e: &mut Edit) -> bool {
    let (from, _) = e.selected();
    let from = e.doc.resolve(from);
    if from.parent().kind() != Kind::Figure {
        return false;
    }
    let after = from.after(from.depth());
    e.insert_nodes(after, after, vec![Node::new(Kind::Paragraph, Vec::new())]);
    e.caret(after + 1);
    true
}

/// The third empty line in a code block leads out of it.
fn leave_code(e: &mut Edit) -> bool {
    let Some(cursor) = e.selection().cursor().map(|pos| e.doc.resolve(pos)) else { return false };
    let block = cursor.parent();
    if block.kind() != Kind::CodeBlock || cursor.offset != block.content().size() || !block.all_text().ends_with("\n\n")
    {
        return false;
    }
    e.attempt(|e| {
        e.delete(cursor.pos - 2, cursor.pos);
        exit_code(e)
    })
}

/// An empty code block, or one at the very beginning, becomes a paragraph.
fn plain_from_code(e: &mut Edit) -> bool {
    let Some(cursor) = e.selection().cursor().map(|pos| e.doc.resolve(pos)) else { return false };
    let block = cursor.parent();
    block.kind() == Kind::CodeBlock && (cursor.pos == 1 || block.is_empty()) && clear_nodes(e)
}

/// So does an empty heading at the beginning of the text.
fn plain_at_start(e: &mut Edit) -> bool {
    let selection = e.selection();
    let Some(cursor) = selection.cursor().map(|pos| e.doc.resolve(pos)) else { return false };
    let around = e.doc.resolve(cursor.pos.saturating_sub(1));
    let alone = around.parent().kind().is_isolating() && around.parent().len() == 1;
    let at_start = if alone { cursor.offset == 0 } else { Selection::at_start(&e.doc).from(&e.doc) == cursor.pos };
    let line = cursor.parent();
    line.all_text().is_empty() && at_start && line.kind() != Kind::Paragraph && clear_nodes(e)
}

/// Moves lines of code by four spaces.
fn indent_code(e: &mut Edit, more: bool) -> bool {
    const STEP: usize = 4;
    let selection = e.selection();
    let (from, to) = e.selected();
    let at = e.doc.resolve(from);
    if at.parent().kind() != Kind::CodeBlock {
        return false;
    }
    let spaces = " ".repeat(STEP);
    let fewer = |line: &str| line.len() - line.trim_start_matches(' ').len().max(line.len().saturating_sub(STEP));
    if !selection.is_empty(&e.doc) {
        let text = e.doc.text_between(from, to, "\n", &|_| "\n".into());
        let line = |line: &str| if more { [&spaces, line].concat() } else { line[fewer(line)..].to_owned() };
        let next = text.split('\n').map(line).collect::<Vec<_>>().join("\n");
        if next.is_empty() {
            e.delete(from, to);
        } else {
            e.replace_with(from, to, Node::words(&next));
        }
        return true;
    }
    if more {
        e.insert_here(vec![Node::words(&spaces)]);
        return true;
    }
    let text = at.parent().all_text();
    let start = text[..at.offset].rfind('\n').map_or(0, |end| end + 1);
    let line = text[start..].split('\n').next().unwrap_or_default();
    let count = fewer(line);
    if count > 0 {
        let start = at.pos - at.offset + start;
        e.delete(start, start + count);
        if from - start <= count {
            e.caret(start);
        }
    }
    true
}

/// Goes from the first or last line of code out of the block.
pub fn arrow_in_code(e: &mut Edit, down: bool) -> bool {
    let Some(cursor) = e.selection().cursor().map(|pos| e.doc.resolve(pos)) else { return false };
    let depth = cursor.depth();
    let block = cursor.parent();
    if block.kind() != Kind::CodeBlock {
        return false;
    }
    if !down {
        return cursor.offset == 0 && cursor.before(depth) == 0 && insert_paragraph(e, 0);
    }
    if cursor.offset != block.content().size() {
        return false;
    }
    let after = cursor.after(depth);
    if e.doc.node_at(after).is_some() {
        e.select_near(after, true);
        return true;
    }
    exit_code(e)
}

/// Puts a node in at the caret, as the insert menu does.
pub fn insert(e: &mut Edit, kind: Kind, attrs: &Value) -> bool {
    e.insert_here(vec![Node::filled(kind, attrs)]);
    true
}
