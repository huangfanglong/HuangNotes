//! An open text: what it holds, how its page is set, and where the caret is.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use huangnotes_base::look::Look;
use huangnotes_base::tasks::{self, Timer};
use huangnotes_base::{Id, Window, with};
use huangnotes_doc::text::{Count, count};
use rune::Tx;
use rune::text::Affinity;
use serde_json::{Value, json};

use super::block::Rect;
use super::code::Code;
use super::finding::Finding;
use super::flow::Flow;
use super::lists::{self, List};
use super::margin::Margin;
use super::media::Players;
use super::moving::Line;
use super::peek::{self, Peek};
use crate::edit::Edit;
use crate::model::{Kind, MarkKind, Node};
use crate::select::Selection;
use crate::state::{Applied, State};
use crate::typing::Print;

/// How a page wants its text to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub look: Look,
    /// A break is a pause between scenes, not a line.
    pub in_book: bool,
    pub scene_break: String,
    pub language: Option<String>,
    pub readonly: bool,
    /// Keeps the line being written at the same height.
    pub typewriter: bool,
    /// Only the paragraph being written is as dark as usual.
    pub dim: bool,
    pub spelling: bool,
    pub print: Print,
    pub placeholder: String,
    /// Something else comes below on the page, so little room is left free there.
    pub followed: bool,
    pub part: Option<Part>,
}

/// For a text that is only a part of its page, such as a chapter of a book that is read from
/// beginning to end. What is around it decides how much room there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// The number of its first footnote.
    pub first_note: usize,
    /// How many steps smaller its headings are than in a text of its own.
    pub deeper: u32,
}

/// What a text says by its colour when two versions of it are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// It is only there to tell where the rest belongs.
    Quiet,
    Added,
    Removed,
}

/// A block that has a tone, or some of its words, by bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toned {
    pub block: usize,
    pub words: Option<Range<usize>>,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub words: u32,
    pub chars: u32,
    /// Words in the selection.
    pub selected: u32,
}

/// A heading, for getting around in a long text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub text: String,
    pub level: u32,
    /// The how manieth block of the text it is.
    pub block: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub id: String,
    pub text: String,
    /// The words it is about.
    pub quote: String,
    pub at: Option<i64>,
}

/// What a press of the pointer has begun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pressed {
    /// Selects from here on, by letters, words or paragraphs.
    Selecting { first: (usize, usize), clicks: u32 },
    /// May become moving what is selected.
    /// Let go at the same place, it only puts the caret there.
    Holding { x: f32, y: f32, caret: Option<usize> },
    /// Moves what is selected to where the pointer is.
    Moving,
    /// Makes a column of a table wider, by where the last cell of it begins.
    Widening { cell: usize, start: f32, width: f32 },
}

/// What the pointer is over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Over {
    #[default]
    Text,
    /// Something that opens with a press.
    Button,
    /// A picture, a line or a note, by where it begins.
    Figure(usize),
}

/// How far down the page the line is held that is being written.
const TYPEWRITER: f32 = 0.42;

/// How much of a long text is set in one go while nobody waits for it.
const SOME: usize = 6_000;

pub struct Text {
    pub(super) note: String,
    /// Tells it from other pages, also from one that shows the same note.
    number: u64,
    pub(super) state: State,
    pub(super) setting: Setting,
    /// The content as it came, if this version can't show all of it.
    unknown: Option<Value>,
    edits: u64,
    pub(super) flow: RefCell<Flow>,
    pub(super) code: Code,
    pub(super) players: Players,
    /// Notes that are shown in the text: for how wide a page they were measured, and how high
    /// they are there.
    pub(super) embeds: RefCell<HashMap<String, (f32, f32)>>,
    /// At which end of a line the caret is where two meet, and how far from the left it
    /// wants to be when it goes up and down.
    pub(super) side: Affinity,
    pub(super) goal: Option<f32>,
    pub(super) focused: bool,
    /// Where the page is in the window, and which part of it is drawn.
    pub(super) place: Rect,
    pub(super) drawn: Cell<(f32, f32)>,
    /// The page is about to be scrolled to this place.
    pub(super) aims: Cell<Option<usize>>,
    pub(super) pressed: Option<Pressed>,
    /// The cells of a table as they were before a column of it was made wider.
    pub(super) widening: Vec<(usize, Value)>,
    /// Where what is being moved would go.
    pub(super) drop: Option<usize>,
    /// What was dragged out of the page last, by its name. If it comes back, it is moved.
    pub(super) lent: Option<String>,
    /// Where in the window something is held over the page, and what scrolls it meanwhile.
    pub(super) held: Option<(f32, f32)>,
    pub(super) drifting: Timer,
    /// The word that an input method is writing.
    pub(super) composing: Option<(usize, usize)>,
    pub(super) composed: u32,
    /// The border of a column that is under the pointer.
    pub(super) border: Option<usize>,
    pub(super) over: Over,
    /// The last change came from a key, and not from the pointer or a menu.
    pub(super) writing: bool,
    /// The part of the window in which the page is scrolled, and whether that window is the
    /// one in use.
    pub(super) sight: Cell<Rect>,
    pub(super) in_front: Cell<bool>,
    /// Where the things are that something floats above, and whether they were in sight.
    pub(super) floats: RefCell<Vec<(Rect, bool)>>,
    pub(super) finding: Option<Finding>,
    pub(super) margin: Option<Margin>,
    pub(super) list: Option<List>,
    /// Where a list was closed. It stays closed until the caret has been elsewhere.
    pub(super) dismissed: Option<usize>,
    pub(super) peek: Peek,
    /// Pictures of pasted pages that are on their way.
    pub(super) fetching: HashSet<String>,
    /// Where the block begins that is being read aloud.
    pub(super) said: Option<usize>,
    /// What has a tone, by places in the document, and whether it is a whole block.
    pub(super) tones: Vec<(Range<usize>, bool, Tone)>,
    counted: Cell<Counted>,
    /// The words have to be counted again.
    recount: Cell<bool>,
    counting: Timer,
    setting_on: bool,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn empty() -> Node {
    Node::new(Kind::Doc, Node::new(Kind::Paragraph, Vec::new()))
}

impl Text {
    pub fn new(note: &str, content: &Value, setting: Setting) -> Self {
        let read =
            if content.get("type").is_some() { Node::read(content).map_err(|_| content.clone()) } else { Ok(empty()) };
        let (doc, unknown) = read.map_or_else(|content| (empty(), Some(content)), |doc| (doc, None));
        Self {
            note: note.into(),
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            state: State::new(doc),
            setting,
            unknown,
            edits: 0,
            flow: RefCell::default(),
            code: Code::default(),
            players: Players::default(),
            embeds: RefCell::default(),
            side: Affinity::Downstream,
            goal: None,
            focused: false,
            place: Rect::default(),
            drawn: Cell::new((0.0, 0.0)),
            aims: Cell::new(None),
            pressed: None,
            widening: Vec::new(),
            drop: None,
            lent: None,
            held: None,
            drifting: Timer::default(),
            composing: None,
            composed: 0,
            border: None,
            over: Over::default(),
            writing: false,
            sight: Cell::new(Rect::new(0.0, 0.0, 1000.0, 800.0)),
            in_front: Cell::new(true),
            floats: RefCell::default(),
            finding: None,
            margin: None,
            list: None,
            dismissed: None,
            peek: Peek::default(),
            fetching: HashSet::new(),
            said: None,
            tones: Vec::new(),
            counted: Cell::default(),
            recount: Cell::new(true),
            counting: Timer::default(),
            setting_on: false,
        }
    }

    /// The name of its page among the elements of the window.
    pub fn key(&self) -> String {
        format!("text-{}-{}", self.note, self.number)
    }

    pub fn note(&self) -> &str {
        &self.note
    }

    /// Whether it holds something that this version doesn't know. Then it can't be edited.
    pub fn is_unknown(&self) -> bool {
        self.unknown.is_some()
    }

    pub fn is_readonly(&self) -> bool {
        self.setting.readonly || self.is_unknown()
    }

    pub fn set(&mut self, setting: Setting) {
        self.setting = setting;
    }

    pub fn setting(&self) -> &Setting {
        &self.setting
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn edits(&self) -> u64 {
        self.edits
    }

    pub fn read(&self) -> Value {
        self.unknown.clone().unwrap_or_else(|| self.state.doc().write())
    }

    /// Another device changed it, or another page that shows it.
    pub fn replace(&mut self, content: &Value) {
        let doc = if content.get("type").is_some() { Node::read(content) } else { Ok(empty()) };
        match doc {
            Ok(doc) => {
                self.unknown = None;
                self.recount.set(true);
                if let Some(applied) = self.state.show(doc) {
                    self.follow_margin(|pos| applied.change.moved(pos, true, 0));
                    self.find_again();
                    peek::hide(self);
                    lists::moved(self, &applied.change);
                }
                self.settle();
            }
            Err(_) => self.unknown = Some(content.clone()),
        }
    }

    /// Sets the page again after a change of the text, so that places on it are right.
    pub(super) fn settle(&self) {
        let mut flow = self.flow.borrow_mut();
        if let Some(frame) = flow.frame().cloned() {
            flow.show(self.state.doc(), &frame, &|note, width| self.embed_height(note, width));
            self.players.keep(&|block| flow.place_of(block).is_some());
        }
    }

    /// Stops videos and sound, for when the page is no longer looked at.
    pub fn pause(&self) {
        self.players.pause();
    }

    /// As high as it was drawn last. One that is new is measured when the page is drawn.
    pub(super) fn embed_height(&self, note: &str, width: f32) -> f32 {
        self.embeds.borrow_mut().entry(note.to_owned()).or_insert((width, 40.0)).1
    }

    pub(super) fn set_until(&self, pos: usize) {
        self.flow.borrow_mut().set_until(pos, &|note, width| self.embed_height(note, width));
    }

    /// Where the caret is on the page.
    pub fn caret(&self) -> Option<Rect> {
        let head = self.state.selection().head(self.state.doc());
        self.set_until(head);
        self.flow.borrow().caret(head, self.side)
    }

    pub(super) fn line(&self) -> Line {
        let pos = self.state.selection().head(self.state.doc());
        let goal = self.goal.or_else(|| self.caret().map(|caret| caret.x)).unwrap_or(0.0);
        Line { pos, side: self.side, goal }
    }

    /// Does something to the text and what follows from that. Says whether there was
    /// something to do.
    pub fn run(&mut self, id: Id<Self>, tx: &mut Tx, command: impl FnOnce(&mut Edit) -> bool) -> bool {
        self.state.set_now((tx.clock() * 1000.0) as u64);
        match self.state.run(command) {
            Some(applied) => {
                self.applied(id, tx, applied);
                true
            }
            None => false,
        }
    }

    pub(super) fn applied(&mut self, id: Id<Self>, tx: &mut Tx, applied: Applied) {
        tx.instant();
        if applied.changed && !applied.outside {
            self.edits += 1;
        }
        self.side = Affinity::Downstream;
        self.goal = None;
        self.settle();
        self.count_later(id);
        if applied.changed {
            self.follow_margin(|pos| applied.change.moved(pos, true, 0));
            self.dismissed = self.dismissed.map(|pos| applied.change.moved(pos, true, 0));
            self.find_again();
            peek::hide(self);
        }
        lists::follow(self, id);
        if applied.follow {
            self.follow(tx);
        }
    }

    /// Takes the last change back, or brings it back.
    pub(super) fn undo(&mut self, id: Id<Self>, redo: bool, tx: &mut Tx) {
        self.state.set_now((tx.clock() * 1000.0) as u64);
        if let Some(applied) = self.state.undo(redo) {
            self.applied(id, tx, applied);
        }
    }

    /// The part of the window in which the page is seen.
    pub(super) fn sight(&self) -> Rect {
        self.sight.get()
    }

    /// Something was noted that has to be saved, though nobody wrote it.
    pub(super) fn noticed(&mut self) {
        self.edits += 1;
        self.settle();
    }

    /// Brings the caret into sight.
    pub(super) fn follow(&self, tx: &mut Tx) {
        self.aims.set(Some(self.state.selection().head(self.state.doc())));
        if self.setting.typewriter && self.writing && self.focused {
            tx.scroll_key_center_at(format!("{}/caret", self.key()), self.sight().h * TYPEWRITER);
        } else {
            tx.scroll_into_view(format!("{}/caret-room", self.key()));
        }
    }

    /// Selects something and shows it in the middle of the page. The keyboard stays where it is.
    pub(super) fn show_at(&mut self, selection: Selection, tx: &mut Tx) {
        tx.instant();
        let mut edit = self.state.edit();
        edit.select(selection);
        self.state.apply(edit);
        self.side = Affinity::Downstream;
        self.goal = None;
        self.settle();
        self.aims.set(Some(self.state.selection().head(self.state.doc())));
        tx.scroll_center(format!("{}/caret", self.key()));
    }

    /// Counting waits until nobody writes for a moment.
    pub(super) fn count_later(&mut self, id: Id<Self>) {
        self.counting.set(std::time::Duration::from_millis(200), async move {
            with(move |w, _| {
                if let Some(text) = w.get_mut(id) {
                    text.recount.set(true);
                }
            })
            .await;
        });
    }

    fn count(&self) -> Counted {
        let (doc, selection) = (self.state.doc(), self.state.selection());
        let own = |node: &Node| match node.kind() {
            Kind::Footnote => node.attrs().text("text").to_owned(),
            _ => " ".to_owned(),
        };
        let Count { words, chars } = count(&doc.text_between(0, doc.content().size(), "\n", &own));
        let selected = if selection.is_empty(doc) {
            0
        } else {
            count(&doc.text_between(selection.from(doc), selection.to(doc), "\n", &own)).words
        };
        Counted { words, chars, selected }
    }

    /// As it was a moment ago, while somebody writes.
    pub fn counted(&self) -> Counted {
        if self.recount.take() {
            self.counted.set(self.count());
        }
        self.counted.get()
    }

    pub fn headings(&self) -> Vec<Heading> {
        let blocks = self.state.doc().content().iter().enumerate().filter(|(_, node)| node.kind() == Kind::Heading);
        blocks
            .map(|(block, node)| Heading {
                text: node.all_text(),
                level: node.attrs().number("level").unwrap_or(1.0) as u32,
                block,
            })
            .collect()
    }

    pub fn comments(&self) -> Vec<Comment> {
        let mut all: Vec<Comment> = Vec::new();
        self.state.doc().descendants(&mut |node, _, _| {
            for mark in node.marks().iter().filter(|mark| mark.kind == MarkKind::Comment) {
                let id = mark.attrs.text("id");
                let words = node.text().unwrap_or_default();
                match all.iter_mut().find(|comment| comment.id == id) {
                    Some(known) => known.quote.push_str(words),
                    None => all.push(Comment {
                        id: id.into(),
                        text: mark.attrs.text("text").into(),
                        quote: words.into(),
                        at: mark.attrs.get("at").as_i64(),
                    }),
                }
            }
            true
        });
        all
    }

    /// Where a comment begins.
    pub(super) fn comment_at(&self, id: &str) -> Option<usize> {
        let mut found = None;
        self.state.doc().descendants(&mut |node, pos, _| {
            let its = |mark: &crate::model::Mark| mark.kind == MarkKind::Comment && mark.attrs.text("id") == id;
            if found.is_none() && node.marks().iter().any(its) {
                found = Some(pos);
            }
            found.is_none()
        });
        found
    }

    /// Puts the caret somewhere and shows it.
    pub fn go_to(&mut self, selection: Selection, tx: &mut Tx) {
        self.show_at(selection, tx);
        tx.focus_when_shown(self.key(), false);
    }

    /// Selects something without showing it.
    pub fn put(&mut self, selection: Selection) {
        let mut edit = self.state.edit();
        edit.stay().select(selection);
        self.state.apply(edit);
        self.side = Affinity::Downstream;
        self.goal = None;
    }

    /// Where a place of the document is in the window.
    pub fn where_is(&self, pos: usize) -> Option<[f32; 4]> {
        self.set_until(pos);
        let flow = self.flow.borrow();
        let rect = flow.caret(pos, Affinity::Downstream)?;
        Some([self.place.x + flow.frame()?.gutter + rect.x, self.place.y + rect.y, rect.w, rect.h])
    }

    /// How high the whole text is.
    pub fn height(&self) -> f32 {
        self.flow.borrow().height()
    }

    /// The names of the texts that are drawn, and how high the page thinks they are.
    pub fn planned(&self) -> Vec<(String, f32)> {
        self.flow.borrow().planned(self.drawn.get())
    }

    pub fn enter(&mut self, tx: &mut Tx) {
        let start = Selection::at_start(self.state.doc());
        self.go_to(start, tx);
    }

    pub fn go_to_block(&mut self, block: usize, tx: &mut Tx) {
        let doc = self.state.doc();
        let pos: usize = doc.content().iter().take(block).map(Node::size).sum();
        if pos <= doc.content().size() {
            let selection = Selection::near_at(doc, pos, true);
            self.go_to(selection, tx);
        }
    }

    /// Where a block begins.
    fn begin(&self, block: usize) -> usize {
        self.state.doc().content().iter().take(block).map(Node::size).sum()
    }

    /// Marks the block that is being read aloud.
    pub fn say(&mut self, block: Option<usize>) {
        self.said = block.map(|block| self.begin(block));
    }

    /// Shows the block that is being read aloud in the middle of the page.
    pub fn show_said(&self, tx: &mut Tx) {
        if self.said.is_some() {
            self.aims.set(self.said);
            tx.scroll_center(format!("{}/said", self.key()));
        }
    }

    /// The first block that can be seen now.
    pub fn first_in_sight(&self) -> usize {
        self.flow.borrow().first_below(self.sight().y - self.place.y)
    }

    /// Colours what is different in another version.
    pub fn tint(&mut self, toned: &[Toned]) {
        let place = |one: &Toned| {
            let from = self.begin(one.block);
            match &one.words {
                Some(words) => (from + 1 + words.start..from + 1 + words.end, false, one.tone),
                None => {
                    let size = self.state.doc().content().iter().nth(one.block).map_or(0, Node::size);
                    (from..from + size, true, one.tone)
                }
            }
        };
        self.tones = toned.iter().map(place).collect();
    }

    /// Opens the bar for finding, with some words to find. Without them it takes what is
    /// selected.
    pub fn find(&mut self, words: Option<&str>, tx: &mut Tx) {
        super::finding::open(self, words, tx);
    }

    pub fn go_to_comment(&mut self, id: &str, tx: &mut Tx) {
        if let Some(pos) = self.comment_at(id) {
            self.go_to(Selection::caret(pos), tx);
        }
    }
}

/// Sets the rest of a long text while its beginning is read already.
pub(super) fn set_rest(id: Id<Text>, w: &mut Window) {
    let Some(text) = w.get_mut(id) else { return };
    if text.setting_on || !text.flow.borrow().is_guessed() {
        return;
    }
    text.setting_on = true;
    tasks::spawn(async move {
        loop {
            let left = with(move |w, tx| {
                let text = w.get_mut(id)?;
                let seen = (-text.place.y).max(0.0);
                let grown = text.flow.borrow_mut().set_some(SOME, seen, &|note, width| text.embed_height(note, width));
                if grown.abs() > 0.1 && seen > 0.0 {
                    tx.scroll_by_f64(text.key(), None, Some(f64::from(grown)));
                }
                let more = text.flow.borrow().is_guessed();
                text.setting_on = more;
                more.then_some(())
            })
            .await;
            if left.is_none() {
                break;
            }
            tasks::sleep(std::time::Duration::from_millis(4)).await;
        }
    });
}

/// What a text has if nothing was chosen, for previews and tests.
pub fn plain_setting(look: Look) -> Setting {
    Setting {
        look,
        in_book: false,
        scene_break: "* * *".into(),
        language: None,
        readonly: false,
        typewriter: false,
        dim: false,
        spelling: false,
        print: Print::default(),
        placeholder: "Write, or type / to insert something".into(),
        followed: false,
        part: None,
    }
}

/// An empty text, as notes store it.
pub fn blank() -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph" }] })
}
