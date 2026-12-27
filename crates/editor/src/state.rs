//! A text that is being written: the document, what is selected in it, and what can be
//! undone.

use crate::change::Change;
use crate::edit::{Edit, Past};
use crate::history::History;
use crate::model::{Kind, Marks, Node};
use crate::select::Selection;
use crate::{table, typing};

#[derive(Clone)]
pub struct State {
    doc: Node,
    selection: Selection,
    stored: Option<Marks>,
    history: History,
    /// What was made of the letters typed last. The next backspace takes it back.
    typed: Option<(Change, (usize, usize, String))>,
    now: u64,
}

/// What became of an edit.
pub struct Applied {
    pub changed: bool,
    pub selected: bool,
    /// Came from elsewhere, so nothing has to be saved.
    pub outside: bool,
    /// The view should go where the caret is.
    pub follow: bool,
    /// Everything that was done to the document.
    pub change: Change,
}

impl State {
    pub fn new(doc: Node) -> Self {
        let selection = Selection::at_start(&doc);
        Self { doc, selection, stored: None, history: History::default(), typed: None, now: 0 }
    }

    pub fn doc(&self) -> &Node {
        &self.doc
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Marks that were chosen for the next letters.
    pub fn stored(&self) -> Option<&Marks> {
        self.stored.as_ref()
    }

    /// Tells what time it is, in milliseconds. Letters written shortly after each other
    /// are undone together.
    pub fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn edit(&self) -> Edit {
        Edit::new(self.doc.clone(), self.selection.clone(), self.stored.clone(), self.now)
    }

    /// An edit of what another one leaves.
    pub(crate) fn fresh(edit: &mut Edit) -> Edit {
        let selection = edit.selection();
        Edit::new(edit.doc.clone(), selection, edit.stored().cloned(), edit.time)
    }

    /// Runs a command, and applies what it did if there was something to do.
    pub fn run(&mut self, command: impl FnOnce(&mut Edit) -> bool) -> Option<Applied> {
        let mut edit = self.edit();
        command(&mut edit).then(|| self.apply(edit))
    }

    pub fn can(&self, command: impl FnOnce(&mut Edit) -> bool) -> bool {
        command(&mut self.edit())
    }

    /// Makes an edit the state of things, and tidies up behind it.
    pub fn apply(&mut self, edit: Edit) -> Applied {
        let before = self.clone();
        let mut change = Change::new(self.doc.clone());
        let mut applied = Applied {
            changed: false,
            selected: edit.reselected,
            outside: edit.is_outside(),
            follow: edit.follow,
            change: Change::new(self.doc.clone()),
        };
        let mut root = edit;
        self.take(&mut root, None);
        change.extend(&root);
        // Where one of these does something, all have another look.
        for _ in 0..12 {
            let mut any = false;
            for tidy in [Self::links, Self::tables, Self::last_line, Self::all_deleted] {
                if let Some(mut more) = tidy(self, &before, &root, &change) {
                    self.take(&mut more, Some(&root));
                    change.extend(&more);
                    any = true;
                }
            }
            if !any {
                break;
            }
        }
        applied.changed = !change.is_empty();
        applied.selected |= self.selection != before.selection;
        applied.change = change;
        applied
    }

    fn take(&mut self, edit: &mut Edit, after: Option<&Edit>) {
        self.history.note(edit, &self.selection, after);
        let selection = edit.selection();
        let stored = edit.stored().cloned();
        match (&edit.typed, after.is_some_and(|root| root.typed.is_some())) {
            (Some(typed), _) => self.typed = Some(((**edit).clone(), typed.clone())),
            (None, true) => {
                if let Some((made, _)) = &mut self.typed {
                    made.extend(edit);
                }
            }
            _ if edit.changed() || edit.reselected => self.typed = None,
            _ => {}
        }
        self.stored = stored.filter(|_| selection.cursor().is_some());
        self.selection = selection;
        self.doc = edit.doc.clone();
    }

    fn links(&self, before: &Self, root: &Edit, change: &Change) -> Option<Edit> {
        if change.is_empty() || root.no_links || root.is_outside() || self.doc == before.doc {
            return None;
        }
        let mut edit = self.edit();
        typing::link_addresses(&mut edit, change, matches!(root.past, Past::Back(_)));
        edit.changed().then_some(edit)
    }

    fn tables(&self, before: &Self, _: &Edit, _: &Change) -> Option<Edit> {
        let mut edit = self.edit();
        if !self.doc.is(&before.doc) {
            table::repair(&mut edit, &before.doc);
        }
        table::settle_selection(&mut edit);
        (edit.changed() || edit.selection() != self.selection).then_some(edit)
    }

    /// There is always a paragraph at the end to go on in.
    fn last_line(&self, _: &Self, _: &Edit, _: &Change) -> Option<Edit> {
        if self.doc.content().last().is_none_or(|node| node.kind() == Kind::Paragraph) {
            return None;
        }
        let mut edit = self.edit();
        let end = self.doc.content().size();
        edit.insert(end, Node::new(Kind::Paragraph, Vec::new()));
        edit.changed().then_some(edit)
    }

    /// A text that was deleted completely begins with a plain paragraph.
    fn all_deleted(&self, before: &Self, _: &Edit, change: &Change) -> Option<Edit> {
        if change.is_empty() || self.doc == before.doc {
            return None;
        }
        let (from, to) =
            (Selection::at_start(&before.doc).from(&before.doc), Selection::at_end(&before.doc).to(&before.doc));
        let selection = &before.selection;
        let whole =
            !selection.is_empty(&before.doc) && selection.from(&before.doc) == from && selection.to(&before.doc) == to;
        if !whole || !is_blank(&self.doc) {
            return None;
        }
        let mut edit = self.edit();
        crate::commands::clear_nodes(&mut edit);
        if !edit.changed() && self.stored.is_none() {
            return None;
        }
        edit.store(None);
        Some(edit)
    }

    /// Shows a version from elsewhere. Only the blocks that differ are replaced, so the
    /// caret and what can be undone stay.
    pub fn show(&mut self, next: Node) -> Option<Applied> {
        let (old, new) = (self.doc.content(), next.content());
        let start = old.iter().zip(new.iter()).take_while(|(a, b)| a == b).count();
        if start == old.len() && start == new.len() {
            return None;
        }
        let room = old.len().min(new.len()) - start;
        let end = old.iter().rev().zip(new.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
        let from = old.iter().take(start).map(Node::size).sum();
        let to = old.size() - old.iter().rev().take(end).map(Node::size).sum::<usize>();
        let mut edit = self.edit();
        edit.outside().replace_with(from, to, new.by_index(start, new.len() - end));
        Some(self.apply(edit))
    }

    pub fn can_undo(&self, redo: bool) -> bool {
        self.history.can(redo)
    }

    /// Takes the last change back, or brings it back.
    pub fn undo(&mut self, redo: bool) -> Option<Applied> {
        let edit = self.history.back(&self.doc, &self.selection, redo, self.now)?;
        Some(self.apply(edit))
    }

    /// Takes back what was made of the letters typed last.
    pub fn undo_typed(&mut self) -> Option<Applied> {
        let (made, place) = self.typed.clone()?;
        self.run(|e| typing::undo_rule(e, &made, &place))
    }
}

fn is_blank(node: &Node) -> bool {
    match node.text() {
        Some(text) => text.is_empty(),
        None => !node.kind().is_leaf() && node.content().iter().all(is_blank),
    }
}
