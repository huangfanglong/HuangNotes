//! Everything that can be done with a note from the tree.

use std::rc::Rc;

use huangnotes_base::theme::Cloth;
use huangnotes_base::types::{Kind, Protection, Row, Status};
use huangnotes_base::ui::menu::{Entry, Item};
use huangnotes_base::words::plural;
use huangnotes_base::{Window, api, attempt, with};
use rune::Tx;
use serde_json::{Map, Value, json};

use crate::commands::create;
use crate::export::{drawn_as, export_drawn};
use crate::state::library::{self, ROOT, library, one};
use crate::state::workspace::{self, Open, Where, open};
use crate::views::dialogs;

const KINDS: [(Kind, &str, &str); 5] = [
    (Kind::Text, "Note", "note-pencil"),
    (Kind::Sheet, "Spreadsheet", "table"),
    (Kind::Mindmap, "Mind map", "tree-structure"),
    (Kind::Sketch, "Sketch", "scribble-loop"),
    (Kind::Map, "Relation map", "graph"),
];

/// What a note is called in lists.
pub fn name(title: &str, locked: bool) -> &str {
    match (locked, title) {
        (true, _) => "Protected note",
        (_, "") => "Untitled",
        _ => title,
    }
}

/// The kinds of notes to choose from. There are no books inside a book.
pub fn kinds(parent: &str, after: Option<&str>, in_book: bool) -> Vec<Entry> {
    let (parent, after) = (parent.to_owned(), after.map(str::to_owned));
    let mut all: Vec<Entry> = KINDS
        .iter()
        .map(|&(kind, label, icon)| {
            let (parent, after) = (parent.clone(), after.clone());
            Item::new(label).icon(icon).run(move |_, _| create(parent.clone(), kind, after.clone())).into()
        })
        .collect();
    if !in_book {
        let book = Item::new("Book").icon("book");
        all.push(book.run(move |w, _| dialogs::new_book(w, &parent, after.as_deref())).into());
    }
    all
}

/// What can go inside the note on this line of the tree.
pub fn inside(w: &Window, row: &Row, key: &str) -> Vec<Entry> {
    kinds(&row.id, None, row.kind == Kind::Book || library(w).in_book(key))
}

/// What can be added to the tree as it is shown, with all notes or only one branch.
pub fn add(w: &Window) -> Vec<Entry> {
    let library = library(w);
    let shelf = library.shelf().to_owned();
    let heading = match &library.top {
        Some(top) => format!("New in “{}”", name(&top.title, top.locked)),
        None => "New".into(),
    };
    let mut all = vec![Entry::Heading(heading)];
    all.extend(kinds(&shelf, None, library.in_book(&format!("{shelf}/"))));
    all.push(Entry::Line);
    all.push(Item::new("Import").icon("download-simple").run(move |w, _| dialogs::import(w, &shelf)).into());
    all
}

/// Moves a note to the trash or takes it out of one of its places. Both can be undone.
pub fn remove(row: Row) {
    attempt(async move {
        let removed = workspace::remove(&row).await?;
        let title = if row.title.is_empty() { "The note" } else { &row.title };
        let text = match (removed.trashed, removed.inside) {
            (false, _) => format!("“{title}” was taken out here. It stays in its other places."),
            (true, 0) => format!("“{title}” is in the trash."),
            (true, inside) => format!("“{title}” and {} inside it are in the trash.", plural(inside, "note")),
        };
        let (command, args) = if removed.trashed {
            ("trash.restore", json!({ "id": row.id }))
        } else {
            ("note.place", json!({ "id": row.id, "parent": row.parent }))
        };
        with(move |w, _| {
            w.offer(text, "Undo", move |_, _| {
                let args = args.clone();
                attempt(async move { api::tell(command, args).await });
            });
        })
        .await;
        Ok(())
    });
}

/// Encrypts a note with everything inside it, or takes that away again.
pub fn protect(w: &mut Window, row: &Row, tx: &mut Tx) {
    let (id, on, inside) = (row.id.clone(), !row.protected, row.has_children);
    let apply = move |_: &mut Window, _: &mut Tx| {
        let args = json!({ "id": id, "on": on, "inside": inside });
        attempt(async move {
            api::tell("protect.note", args).await?;
            if on {
                let text = "Encrypted. It opens with your password for protected notes.";
                with(move |w, _| w.toast(text)).await;
            }
            Ok(())
        });
    };
    if library(w).protection == Protection::Unlocked {
        apply(w, tx);
    } else {
        dialogs::unlock(w, apply);
    }
}

fn set(id: &str, changes: Map<String, Value>) -> impl Fn(&mut Window, &mut Tx) + 'static {
    let id = id.to_owned();
    move |_, _| {
        let (id, changes) = (id.clone(), changes.clone());
        attempt(async move { library::set_meta(&id, changes).await });
    }
}

/// Calls the core with these arguments when an entry is chosen.
fn tell(command: &'static str, args: Value) -> impl Fn(&mut Window, &mut Tx) + 'static {
    move |_, _| {
        let args = args.clone();
        attempt(async move { api::tell(command, args).await });
    }
}

/// The states a chapter can have, and none, with the present one marked.
pub fn statuses(now: Option<Status>, choose: impl Fn(&mut Window, Option<Status>, &mut Tx) + 'static) -> Vec<Entry> {
    let choose = Rc::new(choose);
    let entry = |label: &str, status: Option<Status>| {
        let choose = choose.clone();
        Item::new(label).checked(now == status).run(move |w, tx| choose(w, status, tx)).into()
    };
    let mut all: Vec<Entry> = Status::ALL.map(|(status, label)| entry(label, Some(status))).into();
    all.push(Entry::Line);
    all.push(entry("No status", None));
    all
}

/// Changes the status of a note that isn't necessarily open.
pub fn set_status(id: &str, status: Option<Status>) {
    let id = id.to_owned();
    attempt(async move { library::set_meta(&id, one("status", json!(status))).await });
}

pub fn row(w: &Window, row: &Row, key: &str, rename: impl Fn(&mut Window, &mut Tx) + 'static) -> Vec<Entry> {
    let library = library(w);
    let (id, title) = (&row.id, name(&row.title, false));
    let book = row.kind == Kind::Book;
    let in_book = library.in_book(key);
    let top = library.shelf() == row.id;
    let prose = row.kind == Kind::Text;
    let opens = |place| {
        let (id, how) = (id.clone(), Open::from(key, place));
        move |w: &mut Window, _: &mut Tx| open(w, &id, how.clone())
    };
    let shared = Rc::new(row.clone());
    let me = || shared.clone();

    let mut all: Vec<Entry> = vec![
        Item::new("New inside").icon("plus").items(inside(w, row, key)).into(),
        Item::new("New below").icon("arrows-in-line-vertical").items(kinds(&row.parent, Some(id), in_book)).into(),
        Entry::Line,
        Item::new("Open in a new tab").icon("tabs").run(opens(Where::Tab)).into(),
        Item::new("Open beside").icon("square-split-horizontal").run(opens(Where::Beside)).into(),
        Entry::Line,
        Item::new("Rename").icon("pencil-simple").shortcut(Some("F2")).off(row.locked).run(rename).into(),
        Item::new("Icon")
            .icon("selection-all")
            .run({
                let row = me();
                move |w, _| {
                    let id = row.id.clone();
                    dialogs::icon(w, row.icon.clone(), move |w, icon, tx| set(&id, one("icon", json!(icon)))(w, tx));
                }
            })
            .into(),
    ];
    if prose && (in_book || row.status.is_some()) {
        let id = id.clone();
        let mut states = statuses(row.status, move |_, status, _| set_status(&id, status));
        states.retain(|entry| !matches!(entry, Entry::Line));
        all.push(Item::new("Status").icon("flag").items(states).into());
    }
    if book {
        let covers = Cloth::ALL.map(|(cloth, name, label)| {
            let checked = Cloth::read(row.color.as_deref()) == cloth;
            Item::new(label).checked(checked).run(set(id, one("color", name))).into()
        });
        all.push(Item::new("Cover").icon("palette").items(covers.into()).into());
    }
    if in_book {
        all.push(if row.outside {
            Item::new("Take into the manuscript").icon("eye").run(set(id, one("include", Value::Null))).into()
        } else {
            Item::new("Keep out of the manuscript").icon("eye-slash").run(set(id, one("include", false))).into()
        });
    }
    if row.has_children {
        let to = if top { ROOT.to_owned() } else { id.clone() };
        let label = if top { "Show the whole tree" } else { "Show only this branch" };
        let narrow = move |_: &mut Window, _: &mut Tx| {
            let to = to.clone();
            attempt(async move { library::narrow(&to).await });
        };
        all.push(Item::new(label).icon("crosshair-simple").run(narrow).into());
    }
    all.push(Entry::Line);

    let (row_to_move, title_to_move) = (me(), format!("Move “{title}”"));
    let move_to = move |w: &mut Window, _: &mut Tx| {
        let row = row_to_move.clone();
        let without = vec![row.id.clone()];
        dialogs::pick(w, &title_to_move, "Move here", without, move |w, to, tx| {
            tell("note.move", json!({ "id": row.id, "from": row.parent, "to": to }))(w, tx);
        });
    };
    let (row_to_place, title_to_place) = (me(), format!("Show “{title}” in a second place"));
    let place_in = move |w: &mut Window, _: &mut Tx| {
        let row = row_to_place.clone();
        let without = vec![row.id.clone()];
        dialogs::pick(w, &title_to_place, "Show it here", without, move |w, parent, tx| {
            tell("note.place", json!({ "id": row.id, "parent": parent }))(w, tx);
        });
    };
    let import = me();
    all.extend([
        Item::new("Move to").icon("arrow-right").run(move_to).into(),
        Item::new("Also show it in").icon("copy-simple").run(place_in).into(),
        Item::new("Duplicate")
            .icon("copy")
            .off(row.locked)
            .run(tell("note.duplicate", json!({ "id": id, "parent": row.parent })))
            .into(),
        Item::new("Import into it").icon("download-simple").run(move |w, _| dialogs::import(w, &import.id)).into(),
    ]);
    let export = me();
    if prose || book {
        let run = move |w: &mut Window, _: &mut Tx| dialogs::export(w, &export.id);
        all.push(Item::new("Export").icon("export").off(row.locked).run(run).into());
    } else if let Some(label) = drawn_as(row.kind) {
        let run = move |_: &mut Window, _: &mut Tx| export_drawn(export.id.clone());
        all.push(Item::new(label).icon("export").off(row.locked).run(run).into());
    }
    let (label, icon) = match row.protected {
        true => ("Remove protection", "lock-simple-open"),
        false => ("Protect with password", "lock-simple"),
    };
    let protected = me();
    all.push(Item::new(label).icon(icon).run(move |w, tx| protect(w, &protected, tx)).into());
    all.push(Entry::Line);
    let gone = me();
    let label = if row.places > 1 { "Take it out here" } else { "Move to trash" };
    all.push(
        Item::new(label)
            .icon("trash")
            .danger()
            .shortcut(Some("Delete"))
            .run(move |_, _| remove((*gone).clone()))
            .into(),
    );
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::library::Library;
    use huangnotes_base::types::Note;
    use std::collections::HashMap;

    fn line(id: &str, parent: &str, kind: Kind) -> Row {
        Row { id: id.into(), parent: parent.into(), title: id.into(), kind, places: 1, ..Row::default() }
    }

    fn window() -> Window {
        let mut library = Library::default();
        library.put(HashMap::from([
            (ROOT.to_owned(), vec![line("Recipes", ROOT, Kind::Text), line("Novel", ROOT, Kind::Book)]),
            ("Novel".to_owned(), vec![line("Chapter", "Novel", Kind::Text)]),
        ]));
        let mut w = Window::default();
        w.set(library);
        w
    }

    fn labels(entries: &[Entry]) -> Vec<String> {
        let label = |entry: &Entry| match entry {
            Entry::Line => "-".into(),
            Entry::Heading(words) => format!("[{words}]"),
            Entry::Item(item) => item.label.clone(),
        };
        entries.iter().map(label).collect()
    }

    const ALL_KINDS: [&str; 5] = ["Note", "Spreadsheet", "Mind map", "Sketch", "Relation map"];

    #[test]
    fn every_kind_of_note_is_offered_where_nothing_is() {
        let mut w = window();
        let mut wanted = vec!["[New]"];
        wanted.extend(ALL_KINDS);
        wanted.extend(["Book", "-", "Import"]);
        assert_eq!(labels(&add(&w)), wanted);
        let top = Note { id: "Recipes".into(), title: "Recipes".into(), places: vec![vec![]], ..Note::default() };
        w.the_mut::<Library>().top = Some(top);
        assert_eq!(labels(&add(&w))[0], "[New in “Recipes”]");
    }

    #[test]
    fn no_book_is_offered_inside_a_book() {
        let w = window();
        let of = |row: Row, key: &str| labels(&inside(&w, &row, key));
        assert_eq!(of(line("Recipes", ROOT, Kind::Text), "root/Recipes").last().unwrap(), "Book");
        assert_eq!(of(line("Novel", ROOT, Kind::Book), "root/Novel"), ALL_KINDS);
        assert_eq!(of(line("Chapter", "Novel", Kind::Text), "root/Novel/Chapter"), ALL_KINDS);
    }

    #[test]
    fn a_menu_begins_with_what_can_be_added_and_has_what_fits_the_note() {
        let w = window();
        let of = |one: Row, key: &str| labels(&row(&w, &one, key, |_, _| {}));
        let plain = of(line("Recipes", ROOT, Kind::Text), "root/Recipes");
        assert_eq!(plain[..3], ["New inside", "New below", "-"]);
        assert!(!plain.iter().any(|label| ["Status", "Cover", "Keep out of the manuscript"].contains(&&label[..])));
        let chapter = of(line("Chapter", "Novel", Kind::Text), "root/Novel/Chapter");
        assert!(["Status", "Keep out of the manuscript"].iter().all(|label| chapter.iter().any(|l| l == label)));
        let book = of(Row { has_children: true, ..line("Novel", ROOT, Kind::Book) }, "root/Novel");
        assert!(["Cover", "Show only this branch", "Export"].iter().all(|label| book.iter().any(|l| l == label)));
        let sheet = of(Row { places: 2, protected: true, ..line("Costs", ROOT, Kind::Sheet) }, "root/Costs");
        for label in ["Export as CSV", "Remove protection", "Take it out here"] {
            assert!(sheet.iter().any(|l| l == label), "{label}");
        }
    }
}
