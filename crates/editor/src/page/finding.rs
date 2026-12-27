//! The bar for finding and replacing in the open text.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, numeral, ui};
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{On, Plain, R2, button, field, floating, icon_button, off, with_keys};
use huangnotes_base::words::number;
use huangnotes_base::{Id, Window};
use rune::{Align, Color, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};

use super::act::on;
use super::text::Text;
use crate::find::{Query, find, replace_all};
use crate::select::Selection;

pub(super) struct Finding {
    query: TextEdit,
    with: TextEdit,
    case: bool,
    word: bool,
    replacing: bool,
    pub hits: Vec<(usize, usize)>,
    pub at: usize,
}

impl Finding {
    fn wanted(&self) -> Query {
        Query { text: self.query.text.clone(), case: self.case, word: self.word }
    }
}

fn key(part: &Text) -> String {
    format!("{}-find", part.key())
}

/// Opens the bar with some words to find, or with those that are selected.
pub(super) fn open(part: &mut Text, words: Option<&str>, tx: &mut Tx) {
    let doc = part.state.doc();
    let selection = part.state.selection();
    let (from, to) = (selection.from(doc), selection.to(doc));
    let picked = if words.is_none() && to - from < 240 {
        doc.text_between(from, to, "", &|_| String::new())
    } else {
        String::new()
    };
    let words = words.map(str::to_owned).unwrap_or(picked);
    let mut finding = part.finding.take().unwrap_or_else(|| Finding {
        query: TextEdit::new(""),
        with: TextEdit::new(""),
        case: false,
        word: false,
        replacing: false,
        hits: Vec::new(),
        at: 0,
    });
    if !words.is_empty() {
        finding.query = TextEdit::new(&words);
    }
    let long = finding.query.text.len();
    finding.query.set_selection(0, long);
    part.finding = Some(finding);
    tx.focus_when_shown(key(part), false);
    search(part, tx);
}

/// Starts at the hit nearest below the caret.
fn search(part: &mut Text, tx: &mut Tx) {
    let Some(finding) = &mut part.finding else { return };
    let from = part.state.selection().from(part.state.doc());
    finding.hits = find(part.state.doc(), &finding.wanted());
    finding.at = finding.hits.iter().position(|hit| hit.0 >= from).unwrap_or(0);
    show(part, tx);
}

fn show(part: &mut Text, tx: &mut Tx) {
    let Some(finding) = &part.finding else { return };
    let Some((from, to)) = finding.hits.get(finding.at).copied() else { return };
    part.show_at(Selection::Text { anchor: from, head: to }, tx);
}

fn step(part: &mut Text, forward: bool, tx: &mut Tx) {
    let Some(finding) = &mut part.finding else { return };
    let count = finding.hits.len();
    if count > 0 {
        finding.at = if forward { (finding.at + 1) % count } else { (finding.at + count - 1) % count };
        show(part, tx);
    }
}

fn replace_one(part: &mut Text, id: Id<Text>, tx: &mut Tx) {
    let Some(finding) = &part.finding else { return };
    let Some((from, to)) = finding.hits.get(finding.at).copied().filter(|_| !part.is_readonly()) else { return };
    let with = finding.with.text.clone();
    part.run(id, tx, |e| {
        e.begin().write_at(&with, from, to);
        true
    });
    if let Some(finding) = &mut part.finding {
        finding.at = finding.hits.iter().position(|hit| hit.0 >= from + with.len()).unwrap_or(0);
    }
    show(part, tx);
}

fn replace_every(part: &mut Text, id: Id<Text>, w: &mut Window, tx: &mut Tx) {
    let Some(finding) = &part.finding else { return };
    let (hits, with) = (finding.hits.clone(), finding.with.text.clone());
    if hits.is_empty() || part.is_readonly() {
        return w.toast("Nothing to replace.");
    }
    part.run(id, tx, |e| replace_all(e.begin(), &hits, &with));
    let many = if hits.len() == 1 { "1 match".to_owned() } else { format!("{} matches", number(hits.len() as u64)) };
    w.toast(format!("Replaced {many}."));
}

pub(super) fn close(part: &mut Text, tx: &mut Tx) {
    if part.finding.take().is_some() {
        tx.focus(part.key(), false);
    }
}

impl Text {
    /// Finds again after the text has changed.
    pub(super) fn find_again(&mut self) {
        if let Some(finding) = &mut self.finding {
            finding.hits = find(self.state.doc(), &finding.wanted());
            finding.at = finding.at.min(finding.hits.len().saturating_sub(1));
        }
    }

    pub fn is_finding(&self) -> bool {
        self.finding.is_some()
    }
}

/// The bar, for the upper right corner of the page. Nothing while nobody looks for anything.
pub fn find_bar(id: Id<Text>, w: &Window) -> Option<El> {
    let part = w.get(id)?;
    let finding = part.finding.as_ref()?;
    let t = &w.theme;
    let none = finding.hits.is_empty();
    let count = match (finding.query.text.is_empty(), none) {
        (true, _) => String::new(),
        (false, true) => "None".into(),
        _ => format!("{} of {}", number(finding.at as u64 + 1), number(finding.hits.len() as u64)),
    };
    let go = move |forward: bool| {
        move |w: &mut Window, tx: &mut Tx| {
            on(id, w, |part, _| step(part, forward, tx));
        }
    };
    let query = field(t, &finding.query, "Find in this note")
        .key(key(part))
        .label("Find in this note")
        .h(32.0)
        .shrink()
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.finding.as_mut()?.query))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| {
            on(id, w, |part, _| search(part, tx));
        })
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, w, event, tx));
    let sign = |name: &str, label: &str, on: bool, change: fn(&mut Finding)| {
        stay(letter(t, name, label, on)).on_press(move |w: &mut Window, tx: &mut Tx| {
            super::act::on(id, w, |part, _| {
                part.finding.as_mut().map(change);
                search(part, tx);
            });
        })
    };
    let tool = |key: &str, icon: &str, label: &str, on: bool| {
        stay(icon_button(t, On::Page, icon, label, 18.0, on).key(key.to_owned()))
    };
    let line = row()
        .w_full()
        .gap(2.0)
        .items_center()
        .child(query)
        .child(text(count).font(numeral(T2, NORMAL)).color(t.ink_3).align(Align::End).min_w(64.0).px(6.0))
        .child(
            with_keys(tool("find-before", "caret-up", "Previous match", false), Some("Shift+Enter"))
                .on_press(go(false)),
        )
        .child(with_keys(tool("find-next", "caret-down", "Next match", false), Some("Enter")).on_press(go(true)))
        .child(sign("Aa", "Match capitals", finding.case, |finding| finding.case = !finding.case))
        .child(sign("W", "Whole words", finding.word, |finding| finding.word = !finding.word));
    let replace =
        tool("find-replace", "arrows-clockwise", "Replace", finding.replacing).on_press(move |w: &mut Window| {
            if let Some(finding) = w.get_mut(id).and_then(|part| part.finding.as_mut()) {
                finding.replacing = !finding.replacing;
            }
        });
    let line = line.children((!part.is_readonly()).then_some(replace)).child(
        tool("find-close", "x", "Close", false).on_press(move |w: &mut Window, tx: &mut Tx| {
            on(id, w, |part, _| close(part, tx));
        }),
    );
    let mut all =
        col().key("find-bar").role("search").label("Find in this note").w(420.0).padding(7.0).gap(6.0).child(line);
    if finding.replacing && !part.is_readonly() {
        let with = field(t, &finding.with, "Replace with")
            .key(format!("{}-with", key(part)))
            .label("Replace with")
            .h(32.0)
            .shrink()
            .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.finding.as_mut()?.with))
            .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
                if event.key == Key::Enter {
                    on(id, w, |part, _| replace_one(part, id, tx));
                    return true;
                }
                escape(id, w, event, tx)
            });
        let one = stay(off(button(t, Plain, "Replace").key("replace-one"), none)).on_press(
            move |w: &mut Window, tx: &mut Tx| {
                on(id, w, |part, _| replace_one(part, id, tx));
            },
        );
        let every =
            stay(off(button(t, Plain, "All").key("replace-all"), none)).on_press(move |w: &mut Window, tx: &mut Tx| {
                on(id, w, |part, w| replace_every(part, id, w, tx));
            });
        all = all.child(row().w_full().gap(4.0).items_center().child(with).child(one).child(every));
    }
    Some(floating(t, all))
}

/// A press leaves the keyboard in the field, so that the return key goes on finding.
fn stay(button: El) -> El {
    button.keyboard_focus_only().preserve_focus_on_press(true)
}

fn letter(t: &Theme, name: &str, label: &str, on: bool) -> El {
    let base = el().key(format!("find-{name}")).role("switch").label(label).help(label.to_owned()).checked(on);
    let base = base.size(30.0, 30.0).center().radius(R2).focusable(true).press_on_return();
    let base = if on { base.fill(t.tint) } else { base.fill(Color::TRANSPARENT).hover_fill(t.well) };
    base.child(text(name.to_owned()).font(ui(T2, STRONG)).color(if on { t.accent } else { t.ink_2 }).a11y_hidden())
}

fn escape(id: Id<Text>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let done = event.key == Key::Escape;
    if done {
        on(id, w, |part, _| close(part, tx));
    }
    done
}

fn on_key(id: Id<Text>, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Enter {
        on(id, w, |part, _| step(part, !event.mods.shift, tx));
        return true;
    }
    escape(id, w, event, tx)
}
