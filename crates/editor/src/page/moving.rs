//! Where the caret goes: by letters, words and lines, and past what isn't text.

use rune::text::Affinity;
use unicode_segmentation::UnicodeSegmentation;

use super::flow::{Flow, Under};
use crate::commands::{delete_selection, usual_side};
use crate::edit::Edit;
use crate::keys::arrow_in_code;
use crate::model::{Kind, Node, Pos};
use crate::select::{Selection, find_gap};
use crate::table::{self, Grid};

/// How far one press of a key goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Letter,
    Word,
}

/// The text of a paragraph and where it begins. What isn't text is a sign of one byte.
fn line_of(pos: &Pos) -> (String, usize) {
    let text = pos.parent().text_between(0, pos.parent().content().size(), "", &|node| {
        if node.kind() == Kind::HardBreak { "\n" } else { "\u{1}" }.into()
    });
    (text, pos.pos - pos.offset)
}

fn is_word(piece: &str) -> bool {
    piece.chars().any(char::is_alphanumeric)
}

/// The place a letter or a word further in the same paragraph.
pub fn step(pos: &Pos, forward: bool, by: By) -> usize {
    let (text, start) = line_of(pos);
    let offset = pos.offset;
    let found = match (by, forward) {
        (By::Letter, true) => text[offset..].graphemes(true).next().map_or(offset, |letter| offset + letter.len()),
        (By::Letter, false) => {
            text[..offset].graphemes(true).next_back().map_or(offset, |letter| offset - letter.len())
        }
        // To the beginning of the next word, and of the one before.
        (By::Word, true) => {
            let mut pieces = text.split_word_bound_indices().skip_while(|(at, piece)| at + piece.len() <= offset);
            pieces.next();
            pieces.find(|(_, piece)| !piece.trim().is_empty()).map_or(text.len(), |(at, _)| at)
        }
        (By::Word, false) => {
            let pieces = text.split_word_bound_indices().take_while(|(at, _)| *at < offset);
            pieces.filter(|(_, piece)| !piece.trim().is_empty()).last().map_or(0, |(at, _)| at)
        }
    };
    start + found
}

/// The word around a place, or the space between two.
pub fn word_at(pos: &Pos) -> (usize, usize) {
    let (text, start) = line_of(pos);
    let offset = pos.offset;
    let all: Vec<(usize, &str)> = text.split_word_bound_indices().collect();
    let here = all.iter().find(|(at, piece)| *at <= offset && offset < at + piece.len());
    // At its end a word is still meant.
    let before = all.iter().find(|(at, piece)| at + piece.len() == offset && is_word(piece));
    let own = match (here, before) {
        (Some((_, piece)), Some(before)) if !is_word(piece) => Some(before),
        (here, before) => here.or(before).or(all.last()),
    };
    own.map_or((pos.pos, pos.pos), |(at, piece)| (start + at, start + at + piece.len()))
}

/// Whether the caret is at the edge of its paragraph.
fn at_edge(pos: &Pos, forward: bool) -> bool {
    pos.offset == if forward { pos.parent().content().size() } else { 0 }
}

/// What comes next to the paragraph or node that is selected.
fn beside(doc: &Node, selection: &Selection, forward: bool) -> Option<Selection> {
    let side = doc.resolve(if forward { selection.to(doc) } else { selection.from(doc) });
    let start = if !side.parent().kind().is_textblock() {
        side
    } else if side.depth() > 0 {
        let depth = side.depth();
        doc.resolve(if forward { side.after(depth) } else { side.before(depth) })
    } else {
        return None;
    };
    Selection::find(&start, forward, false)
}

/// The cell whose edge the caret is at.
fn cell_edge(doc: &Node, selection: &Selection, forward: bool, at_line_edge: bool) -> Option<usize> {
    if !selection.is_text() || !at_line_edge {
        return None;
    }
    let head = doc.resolve(selection.head(doc));
    for d in (0..head.depth()).rev() {
        let parent = head.node(d);
        let index = if forward { head.index_after(d) } else { head.index(d) };
        if index != if forward { parent.len() } else { 0 } {
            return None;
        }
        if parent.kind().is_cell() {
            return Some(head.before(d));
        }
    }
    None
}

fn cell_beside(doc: &Node, cell: usize, across: bool, forward: bool) -> Option<usize> {
    let (grid, start) = Grid::around(doc, cell);
    grid.next(cell - start, across, forward).map(|cell| start + cell)
}

fn gap(doc: &Node, selection: &Selection, forward: bool) -> Option<Selection> {
    let mut start = if forward { selection.to(doc) } else { selection.from(doc) };
    let mut must_move = selection.is_empty(doc);
    if selection.is_text() {
        let pos = doc.resolve(start);
        if pos.depth() == 0 {
            return None;
        }
        must_move = false;
        start = if forward { pos.after(pos.depth()) } else { pos.before(pos.depth()) };
    }
    find_gap(doc, start, forward, must_move).map(Selection::Gap)
}

/// What an arrow to the side does. Says nothing if the caret can't go any further.
pub fn sideways(doc: &Node, selection: &Selection, forward: bool, extend: bool, by: By) -> Option<Selection> {
    let (anchor, head) = selection.ends(doc);
    let at = doc.resolve(head);
    let in_text = selection.is_text();
    if let Selection::Cells { anchor, head } = *selection {
        if !extend {
            return Some(Selection::near_at(doc, head, forward));
        }
        return cell_beside(doc, head, true, forward).map(|head| Selection::Cells { anchor, head });
    }
    let edge = in_text && at_edge(&at, forward);
    if extend {
        if let Some(cell) = cell_edge(doc, selection, forward, edge) {
            return cell_beside(doc, cell, true, forward).map(|head| Selection::Cells { anchor: cell, head });
        }
        if !in_text {
            let next = beside(doc, selection, forward)?;
            return next
                .is_text()
                .then(|| Selection::Text {
                    anchor: if forward { selection.from(doc) } else { selection.to(doc) },
                    head: next.head(doc),
                })
                .map(|s| s.fitted(doc));
        }
        let head = if edge {
            let outside = if forward { at.after(at.depth()) } else { at.before(at.depth()) };
            Selection::find(&doc.resolve(outside), forward, true)?.head(doc)
        } else {
            step(&at, forward, by)
        };
        return Some(Selection::Text { anchor, head });
    }
    if in_text && anchor != head {
        return Some(Selection::caret(if forward { anchor.max(head) } else { anchor.min(head) }));
    }
    if let Selection::Node(pos) = *selection
        && doc.node_at(pos).is_some_and(|node| node.kind().is_inline())
    {
        return Some(Selection::caret(if forward { pos + 1 } else { pos }));
    }
    if edge || !in_text {
        if let Some(cell) = cell_edge(doc, selection, forward, edge) {
            let outside = if forward { cell + doc.node_at(cell).map_or(0, Node::size) } else { cell };
            return Some(Selection::near_at(doc, outside, forward));
        }
        return gap(doc, selection, forward).or_else(|| beside(doc, selection, forward));
    }
    if by == By::Letter && at.text_offset() == 0 {
        // A footnote is selected before the caret goes past it.
        let node = if forward { at.node_after() } else { at.node_before() };
        if let Some(node) = node.filter(|node| !node.is_text() && node.kind().is_selectable()) {
            return Some(Selection::Node(if forward { head } else { head - node.size() }));
        }
    }
    Some(Selection::caret(step(&at, forward, by)))
}

/// Where the caret stands in the line above or below, and how far from the left.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub pos: usize,
    pub side: Affinity,
    pub goal: f32,
}

/// The place in the next line of the text, whatever block that is in.
pub fn next_line(flow: &Flow, from: Line, down: bool) -> Option<Line> {
    let start = flow.caret(from.pos, from.side)?;
    let step = (0.5 * start.h).max(4.0);
    let mut y = if down { start.bottom() + 1.0 } else { start.y - 1.0 };
    for _ in 0..200 {
        if y < -step || y > flow.height() + step {
            return None;
        }
        if let Some(Under::Text { pos, side }) = flow.hit(from.goal, y)
            && let Some(there) = flow.caret(pos, side)
            && (if down { there.y >= start.bottom() - 2.0 } else { there.bottom() <= start.y + 2.0 })
        {
            return Some(Line { pos, side, ..from });
        }
        y += if down { step } else { -step };
    }
    None
}

/// What an arrow up or down does. The new side and how far from the left come with it.
pub fn vertically(e: &mut Edit, flow: &Flow, from: Line, down: bool, extend: bool) -> Option<Line> {
    let selection = e.selection();
    let (doc, still) = (e.doc.clone(), Line { ..from });
    let go = |e: &mut Edit, selection: Selection| {
        let pos = selection.head(&doc);
        e.select(selection);
        Some(Line { pos, side: Affinity::Downstream, ..still })
    };
    if let Selection::Cells { anchor, head } = selection {
        if !extend {
            return go(e, Selection::near_at(&doc, head, down));
        }
        let head = cell_beside(&doc, head, false, down)?;
        return go(e, Selection::Cells { anchor, head });
    }
    let next = if selection.is_text() { next_line(flow, from, down) } else { None };
    let same_block = |a: usize, b: usize| doc.resolve(a).same_parent(&doc.resolve(b));
    // Whether the caret is in the first or last line of its paragraph.
    let edge = next.is_none_or(|next| !same_block(from.pos, next.pos));
    if let Some(cell) = cell_edge(&doc, &selection, down, edge) {
        if extend {
            let head = cell_beside(&doc, cell, false, down)?;
            return go(e, Selection::Cells { anchor: cell, head });
        }
        if selection.is_empty(&doc) {
            if let Some(cell) = cell_beside(&doc, cell, false, down) {
                let inside = Selection::near_at(&doc, cell, true);
                // In the line of that cell that comes first, as far from the left as here.
                let pos = inside.head(&doc);
                let line = flow.caret(pos, Affinity::Downstream);
                if let Some(Under::Text { pos, side }) =
                    line.and_then(|line| flow.hit(from.goal, line.y + line.h / 2.0))
                {
                    e.select(Selection::caret(pos));
                    return Some(Line { pos, side, ..from });
                }
                return go(e, inside);
            }
            let cell = doc.resolve(cell);
            let depth = cell.depth() - 1;
            let table = cell.before(depth)..cell.after(depth);
            let next = Selection::near_at(&doc, if down { table.end } else { table.start }, down);
            // Beside a table at the edge of the text there may only be a gap.
            if !table.contains(&next.head(&doc)) {
                return go(e, next);
            }
        }
    }
    if extend {
        let anchor = selection.ends(&doc).0;
        let line = match next {
            Some(line) => line,
            // From the last line to its end, and from the first to its beginning.
            None if selection.is_text() => {
                let pos = if down { Selection::at_end(&doc).to(&doc) } else { Selection::at_start(&doc).from(&doc) };
                Line { pos, side: Affinity::Downstream, ..from }
            }
            None => return None,
        };
        e.select(Selection::between(&doc, anchor, line.pos));
        return Some(line);
    }
    if edge && arrow_in_code(e, down) {
        let selection = e.selection();
        let pos = selection.head(&e.doc);
        return Some(Line { pos, side: Affinity::Downstream, ..from });
    }
    if edge && let Some(gap) = gap(&doc, &selection, down) {
        return go(e, gap);
    }
    if edge && selection.is_empty(&doc) || !selection.is_text() {
        match beside(&doc, &selection, down) {
            Some(node @ Selection::Node(_)) => return go(e, node),
            Some(text) if !selection.is_text() => return go(e, text),
            _ => {}
        }
    }
    let line = next.or_else(|| {
        let pos = doc.resolve(from.pos);
        let end = pos.end(pos.depth());
        // Nothing comes after the last line, so the caret goes to its end.
        selection.is_text().then(|| Line {
            pos: if down { end } else { pos.start(pos.depth()) },
            side: Affinity::Downstream,
            ..from
        })
    })?;
    e.caret(line.pos);
    Some(line)
}

/// Deletes a letter or a word beside the caret, or what is selected.
pub fn delete(e: &mut Edit, forward: bool, by: By) -> bool {
    if delete_selection(e) {
        return true;
    }
    let selection = e.selection();
    let Some(cursor) = selection.cursor() else { return false };
    let at = e.doc.resolve(cursor);
    let mut to = step(&at, forward, by);
    if by == By::Letter && !forward {
        // Of a letter with accents put on it one after the other, the last one goes.
        to = usual_side(&at, to);
    }
    if to == cursor {
        return false;
    }
    let marks = at.marks();
    e.delete(cursor.min(to), cursor.max(to));
    // What is written next is set like what was deleted.
    if e.doc.resolve(cursor.min(to)).parent().is_empty() {
        e.ensure_marks(&marks);
    }
    true
}

/// Selects from one place to another, by words or paragraphs if it was begun like that.
pub fn between(doc: &Node, first: (usize, usize), now: (usize, usize)) -> Selection {
    let (a, b) = (doc.resolve(first.0), doc.resolve(now.0));
    // From one cell to another, the cells are selected.
    if let (Some(from), Some(to)) = (table::cell_around(&a), table::cell_around(&b))
        && from != to
        && table::same_table(&doc.resolve(from), &doc.resolve(to))
    {
        return Selection::Cells { anchor: from, head: to };
    }
    if now.0 < first.0 {
        Selection::between(doc, first.1, now.0)
    } else {
        Selection::between(doc, first.0, now.1.max(first.1))
    }
}
