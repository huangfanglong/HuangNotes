//! The search, the tree or what was found in its place, and what the sync has to say.

use huangnotes_base::fonts::{NORMAL, STRONG, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::{Timer, ms};
use huangnotes_base::types::Found;
use huangnotes_base::ui::menu::At;
use huangnotes_base::ui::{On, R2, STRIP, bare_field, icon_button};
use huangnotes_base::{Window, api, attempt, with};
use rune::{Color, Cx, El, Key, KeyEvent, PointerPress, TextEdit, Tx, col, el, row, text};
use serde_json::json;

use crate::rowmenu;
use crate::state::library::{self, ROOT, library};
use crate::state::workspace::{Open, Where, open, workspace};
use crate::views::{results, sync_line, tree};

/// The field above the tree and what it has found.
#[derive(Default)]
pub struct Search {
    pub query: TextEdit,
    pub found: Option<Vec<Found>>,
    /// The words that `found` was found for, and the state of the library then.
    asked: Option<(String, u64)>,
    later: Timer,
    /// The caret is to come into the field once that is on screen.
    pub wanted: bool,
}

pub const FIELD: &str = "search-field";

/// Searches again when the words have changed or the library has.
pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let revision = library(w).revision;
    let search = w.the_mut::<Search>();
    if std::mem::take(&mut search.wanted) {
        let end = search.query.text.len();
        search.query.set_selection(0, end);
        tx.focus_when_shown(FIELD, false);
    }
    let words = search.query.text.trim();
    if words.is_empty() {
        search.asked = None;
        search.later.stop();
        return search.found.take().is_some();
    }
    let now = Some((search.query.text.clone(), revision));
    if search.asked != now {
        search.asked = now;
        search.later.set(ms(140), look());
    }
    false
}

async fn look() {
    let (asked, args) = with(|w, _| {
        let search = w.the::<Search>();
        let shelf = library(w).shelf();
        let inside = (shelf != ROOT).then_some(shelf);
        let args = json!({ "query": search.query.text, "options": { "inside": inside, "limit": 80 } });
        (search.asked.clone(), args)
    })
    .await;
    let found = api::call::<Vec<Found>>("search.text", args).await;
    with(move |w, _| {
        // A slow answer must not replace a newer one.
        if w.the::<Search>().asked != asked {
            return;
        }
        match found {
            Ok(found) => w.the_mut::<Search>().found = Some(found),
            Err(error) => w.fail(&error),
        }
    })
    .await;
}

fn field(w: &Window) -> El {
    let t = &w.theme;
    let search = w.the::<Search>();
    let place = library(w).top.as_ref().map(|top| rowmenu::name(&top.title, top.locked));
    let placeholder = place.map_or("Search".into(), |name| format!("Search in “{name}”"));
    let edit = bare_field(t, &search.query, &placeholder)
        .key(FIELD)
        .role("searchbox")
        .label("Search all text")
        .no_window_drag()
        .on_edit(|w: &mut Window| &mut w.the_mut::<Search>().query)
        .on_key_preview(|w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            match event.key {
                Key::Escape => {
                    w.the_mut::<Search>().query.replace_text("");
                    tx.blur();
                }
                Key::Down if w.the::<Search>().found.is_some() => results::enter(w, tx),
                Key::Down => tx.focus(tree::KEY, true),
                _ => return false,
            }
            true
        });
    row()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h(30.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(R2)
        .border(1.0, t.side_line)
        .hover_border(t.line_strong)
        .focus_within_ring(1.0, -1.0, t.accent)
        .no_window_drag()
        .child(glyph("magnifying-glass", 16.0, t.ink_2))
        .child(edit)
}

fn shelf(w: &Window) -> Option<El> {
    let (t, top) = (&w.theme, library(w).top.as_ref()?);
    let on = workspace(w).note() == Some(&top.id);
    let id = top.id.clone();
    let back = icon_button(t, On::Frame, "arrow-left", "Show the whole tree", 16.0, false)
        .key("whole-tree")
        .on_press(|_: &mut Window, _: &mut Tx| attempt(async { library::narrow(ROOT).await }));
    let name = rowmenu::name(&top.title, top.locked);
    let name = row()
        .key("shelf")
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return()
        .grow(1.0)
        .shrink()
        .h(30.0)
        .px(8.0)
        .items_center()
        .radius(R2)
        .fill(if on { t.label } else { Color::TRANSPARENT })
        .hover_fill(if on { t.label } else { t.side_over })
        .on_press(move |w: &mut Window, _: &mut Tx| open(w, &id, Open::from(id.clone(), Where::Here)))
        .child(text(name.to_owned()).font(ui(T3, STRONG)).color(t.ink).truncate().a11y_hidden());
    Some(row().w_full().pl(4.0).pr(8.0).pt(2.0).pb(4.0).gap(2.0).items_center().child(back).child(name))
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let add = icon_button(t, On::Frame, "plus", "Add", 18.0, false)
        .key("add")
        .no_window_drag()
        .on_press(|w: &mut Window, tx: &mut Tx| w.open_menu(At::BelowRight("add".into()), rowmenu::add(w), tx));
    let top = row().w_full().h(STRIP).pl(4.0).pr(8.0).gap(4.0).items_center().window_drag();
    let content = match &w.the::<Search>().found {
        Some(found) => results::view(w, found),
        None => tree::view(w, cx),
    };
    // Lines of the tree have a menu of their own.
    let content = el().key("library-content").w_full().grow(1.0).min_h(0.0).child(content).on_secondary_press(
        |w: &mut Window, at: PointerPress, tx: &mut Tx| {
            if w.the::<Search>().found.is_none() {
                w.open_menu(At::Point(at.x, at.y), rowmenu::add(w), tx);
            }
        },
    );
    col()
        .key("library")
        .role("navigation")
        .label("Library")
        .child(top.child(field(w)).child(add))
        .children(shelf(w))
        .child(content)
        .children(sync_line::view(w))
}

/// Words below each other where a list would be.
pub fn message(w: &Window, words: &str) -> El {
    let style = ui(T3, NORMAL);
    text(words.to_owned()).font(style).color(w.theme.ink_2).wrap()
}
