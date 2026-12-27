//! Menus of a mind map.

use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::{Id, Window};
use rune::Tx;

use super::editing::Where;
use super::{Mindmap, clipboard};
use crate::board::part::item;
use crate::board::space::Point;

/// The four markers. Notes store their number, counted from 1.
const MARKS: [&str; 4] = ["Green", "Blue", "Rose", "Sand"];

pub fn colours(mindmap: &Mindmap, id: Id<Mindmap>) -> Vec<Entry> {
    let now = mindmap.map.topic().color;
    let one = |label: &str, mark: Option<u8>| {
        item(id, label, move |mindmap: &mut Mindmap, _, _| mindmap.map.colour(mark)).checked(now == mark).into()
    };
    let marks = MARKS.iter().zip(1..).map(|(label, mark)| one(label, Some(mark)));
    [one("None", None)].into_iter().chain(marks).collect()
}

fn topic_menu(mindmap: &Mindmap, id: Id<Mindmap>) -> Vec<Entry> {
    let topic = mindmap.map.topic();
    let (root, linked) = (mindmap.map.at_root(), topic.note.is_some());
    let there = topic.note.as_ref().is_some_and(|note| mindmap.base.known.notes.contains_key(note));
    let open = item(id, "Open the note beside", |mindmap: &mut Mindmap, _, _| mindmap.follow())
        .icon("square-split-horizontal")
        .shortcut(Some("Mod+Enter"))
        .off(!there);
    let (label, icon) = if topic.folded { ("Unfold", "caret-right") } else { ("Fold", "caret-down") };
    let fold = item(id, label, |mindmap, _, _| mindmap.map.fold(&mindmap.map.selected.clone()))
        .icon(icon)
        .shortcut(Some("Space"));
    let copy = item(id, "Copy", |mindmap, _, tx| mindmap.copy(false, tx)).icon("copy").shortcut(Some("Mod+C"));

    let mut out: Vec<Entry> = Vec::new();
    let folds = !topic.children.is_empty() && !root;
    if mindmap.readonly {
        out.extend(linked.then(|| open.into()));
        out.extend(folds.then(|| fold.into()));
        out.push(copy.into());
        return out;
    }
    let edit = item(id, "Edit", |mindmap, _, tx| mindmap.edit(None, tx)).icon("pencil-simple").shortcut(Some("F2"));
    let add = |label: &str, icon: &str, keys: &str, place: Where| {
        item(id, label, move |mindmap, _, tx| mindmap.add(place, tx)).icon(icon).shortcut(Some(keys)).into()
    };
    out.push(edit.into());
    out.push(add("Add a topic inside", "plus", "Tab", Where::Inside));
    if !root {
        out.push(add("Add a topic after it", "rows", "Enter", Where::After));
    }
    out.push(Entry::Line);
    out.push(Item::new("Colour").icon("palette").items(colours(mindmap, id)).into());
    out.extend(linked.then(|| open.into()));
    let words = if linked { "Link another note" } else { "Link a note" };
    out.push(item(id, words, move |mindmap, _, tx| mindmap.ask_link(id, tx)).icon("link-simple").into());
    if linked {
        out.push(item(id, "Remove the link", |mindmap, _, _| mindmap.map.link(None)).icon("link-break").into());
    }
    out.extend(folds.then(|| fold.into()));
    out.push(Entry::Line);
    if !root {
        let cut = item(id, "Cut", |mindmap, _, tx| mindmap.copy(true, tx));
        out.push(cut.icon("scissors").shortcut(Some("Mod+X")).into());
    }
    out.push(copy.into());
    let kept = clipboard::kept();
    let paste = item(id, "Paste inside", |mindmap, _, _| mindmap.map.paste(clipboard::kept().as_slice()));
    out.push(paste.icon("copy-simple").shortcut(Some("Mod+V")).off(kept.is_none()).into());
    if !root {
        let remove = item(id, "Remove", |mindmap, _, _| mindmap.map.remove());
        out.push(Entry::Line);
        out.push(remove.icon("trash").shortcut(Some("Delete")).danger().into());
    }
    out
}

/// Opens the menu of the selected topic at a point of the app's window.
pub fn open(mindmap: &Mindmap, id: Id<Mindmap>, at: Point, w: &mut Window, tx: &mut Tx) {
    w.open_menu(At::Point(at.x as f32, at.y as f32), topic_menu(mindmap, id), tx);
}

/// The same below a button.
pub fn open_below(id: Id<Mindmap>, key: &str, w: &mut Window, tx: &mut Tx) {
    if let Some(entries) = w.get(id).map(|mindmap| topic_menu(mindmap, id)) {
        w.open_menu(At::Below(key.into()), entries, tx);
    }
}
