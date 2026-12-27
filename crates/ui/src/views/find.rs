//! Finds words in a note and everything inside it, and replaces them there.

use std::collections::{HashMap, HashSet};

use huangnotes_base::fonts::{NORMAL, STRONG, T3, T6, numeral, ui};
use huangnotes_base::tasks::{Timer, ms};
use huangnotes_base::types::{FindResult, Hit};
use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::{Solid, button, heading, labelled, off, quiet};
use huangnotes_base::words::{number, plural};
use huangnotes_base::{Id, Window, api, attempt, with};
use rune::{El, Span, TextEdit, Tx, col, rich, row, text};
use serde_json::json;

use crate::rowmenu;
use crate::state::session::{self, Session};
use crate::state::workspace::{Open, Where, open};
use crate::views::parts::{checkbox, field, middle, scroller, title_link};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Query {
    text: String,
    case: bool,
    word: bool,
}

impl Query {
    fn write(&self) -> serde_json::Value {
        json!({ "text": self.text, "case": self.case, "word": self.word })
    }
}

pub struct FindPage {
    id: String,
    text: TextEdit,
    with: TextEdit,
    case: bool,
    word: bool,
    found: Option<Vec<FindResult>>,
    /// Hits to leave alone, by note and number.
    left: HashSet<(String, usize)>,
    asked: Option<Query>,
    later: Timer,
}

fn matches(n: usize) -> String {
    if n == 1 { "1 match".into() } else { format!("{} matches", number(n as u64)) }
}

impl FindPage {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            text: TextEdit::new(""),
            with: TextEdit::new(""),
            case: true,
            word: true,
            found: None,
            left: HashSet::new(),
            asked: None,
            later: Timer::default(),
        }
    }

    fn query(&self) -> Query {
        Query { text: self.text.text.clone(), case: self.case, word: self.word }
    }

    fn count(&self) -> usize {
        self.found.iter().flatten().map(|result| result.hits.len()).sum()
    }

    fn chosen(&self) -> usize {
        self.count() - self.left.len()
    }
}

pub fn follow(w: &mut Window, id: Id<FindPage>, tx: &mut Tx) {
    let Some(page) = w.get_mut(id) else { return };
    if page.asked.is_none() {
        tx.focus_when_shown("find-text", false);
    }
    let query = page.query();
    if page.asked.as_ref() == Some(&query) {
        return;
    }
    page.asked = Some(query.clone());
    if query.text.is_empty() {
        page.later.stop();
        page.found = None;
        page.left.clear();
    } else {
        page.later.set(ms(180), async move {
            if let Err(error) = search(id, query).await {
                with(move |w, _| w.fail(&error)).await;
            }
        });
    }
}

async fn search(id: Id<FindPage>, query: Query) -> api::Result<()> {
    let Some(note) = with(move |w, _| Some(w.get(id)?.id.clone())).await else { return Ok(()) };
    session::flush_all().await;
    let found: Vec<FindResult> = api::call("book.find", json!({ "id": note, "query": query.write() })).await?;
    with(move |w, _| {
        // A slow answer must not replace a newer one.
        if let Some(page) = w.get_mut(id).filter(|page| page.asked == Some(query)) {
            page.left.clear();
            page.found = Some(found);
        }
    })
    .await;
    Ok(())
}

fn replace(w: &mut Window, id: Id<FindPage>) {
    let Some(page) = w.get(id).filter(|page| page.chosen() > 0) else { return };
    let (query, with_, chosen) = (page.query(), page.with.text.clone(), page.chosen());
    let found = page.found.iter().flatten();
    let notes: HashMap<String, Vec<usize>> = found
        .map(|result| {
            let left = |at: &usize| page.left.contains(&(result.id.clone(), *at));
            (result.id.clone(), (0..result.hits.len()).filter(left).collect())
        })
        .collect();
    let text = format!(
        "“{}” becomes “{with_}” in {}. The present version of each is kept in its history.",
        query.text,
        plural(notes.len() as u64, "note")
    );
    attempt(async move {
        if !Question::new(format!("Replace {}?", matches(chosen)), "Replace").text(text).confirm().await {
            return Ok(());
        }
        let args = json!({ "notes": notes, "query": query.write(), "with": with_ });
        let done: usize = api::call("book.replace", args).await?;
        with(move |w, _| w.toast(format!("Replaced {}.", matches(done)))).await;
        search(id, query).await
    });
}

fn hit(w: &Window, page: &FindPage, id: Id<FindPage>, note: &FindResult, at: usize, hit: &Hit) -> El {
    let t = &w.theme;
    let key = (note.id.clone(), at);
    let left = page.left.contains(&key);
    let replaced = !left && !page.with.text.is_empty();
    let mut words = hit.before.clone();
    let mut spans = Vec::new();
    let from = words.len();
    words.push_str(&hit.text);
    let ground = if replaced { t.bad_tint } else { t.marks[0] };
    spans.push(Span { bg: Some(ground), color: Some(t.ink), ..Span::new(from, words.len()) });
    let gone = (from, words.len(), Some(t.ink));
    if replaced {
        words.push('\u{2009}');
        let from = words.len();
        words.push_str(&page.with.text);
        spans.push(Span { bg: Some(t.good_tint), color: Some(t.ink), ..Span::new(from, words.len()) });
    }
    words.push_str(&hit.after);
    let label = format!("{}{}{}", hit.before, hit.text, hit.after);
    let line = rich(words, spans).font(ui(T3, NORMAL)).color(t.ink_2).wrap().grow(1.0).shrink().a11y_hidden();
    let line = if replaced { line.strikes([gone]) } else { line };
    let turn = move |w: &mut Window, _: &mut Tx| {
        let Some(page) = w.get_mut(id) else { return };
        if !page.left.remove(&key) {
            page.left.insert(key.clone());
        }
    };
    row()
        .w_full()
        .py(4.0)
        .gap(9.0)
        .items_start()
        .opacity(if left { 0.6 } else { 1.0 })
        .on_press(turn.clone())
        .child(checkbox(t, &label, !left).key(format!("hit-{}-{at}", note.id)).mt(3.0).on_press(turn))
        .child(line)
}

fn note(w: &Window, page: &FindPage, id: Id<FindPage>, result: &FindResult) -> El {
    let t = &w.theme;
    let title = rowmenu::name(&result.title, false);
    let all = (0..result.hits.len()).all(|at| !page.left.contains(&(result.id.clone(), at)));
    let (of, count) = (result.id.clone(), result.hits.len());
    let box_ = checkbox(t, &format!("All in {title}"), all).key(format!("all-in-{}", result.id));
    let box_ = box_.on_press(move |w: &mut Window| {
        let Some(page) = w.get_mut(id) else { return };
        for at in 0..count {
            let key = (of.clone(), at);
            if all {
                page.left.insert(key)
            } else {
                page.left.remove(&key)
            };
        }
    });
    let (opens, words) = (result.id.clone(), page.text.text.clone());
    let name = title_link(title, ui(T3, STRONG), t.ink)
        .key(format!("found-in-{}", result.id))
        .on_press(move |w: &mut Window| open(w, &opens, Open::at(Where::Beside).jump(Some(words.clone()))));
    let count = text(number(result.hits.len() as u64)).font(numeral(T3, STRONG)).color(t.ink_3);
    let head = row().gap(9.0).items_center().child(box_).child(name).child(count);
    let hits = result.hits.iter().enumerate().map(|(at, one)| hit(w, page, id, result, at, one));
    let hits = col().w_full().pt(4.0).children(hits);
    col().key(format!("result-{}", result.id)).w_full().pt(20.0).child(head).child(hits)
}

pub fn view(w: &Window, id: Id<FindPage>, session: Option<Id<Session>>) -> El {
    let t = &w.theme;
    let Some(page) = w.get(id) else { return col() };
    let title = session.and_then(|id| w.get(id)).map(|session| &session.title).filter(|title| !title.is_empty());
    let title = title.map_or("Find and replace".into(), |title| format!("Find and replace in {title}"));
    let line = |key: &'static str, edit: &TextEdit, of: fn(&mut FindPage) -> &mut TextEdit| {
        field(t, edit, "")
            .key(key)
            .spellcheck(false)
            .on_edit_opt(move |w: &mut Window| Some(of(w.get_mut(id)?)))
            .on_submit(move |w: &mut Window, _: &mut Tx| replace(w, id))
    };
    let find = line("find-text", &page.text, |page| &mut page.text).label("Find");
    let with = line("find-with", &page.with, |page| &mut page.with).label("Replace with");
    let half = |control: El| control.grow(1.0).shrink().flex_basis(0.0);
    let choice = |key: &'static str, label: &'static str, on: bool, of: fn(&mut FindPage) -> &mut bool| {
        let turn = move |w: &mut Window, _: &mut Tx| {
            if let Some(page) = w.get_mut(id) {
                *of(page) = !on;
            }
        };
        let words = text(label).font(ui(T3, NORMAL)).color(t.ink).a11y_hidden();
        let line = row().gap(8.0).items_center().on_press(turn).focusable(false);
        half(row().child(line.child(checkbox(t, label, on).key(key).on_press(turn)).child(words)))
    };
    let chosen = page.chosen();
    let label = if chosen > 0 { format!("Replace {}", number(chosen as u64)) } else { "Replace".into() };
    let go = off(button(t, Solid, &label), chosen == 0).key("replace");
    let form = col()
        .w_full()
        .pt(20.0)
        .pb(22.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(half(labelled(t, "Find", find, None, None)))
                .child(half(labelled(t, "Replace with", with, None, None))),
        )
        .child(
            row()
                .w_full()
                .gap(16.0)
                .child(choice("match-capitals", "Match capitals", page.case, |page| &mut page.case))
                .child(choice("whole-words", "Whole words", page.word, |page| &mut page.word)),
        )
        .child(row().child(go.on_press(move |w: &mut Window| replace(w, id))));
    let found = page.found.as_ref().map(|found| {
        let words = match page.count() {
            0 => "No matches.".into(),
            count => format!("{} in {}", matches(count), plural(found.len() as u64, "note")),
        };
        quiet(t, &words).key("found").role("status").font(ui(T3, NORMAL))
    });
    let results = page.found.iter().flatten().map(|result| note(w, page, id, result));
    let content = col()
        .w_full()
        .px(32.0)
        .pt(32.0)
        .pb(80.0)
        .child(heading(t, &title, T6))
        .child(form)
        .children(found)
        .children(results);
    scroller(&w.theme, format!("find-{}", id.number()), middle(820.0, content))
}
