//! The lists that open while writing: `/` inserts something, `@` links a note.

use huangnotes_base::fonts::{NORMAL, T1, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::types::{Found, Kind as NoteKind};
use huangnotes_base::ui::bars::within;
use huangnotes_base::ui::{R2, floating, pointed};
use huangnotes_base::{Id, Window, api, tasks, with};
use rune::text::Affinity;
use rune::{Align, Color, Key, KeyEvent, Side, Tx, col, row, text};
use serde_json::{Value, json};

use super::act::on;
use super::bars::Bar;
use super::block::Rect;
use super::flow::Flow;
use super::text::Text;
use super::{margin, paste};
use crate::change::Change;
use crate::commands::*;
use crate::edit::Edit;
use crate::host::{Place, host};
use crate::model::{Fragment, Kind, Mark, MarkKind, Marks, Node};
use crate::table;

/// Prose may hold an @ as well. Once it reads like a sentence the list gives up.
const LONGEST: usize = 48;
const MOST_WORDS: usize = 6;

pub(super) struct List {
    sign: char,
    from: usize,
    to: usize,
    query: String,
    options: Vec<Choice>,
    at: usize,
    /// The answer to what was asked last isn't there yet.
    waiting: bool,
}

#[derive(Clone)]
struct Choice {
    label: String,
    /// Where a note is, or what is inserted.
    detail: Option<String>,
    icon: String,
    what: What,
}

#[derive(Clone)]
enum What {
    Edit(fn(&mut Edit) -> bool),
    Media,
    Footnote,
    /// Makes a note inside this one and shows it.
    Embed(NoteKind, &'static str),
    Link(String),
    NewNote,
}

const INSIDE: &str = "A new note inside this one";

/// What can be inserted, with other words for it.
fn insertions(in_book: bool) -> Vec<(Choice, &'static str)> {
    let choice = |label: &str, icon: &str, what: What, detail: Option<&str>| Choice {
        label: label.into(),
        detail: detail.map(Into::into),
        icon: icon.into(),
        what,
    };
    let edit = |label: &str, icon: &str, words: &'static str, run: fn(&mut Edit) -> bool| {
        (choice(label, icon, What::Edit(run), None), words)
    };
    let mut all = Vec::new();
    if in_book {
        // In a chapter it is what is inserted most.
        all.push(edit("Scene break", "asterisk", "divider line rule", insert_rule));
    }
    let media = choice("Picture, video or sound", "image", What::Media, None);
    all.push((media, "photo image gif animation audio illustration file"));
    all.push(edit("Large heading", "text-h-one", "title", |e| set_kind(e, Kind::Heading, &json!({ "level": 1 }))));
    all.push(edit("Medium heading", "text-h-two", "title", |e| set_kind(e, Kind::Heading, &json!({ "level": 2 }))));
    all.push(edit("Small heading", "text-h-three", "title", |e| set_kind(e, Kind::Heading, &json!({ "level": 3 }))));
    all.push(edit("Quotation", "quotes", "blockquote letter epigraph", |e| wrap_in(e, Kind::Blockquote)));
    all.push((choice("Footnote", "text-superscript", What::Footnote, None), "note reference"));
    all.push(edit("List", "list-bullets", "bulleted points", |e| toggle_list(e, Kind::BulletList)));
    all.push(edit("Numbered list", "list-numbers", "ordered", |e| toggle_list(e, Kind::OrderedList)));
    all.push(edit("To-do list", "check-square", "task checkbox", |e| toggle_list(e, Kind::TaskList)));
    all.push(edit("Table", "table", "grid rows columns", |e| table::insert_table(e, 3, 3, true)));
    all.push(edit("Code block", "code-block", "program snippet", |e| set_kind(e, Kind::CodeBlock, &Value::Null)));
    if !in_book {
        all.push(edit("Line across", "minus", "divider horizontal rule", insert_rule));
    }
    for (label, icon, kind, title, words) in [
        ("Spreadsheet", "table", NoteKind::Sheet, "Sheet", "calculate formula cells"),
        ("Mind map", "tree-structure", NoteKind::Mindmap, "Mind map", "ideas branches"),
        ("Sketch or diagram", "scribble-loop", NoteKind::Sketch, "Sketch", "draw drawing diagram whiteboard"),
    ] {
        all.push((choice(label, icon, What::Embed(kind, title), Some(INSIDE)), words));
    }
    all
}

/// Where a list would open: behind a sign with a space, or for notes also a bracket or
/// quote, before it.
fn wanted(part: &Text) -> Option<(char, usize, usize, String)> {
    let doc = part.state.doc();
    let selection = part.state.selection();
    let cursor = selection.cursor().or_else(|| part.composing.map(|(_, to)| to))?;
    let at = doc.resolve(cursor);
    let kind = at.parent().kind();
    if !kind.is_textblock() || kind == Kind::CodeBlock {
        return None;
    }
    let before = at.node_before().filter(Node::is_text)?;
    let words = before.text().unwrap_or_default();
    let start = cursor - words.len();
    let fits = |found: usize, allowed: &str| words[..found].chars().next_back().is_none_or(|c| allowed.contains(c));
    // The later of the two counts.
    let slash = words.rfind('/').filter(|found| {
        let query = &words[found + 1..];
        kind != Kind::Figure && !query.contains(char::is_whitespace) && fits(*found, " \n")
    });
    let link = words
        .match_indices('@')
        .filter(|(found, _)| fits(*found, " \n\u{a0}(“‘\"'—"))
        .map(|(found, _)| found)
        .next_back();
    let (sign, found) = match (slash, link) {
        (Some(slash), Some(link)) if link > slash => ('@', link),
        (Some(slash), _) => ('/', slash),
        (None, Some(link)) => ('@', link),
        (None, None) => return None,
    };
    Some((sign, start + found, cursor, words[found + 1..].to_owned()))
}

/// Another device has changed the text while a list is open.
pub(super) fn moved(part: &mut Text, change: &Change) {
    part.dismissed = part.dismissed.map(|pos| change.moved(pos, true, 0));
    let Some(list) = &mut part.list else { return };
    (list.from, list.to) = (change.moved(list.from, true, 0), change.moved(list.to, true, 0));
    let words = part.state.doc().text_between(list.from, list.to, "", &|_| String::new());
    if words.strip_prefix(list.sign) != Some(&list.query) {
        part.list = None;
    }
}

/// Opens, changes or closes the list after something was written.
pub(super) fn follow(part: &mut Text, id: Id<Text>) {
    let wanted = wanted(part).filter(|_| part.focused && !part.is_readonly());
    let Some((sign, from, to, query)) = wanted else {
        part.list = None;
        part.dismissed = None;
        return;
    };
    if part.dismissed == Some(from) {
        return;
    }
    part.dismissed = None;
    let known = part.list.take().filter(|list| list.sign == sign && list.from == from);
    if known.as_ref().is_some_and(|list| list.query == query && list.to == to) {
        part.list = known;
        return;
    }
    let mut list = List { sign, from, to, query, options: Vec::new(), at: 0, waiting: false };
    if sign == '/' {
        let query = list.query.to_lowercase();
        let fits = |choice: &Choice, words: &str| {
            choice.label.to_lowercase().contains(&query) || words.split(' ').any(|word| word.starts_with(&query))
        };
        let all = insertions(part.setting.in_book).into_iter();
        list.options = all.filter(|(choice, words)| fits(choice, words)).map(|(choice, _)| choice).collect();
        part.list = Some(list);
        return;
    }
    if list.query.chars().count() > LONGEST || list.query.split(' ').count() > MOST_WORDS {
        return;
    }
    list.waiting = true;
    // Until the new ones are there, the old ones stay.
    list.options = known.map(|list| list.options).unwrap_or_default();
    let (query, own) = (list.query.clone(), part.note.clone());
    part.list = Some(list);
    tasks::spawn(async move {
        let found: Vec<Found> =
            api::call("search.titles", json!({ "query": query, "limit": 9 })).await.unwrap_or_default();
        with(move |w, _| {
            let options = notes(w, &found, &query, &own);
            if let Some(list) =
                w.get_mut(id).and_then(|part| part.list.as_mut()).filter(|list| list.sign == '@' && list.query == query)
            {
                (list.options, list.at, list.waiting) = (options, 0, false);
            }
        })
        .await;
    });
}

fn notes(w: &Window, found: &[Found], query: &str, own: &str) -> Vec<Choice> {
    let icon = host(w).icon;
    let path = |note: &Found| {
        let names: Vec<&str> =
            note.path.iter().map(|at| if at.title.is_empty() { "Protected note" } else { &at.title[..] }).collect();
        names.join(" / ")
    };
    let shown = found.iter().filter(|note| note.id != own && !note.title.is_empty());
    let mut all: Vec<Choice> = shown
        .map(|note| Choice {
            label: note.title.clone(),
            detail: Some(path(note)),
            icon: icon(note),
            what: What::Link(note.id.clone()),
        })
        .collect();
    let name = query.trim();
    if name.chars().count() > 1 && !found.iter().any(|note| note.title.to_lowercase() == name.to_lowercase()) {
        all.push(Choice {
            label: format!("New note “{name}”"),
            detail: Some("Kept out of the manuscript".into()),
            icon: "plus".into(),
            what: What::NewNote,
        });
    }
    all
}

/// Keys that belong to the list while it is open.
pub(super) fn on_key(part: &mut Text, id: Id<Text>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(list) = part.list.as_mut() else { return false };
    if event.key == Key::Escape {
        part.dismissed = Some(list.from);
        part.list = None;
        return true;
    }
    let count = list.options.len();
    if count == 0 || event.mods.cmd || event.mods.ctrl || event.mods.alt {
        return false;
    }
    match event.key {
        Key::Down => list.at = (list.at + 1) % count,
        Key::Up => list.at = (list.at + count - 1) % count,
        Key::Enter | Key::Tab => {
            let at = list.at;
            choose(part, id, w, at, tx);
            return true;
        }
        _ => return false,
    }
    tx.scroll_into_view(format!("{}-choice-{}", part.key(), part.list.as_ref().map_or(0, |list| list.at)));
    true
}

fn link_to(note: &str, title: &str) -> Vec<Node> {
    let link = Mark::with(MarkKind::Link, &json!({ "href": format!("note:{note}") }));
    vec![Node::text_with(title.into(), Marks::default().add(&link))]
}

fn choose(part: &mut Text, id: Id<Text>, w: &mut Window, at: usize, tx: &mut Tx) {
    let Some(list) = part.list.take() else { return };
    let Some(choice) = list.options.get(at).cloned() else { return };
    let (from, to) = (list.from, list.to);
    tx.focus(part.key(), false);
    let without = |e: &mut Edit| {
        e.begin().delete(from, to);
        e.caret_or_near(from);
    };
    let write_link = |part: &mut Text, tx: &mut Tx, note: &str, title: &str| {
        part.run(id, tx, |e| {
            e.begin().insert_nodes(from, to, link_to(note, title));
            unset_mark(e, MarkKind::Link, false);
            true
        });
    };
    match choice.what {
        What::Edit(run) => {
            part.run(id, tx, |e| {
                without(e);
                run(e);
                true
            });
        }
        What::Footnote => {
            part.run(id, tx, |e| {
                without(e);
                true
            });
            margin::add_footnote(part, id, tx);
        }
        What::Media => {
            part.run(id, tx, |e| {
                without(e);
                true
            });
            let choose = host(w).choose;
            tasks::spawn(async move {
                let files = choose(true).await;
                if !files.is_empty() {
                    paste::put(id, files, None).await;
                }
                with(move |w, tx| super::bars::back(id, w, tx)).await;
            });
        }
        What::Embed(kind, title) => {
            part.run(id, tx, |e| {
                without(e);
                true
            });
            let (create, own) = (host(w).create, part.note.clone());
            tasks::spawn(async move {
                let Some(note) = create(&own, Place::Inside, kind, title).await else { return };
                with(move |w, tx| {
                    on(id, w, |part, _| {
                        let node = Node::with(Kind::NoteEmbed, &json!({ "note": note }), Fragment::default());
                        part.run(id, tx, |e| {
                            e.begin().insert_here(vec![node]);
                            true
                        });
                    });
                })
                .await;
            });
        }
        What::Link(note) => write_link(part, tx, &note, &choice.label),
        What::NewNote => {
            let name = list.query.trim().to_owned();
            let (create, own) = (host(w).create, part.note.clone());
            tasks::spawn(async move {
                let Some(note) = create(&own, Place::Shelf, NoteKind::Text, &name).await else { return };
                with(move |w, tx| {
                    on(id, w, |part, _| {
                        // Meanwhile something else may have been written.
                        let size = part.state.doc().content().size();
                        let still = to <= size
                            && part
                                .state
                                .doc()
                                .text_between(from, to, "", &|_| String::new())
                                .trim_start_matches('@')
                                .trim()
                                == name;
                        part.run(id, tx, |e| {
                            if still {
                                e.begin().insert_nodes(from, to, link_to(&note, &name));
                            } else {
                                e.begin().insert_here(link_to(&note, &name));
                            }
                            unset_mark(e, MarkKind::Link, false);
                            true
                        });
                    });
                })
                .await;
            });
        }
    }
}

pub(super) fn bar(id: Id<Text>, part: &Text, flow: &Flow, t: &Theme) -> Option<Bar> {
    let list = part.list.as_ref()?;
    if list.options.is_empty() && (list.sign == '/' || list.waiting) {
        return None;
    }
    let at = flow.caret(list.from, Affinity::Downstream)?;
    let mut all = col().w_full().padding(4.0);
    if list.options.is_empty() {
        all = all.child(text("No note with that title").font(ui(T3, NORMAL)).color(t.ink_3).px(10.0).py(8.0));
    }
    for (i, choice) in list.options.iter().enumerate() {
        let chosen = i == list.at;
        let mut line = row()
            .key(format!("{}-choice-{i}", part.key()))
            .role("option")
            .label(choice.label.clone())
            .w_full()
            .min_h(33.0)
            .px(9.0)
            .py(4.0)
            .gap(9.0)
            .items_center()
            .radius(R2)
            .fill(if chosen { t.tint } else { Color::TRANSPARENT })
            .preserve_focus_on_press(true)
            .child(glyph(&choice.icon, 18.0, t.ink_2))
            .child(text(choice.label.clone()).font(ui(T3, NORMAL)).color(t.ink).truncate().max_w(210.0).a11y_hidden());
        if let Some(detail) = &choice.detail {
            let detail = text(detail.clone()).font(ui(T1, NORMAL)).color(t.ink_3).truncate().align(Align::End);
            line = line.child(detail.grow(1.0).shrink());
        }
        let line = pointed(line, chosen, move |w: &mut Window, _: &mut Tx| {
            if let Some(list) = w.get_mut(id).and_then(|part| part.list.as_mut()) {
                list.at = i;
            }
        });
        all = all.child(line.on_press(move |w: &mut Window, tx: &mut Tx| {
            on(id, w, |part, w| choose(part, id, w, i, tx));
        }));
    }
    let place = col().role("listbox").label("Suggestions").w(330.0).max_h(312.0);
    let sheet = within(t, &format!("{}-choices", part.key()), place, all);
    let at = Rect::new(at.x, at.y, 1.0, at.h);
    Some(Bar { name: "list", at, side: Side::Bottom, align: Align::Start, gap: 6.0, content: floating(t, sheet) })
}
