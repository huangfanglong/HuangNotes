//! The menu of the text, and words that aren't in the dictionary.

use std::ops::Range;
use std::sync::Arc;

use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::{Id, Window, tasks};
use rune::live::Wake;
use rune::text::Affinity;
use rune::{PointerEvent, Tx, spell};

use super::act::{go, hit, on};
use super::flow::{Flow, Under};
use super::shown::More;
use super::text::Text;
use super::{bars, paste, peek};
use crate::commands::select_all;
use crate::model::{Kind, MarkKind};
use crate::select::Selection;

/// The words between two heights of the page that aren't in the dictionary. Those that
/// nobody has looked up yet show when that has been done.
pub(super) fn wrong(part: &Text, flow: &Flow, range: (f32, f32)) -> Vec<(Range<usize>, More)> {
    let mut all = Vec::new();
    if !part.setting.spelling || part.is_readonly() {
        return all;
    }
    let wake: Arc<Wake> = Wake::new(tasks::redraw());
    // A word that is being written isn't wrong yet.
    let caret = part.state.selection().cursor().filter(|_| part.focused && part.writing);
    flow.texts(range.0, range.1, &mut |found| {
        if found.block.node.kind() == Kind::CodeBlock {
            return;
        }
        let shown = found.words.shown.whole();
        for (from, to) in spell::misspelled(&shown.text, Some(&wake)).iter() {
            let (from, to) = (found.start + shown.at(*from), found.start + shown.at(*to));
            if caret.is_none_or(|caret| caret < from || caret > to) {
                all.push((from..to, More::Wrong));
            }
        }
    });
    all
}

/// The wrong word at a place, and where it is.
fn wrong_at(part: &Text, pos: usize) -> Option<(String, usize, usize)> {
    if !part.setting.spelling || part.is_readonly() {
        return None;
    }
    let flow = part.flow.borrow();
    let found = flow.text_at(pos)?;
    let shown = found.words.shown.whole();
    let (from, to) = spell::misspelled_at(&shown.text, shown.place(pos - found.start))?;
    let place = |at: usize| found.start + shown.at(at);
    Some((shown.text[from..to].to_owned(), place(from), place(to)))
}

pub(super) fn on_secondary(id: Id<Text>, w: &mut Window, event: PointerEvent, tx: &mut Tx) {
    on(id, w, |part, w| {
        tx.focus(part.key(), false);
        peek::hide(part);
        let doc = part.state.doc().clone();
        let mut at = None;
        match hit(part, event.x, event.y) {
            Some(Under::Text { pos, side }) => {
                at = Some(pos);
                let selection = part.state.selection();
                let inside = !selection.is_empty(&doc) && pos >= selection.from(&doc) && pos <= selection.to(&doc);
                if !inside {
                    go(part, id, Selection::caret(pos), side, None, tx);
                }
            }
            Some(Under::Node(pos)) => go(part, id, Selection::Node(pos), Affinity::Downstream, None, tx),
            None => {}
        }
        let entries = entries(id, part, at);
        let (x, y) = (part.place.x + event.x, part.place.y + event.y);
        w.open_menu(At::Point(x, y), entries, tx);
    });
}

fn entries(id: Id<Text>, part: &Text, at: Option<usize>) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    let editable = !part.is_readonly();
    if let Some((word, from, to)) = at.and_then(|at| wrong_at(part, at)) {
        let better = spell::suggest(&word);
        if better.is_empty() {
            all.push(Item::new("No suggestions").off(true).into());
        }
        for word in better {
            let new = word.clone();
            let item = Item::new(word).run(move |w, tx| {
                on(id, w, |part, _| {
                    part.run(id, tx, |e| {
                        e.begin().write_at(&new, from, to);
                        true
                    })
                });
            });
            all.push(item.into());
        }
        all.push(Item::new("Add to the dictionary").run(move |_, _| spell::learn(&word)).into());
        all.push(Entry::Line);
    }
    let doc = part.state.doc();
    let link = at.and_then(|at| {
        let place = doc.resolve(at);
        let on = |node: Option<crate::model::Node>| {
            node.and_then(|node| node.marks().find(MarkKind::Link).map(|mark| mark.attrs.text("href").to_owned()))
        };
        on(place.node_after()).or_else(|| on(place.node_before()))
    });
    if let Some(address) = link {
        let (open, copy) = (address.clone(), address);
        all.push(
            Item::new("Open the link").icon("arrow-square-out").run(move |w, tx| peek::go(w, &open, false, tx)).into(),
        );
        if !copy.starts_with("note:") {
            all.push(Item::new("Copy the address").run(move |_, tx| tx.copy(copy.clone())).into());
        }
        if editable {
            all.push(Item::new("Change the link").run(move |w, _| bars::edit_link(id, w)).into());
        }
        all.push(Entry::Line);
    }
    let some = !part.state.selection().is_empty(doc);
    let copy = move |cut: bool| {
        move |w: &mut Window, tx: &mut Tx| {
            on(id, w, |part, _| paste::copy(part, id, cut, tx));
        }
    };
    if editable {
        let back = move |redo: bool| {
            move |w: &mut Window, tx: &mut Tx| {
                on(id, w, |part, _| part.undo(id, redo, tx));
            }
        };
        let undo = |label: &str, icon: &str, keys: &str, redo: bool| {
            Item::new(label).icon(icon).shortcut(Some(keys)).off(!part.state.can_undo(redo)).run(back(redo))
        };
        all.push(undo("Undo", "arrow-u-up-left", "Mod+Z", false).into());
        all.push(undo("Redo", "arrow-u-up-right", "Mod+Y", true).into());
        all.push(Entry::Line);
        all.push(Item::new("Cut").icon("scissors").shortcut(Some("Mod+X")).off(!some).run(copy(true)).into());
    }
    all.push(Item::new("Copy").icon("copy").shortcut(Some("Mod+C")).off(!some).run(copy(false)).into());
    if editable {
        let paste = move |plain: bool| move |_: &mut Window, tx: &mut Tx| paste::paste_now(id, plain, tx);
        all.push(Item::new("Paste").shortcut(Some("Mod+V")).run(paste(false)).into());
        all.push(Item::new("Paste as plain text").shortcut(Some("Mod+Shift+V")).run(paste(true)).into());
    }
    all.push(Entry::Line);
    let every = Item::new("Select all").icon("selection-all").shortcut(Some("Mod+A"));
    let every = every.run(move |w, tx| {
        on(id, w, |part, _| part.run(id, tx, select_all));
    });
    all.push(every.into());
    all
}
