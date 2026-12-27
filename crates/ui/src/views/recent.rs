//! What an empty tab shows: the notes that were written last, by day. In an empty
//! library it shows how to begin.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, T3, T4, T6, numeral, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::time::{clock_time, day_of, now};
use huangnotes_base::types::Found;
use huangnotes_base::ui::{Plain, R2, Solid, bare_field, heading, icon_text_button, quiet, words};
use huangnotes_base::{Id, Window, api};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use serde_json::json;

use crate::commands;
use crate::icons::found_icon;
use crate::rowmenu;
use crate::state::library::{ROOT, library};
use crate::state::read::{Fault, Reading, read};
use crate::state::workspace::{Open, View, Where, open, workspace_mut};
use crate::views::history::capital;
use crate::views::parts::{measure, middle, pressable, scroller, way};
use crate::views::settings::Section;
use crate::views::{dialogs, tree};

#[derive(Default)]
pub struct RecentPage {
    query: TextEdit,
    notes: Reading<Vec<Found>>,
    /// The caret was brought into the field.
    begun: bool,
}

fn field_key(id: Id<RecentPage>) -> String {
    format!("title-query-{}", id.number())
}

fn row_key(id: Id<RecentPage>, note: &str) -> String {
    format!("recent-{}-{note}", id.number())
}

pub fn follow(w: &mut Window, id: Id<RecentPage>, tx: &mut Tx) {
    let empty = library(w).children(ROOT).is_none_or(|rows| rows.is_empty());
    let revision = library(w).revision;
    let Some(page) = w.get_mut(id) else { return };
    let query = page.query.text.clone();
    if !empty && !std::mem::replace(&mut page.begun, true) && !tx.focus_within(tree::KEY) {
        tx.focus_when_shown(field_key(id), false);
    }
    let args = json!({ "query": query, "limit": 50 });
    read(w, move |w| Some(&mut w.get_mut(id)?.notes), (revision, query), Fault::Ignore, "search.titles", || args);
}

/// By the day of the last change; what was looked for comes in the order of how well it
/// fits.
fn groups<'a>(notes: &'a [Found], query: &str, now: i64) -> Vec<(String, &'a [Found])> {
    if !query.trim().is_empty() {
        let name = "Notes with this in the title".to_owned();
        return if notes.is_empty() { Vec::new() } else { vec![(name, notes)] };
    }
    let same = |a: &Found, b: &Found| day_of(a.edited_at, now) == day_of(b.edited_at, now);
    notes.chunk_by(same).map(|day| (capital(&day_of(day[0].edited_at, now)), day)).collect()
}

fn on_key(w: &mut Window, id: Id<RecentPage>, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(page) = w.get(id) else { return false };
    let notes: Vec<&str> = page.notes.value.iter().flatten().map(|note| &note.id[..]).collect();
    let at = notes.iter().position(|note| tx.focused() == Some(&row_key(id, note)[..]));
    match (&event.key, at) {
        (Key::Down, at) => {
            let next = at.map_or(0, |at| at + 1);
            if let Some(note) = notes.get(next) {
                tx.focus(row_key(id, note), true);
            }
        }
        (Key::Up, Some(0)) => tx.focus(field_key(id), true),
        (Key::Up, Some(at)) => tx.focus(row_key(id, notes[at - 1]), true),
        (Key::Enter, None) if !page.query.text.trim().is_empty() && !notes.is_empty() => {
            let first = notes[0].to_owned();
            open(w, &first, Open::default());
        }
        _ => return false,
    }
    true
}

fn one(w: &Window, id: Id<RecentPage>, note: &Found) -> El {
    let t = &w.theme;
    let title = rowmenu::name(&note.title, false);
    let opens = |place: fn(rune::Mods) -> Where| {
        let id = note.id.clone();
        move |w: &mut Window, tx: &mut Tx| open(w, &id, Open::at(place(tx.mods())))
    };
    let small = |words: String| text(words).font(numeral(T2, NORMAL)).color(t.ink_3).a11y_hidden();
    pressable(title)
        .key(row_key(id, &note.id))
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(11.0)
        .radius(R2)
        .hover_fill(t.panel)
        .on_press(opens(Where::of))
        .on_middle_press(opens(Where::of_middle))
        .child(glyph(&found_icon(note), 18.0, t.ink_3))
        .child(text(title.to_owned()).font(ui(T3, NORMAL)).color(t.ink).truncate().a11y_hidden())
        .child(small(way(&note.path)).truncate().grow(1.0).shrink())
        .child(small(clock_time(note.edited_at)))
}

fn begin(w: &Window, id: Id<RecentPage>, width: f32) -> El {
    let t = &w.theme;
    let narrow = width <= 640.0;
    let step = |title: &str, about: &str, action: El| {
        let about = col()
            .shrink()
            .gap(3.0)
            .child(heading(t, title, T4))
            .child(words(t, about).color(t.ink_2).max_w(measure(46.0)));
        let line =
            if narrow { col().gap(12.0).items_start() } else { row().gap(28.0).items_center().justify_between() };
        line.w_full().py(20.0).border_sides([0.0, 0.0, 1.0, 0.0], t.line).child(about).child(action)
    };
    let files = if api::core().desktop() {
        "Word, EPUB, Markdown, HTML and plain text, or a whole folder of them."
    } else {
        "Word, EPUB, Markdown, HTML and plain text."
    };
    let new = icon_text_button(t, Solid, Some("note-pencil"), "New note").key("begin-note");
    let import = icon_text_button(t, Plain, Some("download-simple"), "Import").key("begin-import");
    let connect = icon_text_button(t, Plain, Some("cloud"), "Connect").key("begin-sync");
    let steps = col()
        .w_full()
        .mt(28.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
        .child(step(
            "Write the first one",
            "Any note can hold other notes, so it can be a page, a folder or both.",
            new.on_press(commands::NEW_NOTE.run),
        ))
        .child(step("Bring in what you have", files, import.on_press(|w: &mut Window| dialogs::import(w, ROOT))))
        .child(step(
            "Open your notes from another device",
            "Sign in to the Telegram account, Proton Mail or server they sync with.",
            connect.on_press(|w: &mut Window| workspace_mut(w).visit(View::Settings(Some(Section::Sync)))),
        ));
    let content = col().w_full().px(32.0).pt(90.0).pb(64.0).child(heading(t, "No notes yet", T6)).child(steps);
    scroller(&w.theme, format!("begin-{}", id.number()), middle(640.0, content))
}

pub fn view(w: &Window, id: Id<RecentPage>, width: f32) -> El {
    let t = &w.theme;
    let Some(page) = w.get(id) else { return col() };
    match library(w).children(ROOT) {
        None => return col().grow(1.0),
        Some(rows) if rows.is_empty() => return begin(w, id, width),
        Some(_) => {}
    }
    let edit = bare_field(t, &page.query, "Title of a note")
        .key(field_key(id))
        .role("searchbox")
        .label("Find a note by its title")
        .spellcheck(false)
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.query))
        .on_key_preview(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(w, id, event, tx));
    let field = row()
        .w_full()
        .h(40.0)
        .px(13.0)
        .gap(10.0)
        .items_center()
        .radius(R2)
        .border(1.0, t.line_strong)
        .focus_within_ring(1.0, -1.0, t.ink_3)
        .child(glyph("magnifying-glass", 17.0, t.ink_2))
        .child(edit);
    let notes = page.notes.value.as_deref().unwrap_or_default();
    let groups = groups(notes, &page.query.text, now()).into_iter().map(|(name, notes)| {
        let heading = text(name).role("heading").font(ui(T2, STRONG)).color(t.ink_3).pt(26.0).pb(6.0);
        let list = col().role("list").mx(-10.0).children(notes.iter().map(|note| one(w, id, note)));
        col().w_full().child(heading).child(list)
    });
    let none = (notes.is_empty() && !page.query.text.trim().is_empty() && page.notes.value.is_some())
        .then(|| quiet(t, "No note has that title.").font(ui(T3, NORMAL)).pt(24.0));
    let content = col().w_full().px(32.0).pt(28.0).pb(80.0).child(field).children(groups).children(none);
    scroller(&w.theme, format!("recent-{}", id.number()), middle(780.0, content))
        .on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(w, id, event, tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_listed_by_the_day_of_their_last_change() {
        const DAY: i64 = 86_400_000;
        let now = now();
        let note = |days: i64| Found { edited_at: now - days * DAY, ..Found::default() };
        let notes = [note(0), note(1), note(1), note(9)];
        let names = |query: &str| {
            groups(&notes, query, now).into_iter().map(|(name, all)| (name, all.len())).collect::<Vec<_>>()
        };
        assert_eq!(names("")[..2], [("Today".into(), 1), ("Yesterday".into(), 2)]);
        assert_eq!(names("sea"), [("Notes with this in the title".into(), 4)]);
    }
}
