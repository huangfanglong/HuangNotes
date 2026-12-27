//! One edit of a text: changes of the document, of what is selected, and of the marks
//! that the next letters get.

use std::ops::{Deref, DerefMut};

use serde_json::Value;

use crate::change::{Change, Step};
use crate::history::Back;
use crate::model::{Fragment, Kind, Mark, MarkKind, Marks, Node, Slice};
use crate::select::Selection;

/// What an edit is to the history.
#[derive(Clone, Debug, Default)]
pub(crate) enum Past {
    /// Can be undone.
    #[default]
    Kept,
    /// Came from elsewhere. It stays when what was written here is undone.
    Outside,
    /// Is itself an undoing.
    Back(Box<Back>),
}

#[derive(Clone)]
pub struct Edit {
    change: Change,
    selection: Selection,
    /// How many steps there were when it was selected.
    selected_at: usize,
    /// The marks for the next letters, and for how many steps they were meant.
    stored: Option<(Marks, usize)>,
    pub(crate) reselected: bool,
    pub(crate) past: Past,
    /// What comes now can be undone by itself.
    pub(crate) begin: bool,
    /// Belongs to a word that an input method is still writing.
    pub(crate) composing: Option<u32>,
    /// Addresses in it stay as they are.
    pub(crate) no_links: bool,
    /// The place where something was typed that turned into something else.
    pub(crate) typed: Option<(usize, usize, String)>,
    /// The view should go where the caret is.
    pub(crate) follow: bool,
    /// When it was made, in milliseconds.
    pub(crate) time: u64,
}

impl Deref for Edit {
    type Target = Change;
    fn deref(&self) -> &Change {
        &self.change
    }
}

impl DerefMut for Edit {
    fn deref_mut(&mut self) -> &mut Change {
        &mut self.change
    }
}

impl Edit {
    pub(crate) fn new(doc: Node, selection: Selection, stored: Option<Marks>, time: u64) -> Self {
        Self {
            change: Change::new(doc),
            selection,
            selected_at: 0,
            stored: stored.map(|marks| (marks, 0)),
            reselected: false,
            past: Past::Kept,
            begin: false,
            composing: None,
            no_links: false,
            typed: None,
            follow: true,
            time,
        }
    }

    /// Does all of it or nothing.
    pub fn attempt(&mut self, run: impl FnOnce(&mut Self) -> bool) -> bool {
        let mut next = self.clone();
        let done = run(&mut next);
        if done {
            *self = next;
        }
        done
    }

    /// Whether it would work.
    pub fn can(&self, run: impl FnOnce(&mut Self) -> bool) -> bool {
        run(&mut self.clone())
    }

    /// It came from elsewhere: undoing leaves it, and the view stays where it is.
    pub fn outside(&mut self) -> &mut Self {
        self.past = Past::Outside;
        self.follow = false;
        self
    }

    /// Can be undone apart from what was written right before.
    pub fn begin(&mut self) -> &mut Self {
        self.begin = true;
        self
    }

    pub fn stay(&mut self) -> &mut Self {
        self.follow = false;
        self
    }

    pub fn is_outside(&self) -> bool {
        matches!(self.past, Past::Outside)
    }

    pub fn changed(&self) -> bool {
        !self.change.is_empty()
    }

    pub fn selection(&mut self) -> Selection {
        let steps = self.steps.len();
        if self.selected_at < steps {
            let mapping = self.mapping.from(self.selected_at);
            self.selection = self.selection.moved(&self.docs[self.selected_at], &self.doc, &mapping);
            self.selected_at = steps;
        }
        self.selection.clone()
    }

    pub fn select(&mut self, selection: Selection) {
        self.selection = selection;
        self.selected_at = self.steps.len();
        self.reselected = true;
        self.stored = None;
    }

    pub fn caret(&mut self, pos: usize) {
        self.select(Selection::caret(pos));
    }

    /// Puts the caret at a position, or close to it where there is no text.
    pub fn caret_or_near(&mut self, pos: usize) {
        let text = self.doc.resolve(pos).parent().kind().is_textblock();
        if text { self.caret(pos) } else { self.select_near(pos, true) }
    }

    /// Selects the place for a caret that is closest to a position.
    pub fn select_near(&mut self, pos: usize, forward: bool) {
        let selection = Selection::near_at(&self.doc, pos, forward);
        self.select(selection);
    }

    /// Marks that were chosen for the next letters, apart from those around them.
    pub fn stored(&self) -> Option<&Marks> {
        self.stored.as_ref().filter(|(_, at)| *at == self.steps.len()).map(|(marks, _)| marks)
    }

    pub fn store(&mut self, marks: Option<Marks>) {
        self.stored = marks.map(|marks| (marks, self.steps.len()));
    }

    pub fn ensure_marks(&mut self, marks: &Marks) {
        let (from, _) = self.selected();
        let now = self.stored().cloned().unwrap_or_else(|| self.doc.resolve(from).marks());
        if now != *marks {
            self.store(Some(marks.clone()));
        }
    }

    /// The marks that a letter at the caret would get.
    pub fn marks_at_head(&mut self) -> Marks {
        let selection = self.selection();
        self.stored().cloned().unwrap_or_else(|| self.doc.resolve(selection.head(&self.doc)).marks())
    }

    pub fn store_mark(&mut self, mark: &Mark) {
        let marks = self.marks_at_head().add(mark);
        self.ensure_marks(&marks);
    }

    pub fn unstore_mark(&mut self, kind: MarkKind) {
        let marks = self.marks_at_head().without_kind(kind);
        self.ensure_marks(&marks);
    }

    /// The first piece that is selected.
    pub fn selected(&mut self) -> (usize, usize) {
        let selection = self.selection();
        selection.ranges(&self.doc)[0]
    }

    pub fn ranges(&mut self) -> Vec<(usize, usize)> {
        let selection = self.selection();
        selection.ranges(&self.doc)
    }

    /// Puts a piece in place of what is selected.
    pub fn replace_selection(&mut self, slice: &Slice) {
        let since = self.steps.len();
        let selection = self.selection();
        if matches!(selection, Selection::All) && slice.content.is_empty() {
            let size = self.doc.content().size();
            self.delete(0, size);
            let start = Selection::at_start(&self.doc);
            if start != self.selection() {
                self.select(start);
            }
            return;
        }
        let ranges = selection.ranges(&self.doc);
        let none = Slice::default();
        if matches!(selection, Selection::Cells { .. }) {
            for (i, (from, to)) in ranges.iter().enumerate() {
                let (from, to) = (self.moved(*from, true, since), self.moved(*to, true, since));
                self.replace(from, to, if i > 0 { &none } else { slice });
            }
            let end = self.moved(ranges[0].1, true, since);
            if let Some(near) = Selection::find(&self.doc.resolve(end), false, false) {
                self.select(near);
            }
            return;
        }
        let across = match selection {
            Selection::Text { .. } if slice.content.is_empty() => {
                let (from, to) = (self.doc.resolve(ranges[0].0), self.doc.resolve(ranges[0].1));
                from.marks_across(&to)
            }
            _ => None,
        };
        let (mut last, mut parent) = (slice.content.last(), None);
        for _ in 0..slice.open_end {
            parent = last;
            last = last.and_then(|node| node.content().last());
        }
        let before =
            last.map_or_else(|| parent.is_some_and(|p| p.kind().is_textblock()), |node| node.kind().is_inline());
        for (i, (from, to)) in ranges.into_iter().enumerate() {
            let (from, to) = (self.moved(from, true, since), self.moved(to, true, since));
            self.replace_range(from, to, if i > 0 { &none } else { slice });
            if i == 0 {
                self.select_end_of_new(since, !before);
            }
        }
        if let Some(marks) = across {
            self.ensure_marks(&marks);
        }
    }

    pub fn delete_selection(&mut self) {
        self.replace_selection(&Slice::default());
    }

    /// Puts a node in place of what is selected. It gets the marks of what was there.
    pub fn replace_selection_with(&mut self, node: Node, inherit: bool) {
        let selection = self.selection();
        let node = if inherit {
            let (from, to) = self.selected();
            let around = || {
                let from = self.doc.resolve(from);
                if selection.is_empty(&self.doc) {
                    from.marks()
                } else {
                    from.marks_across(&self.doc.resolve(to)).unwrap_or_default()
                }
            };
            let marks = self.stored().cloned().unwrap_or_else(around);
            node.marked(marks)
        } else {
            node
        };
        if matches!(selection, Selection::Cells { .. }) {
            return self.replace_selection(&Slice::closed(node));
        }
        let since = self.steps.len();
        let inline = node.kind().is_inline();
        let mut node = Some(node);
        for (from, to) in selection.ranges(&self.doc) {
            let (from, to) = (self.moved(from, true, since), self.moved(to, true, since));
            match node.take() {
                Some(node) => {
                    self.replace_range_with(from, to, node);
                    self.select_end_of_new(since, !inline);
                }
                None => self.delete_range(from, to),
            }
        }
    }

    /// Puts the caret behind what the last step brought in.
    pub(crate) fn select_end_of_new(&mut self, since: usize, forward: bool) {
        let Some(last) = self.steps.len().checked_sub(1).filter(|last| *last >= since) else { return };
        if !matches!(self.steps[last], Step::Replace { .. } | Step::Around { .. }) {
            return;
        }
        let mut end = None;
        self.mapping.maps()[last].for_each(&mut |_, (_, to)| end = end.or(Some(to)));
        if let Some(end) = end {
            self.select_near(end, forward);
        }
    }

    /// Writes in place of what is selected.
    pub fn write(&mut self, text: &str) {
        if text.is_empty() { self.delete_selection() } else { self.replace_selection_with(Node::words(text), true) }
    }

    /// Writes in place of what is between two positions.
    pub fn write_at(&mut self, text: &str, from: usize, to: usize) {
        if text.is_empty() {
            return self.delete_range(from, to);
        }
        let marks = self.stored().cloned().or_else(|| {
            let start = self.doc.resolve(from);
            if from == to { Some(start.marks()) } else { start.marks_across(&self.doc.resolve(to)) }
        });
        self.replace_range_with(from, to, Node::text_with(text.into(), marks.unwrap_or_default()));
        let selection = self.selection();
        if !selection.is_empty(&self.doc) && selection.to(&self.doc) == from + text.len() {
            self.select_near(from + text.len(), true);
        }
    }

    /// New properties for the node at a position.
    pub fn set_attrs(&mut self, pos: usize, attrs: &Value) {
        if let Some(kind) = self.doc.node_at(pos).map(Node::kind) {
            self.set_node(pos, kind, attrs);
        }
    }

    /// Puts nodes in place of what is between two positions, and the caret behind them.
    /// Blocks go in the place of an empty line.
    pub fn insert_nodes(&mut self, mut from: usize, mut to: usize, nodes: Vec<Node>) {
        let blocks = nodes.iter().all(|node| node.kind().is_block());
        if nodes.iter().all(|node| node.is_text() && node.marks().is_empty()) {
            let text: String = nodes.iter().filter_map(Node::text).collect();
            self.write_at(&text, from, to);
        } else {
            let place = self.doc.resolve(from);
            let parent = place.parent();
            if from == to
                && blocks
                && parent.kind().is_textblock()
                && parent.kind() != Kind::CodeBlock
                && parent.is_empty()
            {
                from -= 1;
                to += 1;
            }
            let place = self.doc.resolve(from);
            let parent = place.parent();
            if place.offset == 0 && parent.kind().is_textblock() && !parent.is_empty() && blocks {
                from = from.saturating_sub(1);
            }
            self.replace_with(from, to, Fragment::from(nodes));
        }
        let last = self.steps.len().saturating_sub(1);
        self.select_end_of_new(last, false);
    }

    /// Puts a copied piece in place of what is selected, cells into the cells of a table.
    pub fn paste(&mut self, slice: &Slice) -> bool {
        if crate::table::insert_cells(self, slice) {
            return true;
        }
        match slice.content.first() {
            Some(node) if slice.open_start + slice.open_end == 0 && slice.content.len() == 1 => {
                self.replace_selection_with(node.clone(), false)
            }
            _ => self.replace_selection(slice),
        }
        true
    }

    /// The same in place of what is selected.
    pub fn insert_here(&mut self, nodes: Vec<Node>) {
        let selection = self.selection();
        let (from, to) = (selection.from(&self.doc), selection.to(&self.doc));
        self.insert_nodes(from, to, nodes);
    }
}
