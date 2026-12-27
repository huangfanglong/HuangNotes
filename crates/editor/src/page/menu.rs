//! The menu of the text, and words that aren't in the dictionary.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use huangnotes_base::spelling::{self, Judged};
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::{Id, Window, tasks};
use rune::live::Wake;
use rune::text::Affinity;
use rune::{PointerEvent, Tx, spell};

use super::act::{go, hit, on};
use super::flow::{Flow, Found, Under};
use super::shown::More;
use super::text::Text;
use super::{bars, paste, peek};
use crate::commands::select_all;
use crate::model::{Kind, MarkKind};
use crate::select::Selection;

/// The texts between two heights of the page in which words are looked up.
fn judged<'a>(part: &Text, flow: &'a Flow, (from, to): (f32, f32)) -> Vec<(Found<'a>, Judged)> {
    let mut all = Vec::new();
    let setting = &part.setting;
    if !setting.look.spelling || part.is_readonly() {
        return Vec::new();
    }
    flow.texts(from, to, &mut |found| {
        if found.block.node.kind() != Kind::CodeBlock {
            all.push(found);
        }
    });
    let texts: Vec<Rc<str>> = all.iter().map(|found: &Found| found.words.shown.whole().text.clone()).collect();
    let judged = spelling::judged(&texts, setting.language.as_deref());
    all.into_iter().zip(judged).filter(|(_, judged)| !judged.is_empty()).collect()
}

/// The words between two heights of the page that aren't in the dictionary. Those that
/// nobody has looked up yet show when that has been done.
pub(super) fn wrong(part: &Text, flow: &Flow, range: (f32, f32)) -> Vec<(Range<usize>, More)> {
    let mut all = Vec::new();
    let wake: Arc<Wake> = Wake::new(tasks::redraw());
    // A word that is being written isn't wrong yet.
    let caret = part.state.selection().cursor().filter(|_| part.focused && part.writing);
    for (found, judged) in judged(part, flow, range) {
        let shown = found.words.shown.whole();
        for (from, to) in
            spell::misspelled(&shown.text, Some(&wake)).iter().filter(|(from, to)| judged.counts(*from, *to))
        {
            let (from, to) = (found.start + shown.at(*from), found.start + shown.at(*to));
            if caret.is_none_or(|caret| caret < from || caret > to) {
                all.push((from..to, More::Wrong));
            }
        }
    }
    all
}

/// The wrong word at a place, and where it is.
fn wrong_at(part: &Text, pos: usize) -> Option<(String, usize, usize)> {
    let flow = part.flow.borrow();
    let here = flow.text_at(pos)?;
    // The same texts as when the page was drawn, so that it is a word that is marked there.
    let near = judged(part, &flow, part.drawn.get());
    let (found, judged) = near.iter().find(|(found, _)| found.start == here.start)?;
    let shown = found.words.shown.whole();
    let (from, to) = spell::misspelled_at(&shown.text, shown.place(pos - found.start))?;
    if !judged.counts(from, to) {
        return None;
    }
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

#[cfg(test)]
mod tests {
    use huangnotes_base::face::Face;
    use huangnotes_base::look::{Look, Measure, Paragraphs};
    use huangnotes_base::testing::open;
    use rune::{Cx, El, Runtime};
    use serde_json::json;

    use super::*;
    use crate::page::{self, Setting, plain_setting};

    const ENGLISH: &str = "The boats were tied up, and nobody on the pier knew why they had come so early.";
    const VIETNAMESE: &str = "Không ai trên cầu tàu biết vì sao những chiếc thuyền lại đến sớm như vậy.";

    fn root(w: &Window, cx: &mut Cx<Window>) -> El {
        page::view(*w.the::<Id<Text>>(), w, cx, 900.0, "scroller")
    }

    /// The first word of a text, whatever it is.
    fn first(text: &str) -> Vec<(usize, usize)> {
        vec![(0, text.find(' ').unwrap_or(text.len()))]
    }

    /// A page with these paragraphs, on a computer with an English dictionary in which no word
    /// is that begins one of them.
    fn start(paragraphs: &[&str], change: impl FnOnce(&mut Setting)) -> Runtime<Window> {
        let paragraphs = paragraphs.iter().map(|text| {
            let kind = if text.starts_with("fn ") { "codeBlock" } else { "paragraph" };
            json!({ "type": kind, "content": [{ "type": "text", "text": text }] })
        });
        start_with(json!({ "type": "doc", "content": paragraphs.collect::<Vec<_>>() }), change)
    }

    fn start_with(doc: serde_json::Value, change: impl FnOnce(&mut Setting)) -> Runtime<Window> {
        let mut setting = plain_setting(Look {
            face: Face::default(),
            size: 19.0,
            leading: 1.7,
            measure: Measure::Characters(66.0),
            paragraphs: Paragraphs::Space,
            justify: false,
            spelling: true,
        });
        change(&mut setting);
        spelling::pretend(&["en-US"]);
        open(root, (900.0, 1200.0), |w| {
            let id = w.add(Text::new("n", &doc, setting));
            w.set(id);
        })
    }

    /// The paragraphs in which a word is marked. The menu has to know of the same.
    fn marked(rt: &Runtime<Window>) -> Vec<usize> {
        let _guard = spell::with_test_misspelled(first);
        let part = rt.state.get(*rt.state.the::<Id<Text>>()).unwrap();
        let flow = part.flow.borrow();
        let marked: Vec<usize> =
            wrong(part, &flow, (0.0, part.height())).iter().map(|(range, _)| flow.slot_at(range.start)).collect();
        let mut start = 1;
        let in_menu = part.state.doc().content().iter().enumerate().filter_map(|(at, block)| {
            let found = wrong_at(part, start + 1).map(|_| at);
            start += block.size();
            found
        });
        assert_eq!(in_menu.collect::<Vec<_>>(), marked);
        marked
    }

    #[test]
    fn words_are_marked_only_where_there_is_a_dictionary() {
        assert_eq!(marked(&start(&[VIETNAMESE, "Ha ha!", ENGLISH], |_| {})), [2]);
        let all = [ENGLISH, "Vorrun!", "fn main() {}", ENGLISH];
        assert_eq!(marked(&start(&all, |_| {})), [0, 1, 3]);
        assert_eq!(marked(&start(&all, |setting| setting.look.spelling = false)), [0; 0]);
        assert_eq!(marked(&start(&all, |setting| setting.readonly = true)), [0; 0]);
        // A name with letters of another language isn't a mistake.
        assert_eq!(marked(&start(&["Tuấn came.", ENGLISH, "“OK.”"], |_| {})), [1, 2]);
    }

    #[test]
    fn only_what_is_in_view_of_a_long_list_is_looked_at() {
        let items = (0..3000).map(|i| {
            let words =
                json!([{ "type": "paragraph", "content": [{ "type": "text", "text": format!("Vorrun {i} left.") }] }]);
            json!({ "type": "listItem", "content": words })
        });
        let list = json!({ "type": "bulletList", "content": items.collect::<Vec<_>>() });
        let rt = start_with(json!({ "type": "doc", "content": [list] }), |_| {});
        let part = rt.state.get(*rt.state.the::<Id<Text>>()).unwrap();
        let (from, to) = part.drawn.get();
        assert!(part.height() > 20.0 * to);
        let flow = part.flow.borrow();
        let judged = judged(part, &flow, (from, to));
        let highest = judged.iter().map(|(found, _)| found.y).fold(0.0, f32::max);
        assert!((20..300).contains(&judged.len()) && highest <= to, "{} down to {highest}", judged.len());
    }

    #[test]
    fn the_language_of_the_book_counts_where_a_text_doesnt_tell() {
        let few = ["Anh em", ENGLISH];
        assert_eq!(marked(&start(&few[..1], |_| {})), [0]);
        assert_eq!(marked(&start(&few[..1], |setting| setting.language = Some("vi".into()))), [0; 0]);
        assert_eq!(marked(&start(&few, |setting| setting.language = Some("vi".into()))), [0, 1]);
    }
}
