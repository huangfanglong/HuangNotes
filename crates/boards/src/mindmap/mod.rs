//! Mind maps.

mod clipboard;
mod editing;
mod keys;
mod layout;
mod looks;
mod menus;
mod model;
mod moves;
mod outline;
mod picture;
mod pointer;
mod topic;
mod view;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use huangnotes_base::spelling::{Spelling, around};
use huangnotes_base::types::Changes;
use huangnotes_base::{Id, Window, tasks, with};
use rune::{El, LiveRegion, TextEdit, Tx};
use serde_json::Value;

use crate::board::glide::{Glide, Places};
use crate::board::known::refresh;
use crate::board::part::{Base, Board, act, settle};
use crate::board::picker::{self, Anchor, Choice, Finding, Picker, Picks, find_notes};
use crate::board::space::{Point, Rect};
use crate::host::Where;
use editing::Editing;
use layout::{Layout, Placed, arrange};
use looks::{Setting, Text, Typesetter};
use model::{Topic, notes_in};
use pointer::Pointer;

pub use picture::to_svg;
pub use view::{preview, view};

/// An open mind map.
pub struct Mindmap {
    map: Editing,
    title: String,
    spelling: Spelling,
    readonly: bool,
    /// How many changes were to be saved when it could be edited last.
    kept: u64,
    /// Changes since then that are not to be saved.
    unkept: u64,
    base: Base,
    glide: Glide,
    /// The one field that takes the keys for all topics. It always holds the text of the
    /// selected topic, marked, and stays out of sight until something is typed. So the
    /// first key replaces the text, and an input method can start with it.
    field: TextEdit,
    focused: bool,
    pointer: Pointer,
    picker: Option<Picker>,
    set: Typesetter,
    laid: RefCell<Option<(Shape, Rc<Layout>)>>,
    /// The layout for which everything has gone to its place, and whether someone wrote then.
    placed: Option<(Rc<Layout>, bool)>,
    /// What a screen reader was told last.
    said: String,
    /// Known once it is on screen.
    own: Option<Id<Self>>,
}

/// What a layout depends on: the topics, and the text that is written into one of them.
type Shape = (Rc<Topic>, Option<(String, String)>);

impl Mindmap {
    pub fn new(content: &Value, title: &str, readonly: bool) -> Self {
        let mut mindmap = Self {
            map: Editing::new(content),
            title: title.into(),
            spelling: Spelling::default(),
            readonly,
            kept: 0,
            unkept: 0,
            base: Base::new(0.6),
            glide: Glide::default(),
            field: TextEdit::default(),
            focused: false,
            pointer: Pointer::default(),
            picker: None,
            set: Typesetter::default(),
            laid: RefCell::default(),
            placed: None,
            said: String::new(),
            own: None,
        };
        mindmap.fill_field();
        mindmap
    }

    /// Another device changed it. What was in view stays in view.
    pub fn replace(&mut self, content: &Value) {
        let bare = self.map.bare();
        self.map.replace(content);
        self.fill_field();
        if bare {
            let (all, middle) = (self.content(), self.middle());
            self.base.port.open(all, middle);
        }
        // Whoever has the content has no window at hand, so the rest follows in a moment.
        if let Some(id) = self.own {
            tasks::spawn(async move { with(move |w, tx| settle(id, w, tx.clock())).await });
        }
    }

    /// What is to be stored, with the text that is still being written.
    pub fn read(&self) -> Value {
        self.map.content()
    }

    /// Rises with every change that has to be saved. Topics fold in a note that can't be
    /// edited too, but that isn't kept.
    pub fn edits(&self) -> u64 {
        if self.readonly { self.kept } else { self.map.edits - self.unkept }
    }

    /// For a note that can no longer be edited, or can be again.
    pub fn set_readonly(&mut self, readonly: bool) {
        if readonly && !self.readonly {
            self.map.commit();
            self.fill_field();
            self.kept = self.edits();
        } else if self.readonly && !readonly {
            self.unkept = self.map.edits - self.kept;
        }
        self.readonly = readonly;
    }

    pub fn set_spelling(&mut self, spelling: Spelling) {
        self.spelling = spelling;
    }

    /// Has the field of the topic that is being written mark misspelled words.
    fn mark_words(&self, field: El) -> El {
        let layout = self.layout();
        let texts: Vec<&str> = layout.topics.iter().map(|one| &*one.topic.text).collect();
        let place = layout.topics.iter().position(|one| one.id() == self.map.selected).unwrap_or(0);
        self.spelling.mark(field, &self.field.text, around(&texts, place).copied())
    }

    /// The note was renamed.
    pub fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }

    /// The text in the selected topic while it is open, with what an input method holds.
    fn open_text(&self) -> Option<String> {
        if self.field.is_composing() { Some(self.field.display().0.to_string()) } else { self.map.draft.clone() }
    }

    fn writing(&self) -> bool {
        self.map.draft.is_some() || self.field.is_composing()
    }

    fn setting(&self, topic: &Topic, depth: usize) -> Rc<Setting> {
        let open = if topic.id == self.map.selected { self.open_text() } else { None };
        let text = open.as_deref().unwrap_or(&topic.text);
        self.set.set(Text { text, linked: topic.note.is_some(), open: open.is_some() }, depth)
    }

    fn layout(&self) -> Rc<Layout> {
        let shape = (self.map.root.clone(), self.open_text().map(|text| (self.map.selected.clone(), text)));
        let mut laid = self.laid.borrow_mut();
        match &*laid {
            Some((known, layout)) if Rc::ptr_eq(&known.0, &shape.0) && known.1 == shape.1 => layout.clone(),
            _ => {
                let layout = Rc::new(arrange(&self.map.root, &|topic, depth| self.setting(topic, depth).size));
                *laid = Some((shape, layout.clone()));
                layout
            }
        }
    }

    /// The selected topic with its place.
    fn here(&self) -> Placed {
        let layout = self.layout();
        layout.get(&self.map.selected).unwrap_or(layout.root()).clone()
    }

    /// Where a topic is now, which can be on its way.
    fn now(&self, one: &Placed) -> Rect {
        let settled = self.placed.as_ref().is_some_and(|(layout, _)| Rc::ptr_eq(layout, &self.layout()));
        let at = if settled { self.glide.at(one.id()) } else { None };
        Rect::at(at.unwrap_or(one.rect.corner()), one.rect.size())
    }

    fn show(&mut self, now: f64, still: bool) {
        let here = self.here().rect;
        self.base.port.show(here, now, still);
    }

    /// Keeps the text of the selected topic in the field, marked while nobody writes.
    fn fill_field(&mut self) {
        if self.field.is_composing() {
            return;
        }
        let text = self.map.draft.as_ref().unwrap_or(&self.map.topic().text);
        if self.field.text != *text {
            self.field.replace_text(text.clone());
            self.field.set_caret(self.field.text.len());
        }
        if self.map.draft.is_none() {
            // From the end, so that an input method opens where the topic begins.
            self.field.set_selection(self.field.text.len(), 0);
        }
    }

    /// Starts writing at the end of the text, or of another one.
    fn edit(&mut self, text: Option<String>, tx: &mut Tx) {
        if self.readonly {
            return;
        }
        self.map.edit(text);
        self.fill_field();
        self.field.set_caret(self.field.text.len());
        self.show(tx.clock(), false);
        self.focus(tx);
    }

    /// Something was typed. It isn't if the text is still marked: then the field only got
    /// that of another topic.
    fn typed(&mut self, now: f64) {
        let field = &self.field;
        if self.map.draft.is_none() && field.text == self.map.topic().text && field.range() == (0, field.text.len()) {
            return;
        }
        self.map.write(self.field.text.clone());
        self.show(now, true);
    }

    fn add(&mut self, place: editing::Where, tx: &mut Tx) {
        self.map.add(place);
        self.edit(None, tx);
    }

    fn focus(&self, tx: &mut Tx) {
        if let Some(id) = self.own {
            tx.focus(view::field_key(id), false);
        }
    }

    /// Opens the note the topic points to.
    fn follow(&mut self) {
        let known = &self.base.known;
        if let Some(note) = &self.map.topic().note
            && (known.notes.contains_key(note) || !known.ready)
        {
            self.base.open(note, Where::Beside);
        }
    }

    /// Asks for a note to link the selected topic to.
    fn ask_link(&mut self, id: Id<Self>, tx: &mut Tx) {
        let (rect, port) = (self.here().rect, &self.base.port);
        let (top, bottom) = (port.outside(rect.corner()), port.outside(Point::new(rect.x, rect.bottom())));
        let at = Anchor::Below(Point::new(top.x, bottom.y + 6.0), Some(top.y - 6.0));
        picker::open(self, id, Picker::new(at, "Link a note", "No note has that title."), tx);
    }

    /// Copies the selected branch, and takes it out if it is cut.
    fn copy(&mut self, cut: bool, tx: &mut Tx) {
        tx.copy(clipboard::keep(self.map.topic()));
        if cut && !self.readonly {
            self.map.remove();
        }
    }

    fn paste(&mut self, text: &str, now: f64) {
        self.map.paste(&clipboard::topics_from(text));
        self.show(now, false);
    }

    /// The topic that is dragged and everything inside it.
    fn moving(&self) -> HashSet<String> {
        let mut ids = HashSet::new();
        if let Some(dragged) = self.pointer.dragged() {
            for one in &self.layout().topics {
                if one.id() == dragged.id || one.parent.as_ref().is_some_and(|parent| ids.contains(parent)) {
                    ids.insert(one.id().to_owned());
                }
            }
        }
        ids
    }

    /// Tells a screen reader which topic is selected.
    fn say(&mut self, tx: &mut Tx) {
        let words = if self.focused && !self.writing() { self.spoken() } else { String::new() };
        if words != self.said {
            if !words.is_empty() {
                tx.announce(words.clone(), LiveRegion::Polite);
            }
            self.said = words;
        }
    }
}

impl Board for Mindmap {
    fn base(&mut self) -> &mut Base {
        &mut self.base
    }

    fn content(&self) -> Option<Rect> {
        Some(self.layout().bounds)
    }

    fn middle(&self) -> Point {
        self.layout().root().rect.middle()
    }

    fn settle(&mut self, now: f64) {
        let (layout, writing) = (self.layout(), self.writing());
        let before = self.placed.as_ref();
        if before.is_none_or(|(before, wrote)| !Rc::ptr_eq(before, &layout) || *wrote != writing) {
            let as_many = before.is_some_and(|(before, _)| before.topics.len() == layout.topics.len());
            // While someone types, the rest makes room at once.
            let still = before.is_none() || (writing && as_many) || self.base.port.motionless.get();
            let goal: Places = layout.topics.iter().map(|one| (one.id().to_owned(), one.rect.corner())).collect();
            // A new topic comes out of the one it belongs to.
            self.glide.to(goal, now, still, |id| layout.get(id)?.parent.clone());
            self.placed = Some((layout, writing));
        }
        self.fill_field();
        self.base.known.follow(notes_in(&self.map.root));
    }

    fn step(&mut self, now: f64) {
        let drifting = self.base.port.drifting();
        self.base.port.step(now);
        self.glide.step(now);
        if drifting {
            self.drag_on(now);
        }
    }

    fn moves(&self) -> bool {
        self.base.port.moves() || self.glide.moves()
    }
}

impl Picks for Mindmap {
    fn picker(&mut self) -> &mut Option<Picker> {
        &mut self.picker
    }

    fn find(&self, query: String) -> Finding {
        Box::pin(find_notes(query))
    }

    fn pick(&mut self, choice: &Choice, _: &mut Window, _: &mut Tx) {
        self.map.link(Some((&choice.id, &choice.title)));
    }
}

/// Call it when something in the library changed, for the notes that topics point to.
pub fn changed(id: Id<Mindmap>, w: &mut Window, changes: &Changes) {
    if w.get(id).is_some_and(|mindmap| mindmap.base.known.concerns(changes)) {
        tasks::spawn(refresh(id));
    }
}

/// Gives the keyboard to the map.
pub fn focus(id: Id<Mindmap>, tx: &mut Tx) {
    tx.focus_when_shown(view::field_key(id), false);
}

fn mount(id: Id<Mindmap>, w: &mut Window, tx: &mut Tx) {
    act(id, w, tx, |mindmap, _, _| {
        mindmap.own = Some(id);
        mindmap.base.known.again();
    });
}
