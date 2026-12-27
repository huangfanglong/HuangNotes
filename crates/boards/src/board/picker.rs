//! A field with a list of things to choose from, at a place on a board.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};

use huangnotes_base::api::{self, Result};
use huangnotes_base::fonts::{NORMAL, T1, T2, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::{self, ms};
use huangnotes_base::theme::Theme;
use huangnotes_base::types::Found;
use huangnotes_base::ui::bars::beside;
use huangnotes_base::ui::{R2, field, floating, pointed};
use huangnotes_base::{Id, Window, with};
use rune::{Align, Color, El, Key, KeyEvent, ScrollSpec, Side, TextEdit, Tx, col, row, text};
use serde_json::json;

use super::bars::aside;
use super::names::{found_icon, name_of};
use super::part::{Board, act};
use super::space::Point;

/// A line in a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub icon: String,
    /// Chosen before, so choosing it again does nothing new.
    pub taken: bool,
}

pub type Finding = Pin<Box<dyn Future<Output = Result<Vec<Choice>>>>>;

/// Notes by title, or the last edited ones while nothing is typed.
pub async fn find_notes(query: String) -> Result<Vec<Choice>> {
    let found: Vec<Found> = api::call("search.titles", json!({ "query": query, "limit": 40 })).await?;
    let choice = |note: Found| {
        let above = |title: &str| if title.is_empty() { name_of("", true).to_owned() } else { title.to_owned() };
        Choice {
            detail: note.path.iter().map(|one| above(&one.title)).collect::<Vec<_>>().join(" / "),
            icon: found_icon(&note).into(),
            id: note.id,
            title: note.title,
            taken: false,
        }
    };
    Ok(found.into_iter().filter(|note| !note.title.is_empty()).map(choice).collect())
}

/// Where a list opens. It stays on its side, however long it gets while somebody types.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    /// Below a place of the app's window, or above another one where there is no room.
    Below(Point, Option<f64>),
    /// Above the button with this key.
    Above(String),
}

pub struct Picker {
    pub at: Anchor,
    pub label: String,
    /// A line above the field.
    pub heading: Option<String>,
    /// What it says when nothing was found.
    pub empty: String,
    /// Stays open for the next one.
    pub stay: bool,
    pub text: TextEdit,
    choices: Vec<Choice>,
    chosen: usize,
    message: String,
    /// The list still belongs to the text from before.
    late: bool,
    /// Enter came first. It means the text as it is, so it waits for the list.
    hurried: bool,
    /// The question it waits for. No other list ever has the same.
    turn: u64,
}

impl Picker {
    pub fn new(at: Anchor, label: impl Into<String>, empty: impl Into<String>) -> Self {
        Self {
            at,
            label: label.into(),
            heading: None,
            empty: empty.into(),
            stay: false,
            text: TextEdit::default(),
            choices: Vec::new(),
            chosen: 0,
            message: String::new(),
            late: true,
            hurried: false,
            turn: 0,
        }
    }

    pub fn heading(self, heading: String) -> Self {
        Self { heading: Some(heading), ..self }
    }

    pub fn stays(self) -> Self {
        Self { stay: true, ..self }
    }

    /// What the field begins with.
    pub fn value(mut self, value: &str) -> Self {
        self.text = TextEdit::new(value);
        self.text.set_selection(0, value.len());
        self
    }
}

/// A board on which such a list can be open.
pub trait Picks: Board {
    fn picker(&mut self) -> &mut Option<Picker>;

    /// Looks for what fits the text.
    fn find(&self, query: String) -> Finding;

    fn pick(&mut self, choice: &Choice, w: &mut Window, tx: &mut Tx);

    /// Gets what was typed when the writer goes on elsewhere without choosing.
    fn leave(&mut self, _text: &str, _w: &mut Window, _tx: &mut Tx) {}
}

const WIDTH: f32 = 330.0;
const HEIGHT: f32 = 372.0;
const FIELD: &str = "picker-field";
const LIST: &str = "picker-list";

fn choice_key(at: usize) -> String {
    format!("choice-{at}")
}

/// Opens a list on a board.
pub fn open<T: Picks>(part: &mut T, id: Id<T>, picker: Picker, tx: &mut Tx) {
    *part.picker() = Some(picker);
    tx.focus_when_shown(FIELD, false);
    search(part, id);
}

/// Looks for the text in the field, a moment after the last letter.
fn search<T: Picks>(part: &mut T, id: Id<T>) {
    static TURNS: AtomicU64 = AtomicU64::new(1);
    let Some(picker) = part.picker() else { return };
    let (turn, query) = (TURNS.fetch_add(1, Ordering::Relaxed), picker.text.text.trim().to_owned());
    (picker.turn, picker.late, picker.hurried) = (turn, true, false);
    tasks::spawn(async move {
        if !query.is_empty() {
            tasks::sleep(ms(80)).await;
        }
        let current = move |w: &mut Window| {
            let part = w.get_mut(id)?;
            part.picker().as_ref().is_some_and(|picker| picker.turn == turn).then_some(())?;
            Some(part.find(query))
        };
        let Some(finding) = with(move |w, _| current(w)).await else { return };
        let answer = finding.await;
        with(move |w, tx| take(id, w, turn, answer, tx)).await;
    });
}

fn take<T: Picks>(id: Id<T>, w: &mut Window, turn: u64, answer: Result<Vec<Choice>>, tx: &mut Tx) {
    let picker = w.get_mut(id).and_then(|part| part.picker().as_mut()).filter(|picker| picker.turn == turn);
    let Some(picker) = picker else { return };
    (picker.choices, picker.message) = match answer {
        Ok(choices) => (choices, picker.empty.clone()),
        Err(error) => (Vec::new(), error.message),
    };
    (picker.chosen, picker.late) = (0, false);
    if picker.hurried {
        pick(id, w, 0, tx);
    }
}

fn pick<T: Picks>(id: Id<T>, w: &mut Window, at: usize, tx: &mut Tx) {
    let Some(picker) = w.get_mut(id).and_then(|part| part.picker().as_mut()) else { return };
    let Some(choice) = picker.choices.get(at).filter(|choice| !choice.taken).cloned() else { return };
    let stay = picker.stay;
    if stay {
        picker.text.replace_text("");
    }
    act(id, w, tx, |part, w, tx| {
        if !stay {
            *part.picker() = None;
        }
        part.pick(&choice, w, tx);
        if stay {
            search(part, id);
        }
    });
}

fn on_key<T: Picks>(id: Id<T>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(picker) = w.get_mut(id).and_then(|part| part.picker().as_mut()) else { return false };
    let count = picker.choices.len();
    match event.key {
        Key::Down if count > 0 => picker.chosen = (picker.chosen + 1) % count,
        Key::Up if count > 0 => picker.chosen = (picker.chosen + count - 1) % count,
        Key::Enter if picker.late => picker.hurried = true,
        Key::Enter => {
            let at = picker.chosen;
            pick(id, w, at, tx);
            return true;
        }
        Key::Escape => {
            act(id, w, tx, |part, _, _| *part.picker() = None);
            return true;
        }
        _ => return false,
    }
    tx.scroll_into_view(choice_key(picker.chosen));
    true
}

/// `size` is that of the app's window.
pub fn view<T: Picks>(id: Id<T>, picker: &Picker, t: &Theme, size: (f32, f32)) -> El {
    let label = &picker.label;
    // It has the keyboard as long as the list is open.
    let line = field(t, &picker.text, label).border(1.0, t.accent).outline(1.0, 0.0, t.accent);
    let line = line.key(FIELD).role("combobox").label(label.clone()).expanded(true).controls(LIST);
    let line = if picker.choices.is_empty() { line } else { line.active_descendant(choice_key(picker.chosen)) };
    let line = line
        .on_edit_opt(move |w: &mut Window| w.get_mut(id)?.picker().as_mut().map(|picker| &mut picker.text))
        .on_input_change(move |w: &mut Window, _: &mut Tx| {
            if let Some(part) = w.get_mut(id) {
                search(part, id);
            }
        })
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, w, event, tx));
    let note = |words: &str, size: f32| text(words.to_owned()).font(ui(size, NORMAL)).color(t.ink_3).wrap();
    let mut list = col().w_full();
    if picker.choices.is_empty() && !picker.message.is_empty() {
        list = list.child(note(&picker.message, T3).px(10.0).py(8.0));
    }
    let lines = picker.choices.iter().enumerate().map(|(at, choice)| one(id, t, choice, at, at == picker.chosen));
    let list = col()
        .key(LIST)
        .role("listbox")
        .label(label.clone())
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(list.children(lines));
    let list = beside(t, LIST, col().w_full().max_h(322.0), list);
    let base = floating(t, col().key("picker").role("dialog").label(label.clone()).w(WIDTH).max_w(size.0 - 16.0));
    let sheet = base
        .padding(4.0)
        .preserve_focus_on_press(true)
        .children(picker.heading.as_ref().map(|words| note(words, T2).px(10.0).pt(5.0).pb(7.0)))
        .child(line)
        .child(list.mt(4.0));
    let sheet = sheet.modal_tx(true, move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |part, w, tx| {
            let text = part.picker().take().map(|picker| picker.text.text.trim().to_owned());
            part.leave(&text.unwrap_or_default(), w, tx);
        });
    });
    let (at, above) = match &picker.at {
        Anchor::Above(key) => return sheet.anchored(key.clone(), Side::Top, Align::Start, 8.0),
        Anchor::Below(at, above) => (*at, *above),
    };
    let left = (at.x as f32).min(size.0 - WIDTH - 8.0).max(8.0);
    let (top, side) = match above {
        Some(above) if at.y as f32 + HEIGHT >= size.1 - 8.0 => (above as f32, Side::Top),
        _ => ((at.y as f32).min(size.1 - HEIGHT - 8.0).max(8.0), Side::Bottom),
    };
    sheet.anchored_rect([left, top, 0.0, 0.0], side, Align::Start, 0.0).anchored_flip(false)
}

fn one<T: Picks>(id: Id<T>, t: &Theme, choice: &Choice, at: usize, chosen: bool) -> El {
    let icon = if choice.taken { "check" } else { &choice.icon };
    let ink = if choice.taken { t.ink_3 } else { t.ink };
    let words =
        |words: &str, size: f32, ink: Color| text(words.to_owned()).font(ui(size, NORMAL)).color(ink).truncate();
    let mut line = row().key(choice_key(at)).role("option").label(choice.title.clone()).a11y_selected(chosen);
    line = line.w_full().min_h(33.0).px(9.0).py(4.0).gap(9.0).items_center().radius(R2);
    line = line.fill(if chosen { t.tint } else { Color::TRANSPARENT }).aria_disabled(choice.taken);
    line = line.child(glyph(icon, 18.0, t.ink_2));
    line = line.child(words(&choice.title, T3, ink).max_w(210.0).a11y_hidden());
    if !choice.detail.is_empty() {
        line = line.child(words(&choice.detail, T1, t.ink_3).grow(1.0).align(Align::End));
    }
    let line = pointed(aside(line), chosen, move |w: &mut Window, _: &mut Tx| {
        if let Some(picker) = w.get_mut(id).and_then(|part| part.picker().as_mut()) {
            picker.chosen = at;
        }
    });
    line.on_press(move |w: &mut Window, tx: &mut Tx| pick(id, w, at, tx))
}
