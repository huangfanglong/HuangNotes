//! Notes that are shown inside a text: their name, and what a sheet or a drawing looks
//! like. This is also where texts reach the rest of the app.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use huangnotes_base::fonts::{FIRM, NORMAL, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::spawn;
use huangnotes_base::types::{Changes, FileInfo, Kind, Note, Row};
use huangnotes_base::{Window, api, with};
use huangnotes_editor::host::{Host, Later, Place};
use rune::{El, Tx, col, el, row, text};
use serde_json::json;

use crate::editors;
use crate::files::{self, MEDIA};
use crate::icons::{found_icon, list_icon};
use crate::rowmenu;
use crate::state::library::{NewNote, ROOT};
use crate::state::workspace::{Open, Where, open};

/// How high the line with the name is.
const HEAD: f32 = 38.0;

/// How many stay in memory, also when nobody looks at them any more.
const MOST: usize = 60;

enum State {
    Asked,
    /// It isn't in the library any more.
    Gone,
    Here(Rc<Note>),
}

struct Embed {
    state: State,
    /// How high it was when it was drawn last, and how wide.
    high: Option<(f32, f32)>,
    used: u64,
}

/// All notes that a text shows.
#[derive(Default)]
pub struct Embeds {
    all: RefCell<HashMap<String, Embed>>,
    turn: std::cell::Cell<u64>,
}

fn load(id: String) {
    spawn(async move {
        let note = api::call::<Note>("note.get", json!({ "id": id })).await;
        with(move |w, _| {
            if let Some(embed) = w.the_mut::<Embeds>().all.get_mut().get_mut(&id) {
                embed.state = match note {
                    Ok(note) => State::Here(Rc::new(note)),
                    Err(_) => State::Gone,
                };
            }
        })
        .await;
    });
}

/// Reads those again that have changed.
pub fn follow(w: &mut Window, changes: &Changes) {
    let changed = |id: &String| changes.everything || changes.notes.contains(id) || changes.content.contains_key(id);
    w.the_mut::<Embeds>().all.get_mut().keys().filter(|id| changed(id)).cloned().for_each(load);
}

fn height(w: &Window, id: &str, _: f32) -> f32 {
    let all = w.the::<Embeds>().all.borrow();
    let Some(embed) = all.get(id) else { return HEAD };
    let drawn = |note: &Note| matches!(note.kind, Kind::Sheet | Kind::Mindmap | Kind::Sketch) && note.content.is_some();
    match (&embed.high, &embed.state) {
        (Some((_, high)), _) => *high,
        (None, State::Here(note)) if drawn(note) => HEAD + 200.0,
        _ => HEAD,
    }
}

fn show(w: &Window, id: &str, width: f32) -> El {
    let embeds = w.the::<Embeds>();
    let mut all = embeds.all.borrow_mut();
    embeds.turn.set(embeds.turn.get() + 1);
    if all.len() > MOST && !all.contains_key(id) {
        let mut used: Vec<u64> = all.values().map(|embed| embed.used).collect();
        used.sort_unstable();
        let limit = used[all.len() / 2];
        all.retain(|_, embed| embed.used >= limit);
    }
    let embed = all.entry(id.to_owned()).or_insert_with(|| {
        load(id.to_owned());
        Embed { state: State::Asked, high: None, used: 0 }
    });
    embed.used = embeds.turn.get();
    let (t, key, own) = (&w.theme, format!("embed-{id}"), id.to_owned());
    let content = match &embed.state {
        State::Asked => el().h(HEAD),
        State::Gone => {
            let words = text("The note that was shown here is gone.").font(ui(T3, NORMAL)).color(t.ink_3);
            el().px(12.0).py(10.0).child(words)
        }
        State::Here(note) => {
            let (note, version) =
                (note.clone(), (note.hash.clone(), note.title.clone(), t.dark, t.accent_name, width.to_bits()));
            rune::memo(format!("{key}-shown"), version, || shown(w, &note))
        }
    };
    let base = col().key(key).w(width).child(content);
    base.on_drawn_layout_tx(move |w: &mut Window, [.., wide, high], tx: &mut Tx| {
        let known = w.the_mut::<Embeds>().all.get_mut().get_mut(&own);
        let same = known.is_none_or(|embed| {
            let new = Some((wide, high));
            std::mem::replace(&mut embed.high, new) == new
        });
        if same {
            tx.live_only();
        }
    })
}

fn shown(w: &Window, note: &Rc<Note>) -> El {
    let (t, id) = (&w.theme, note.id.clone());
    let icon = list_icon(note.kind, note.meta.icon(), false);
    let name = if note.locked { "Protected note" } else { rowmenu::name(&note.title, false) };
    let head = row()
        .key("embed-open")
        .role("button")
        .label(format!("Open {name}"))
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(HEAD)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .hover_fill(t.panel)
        .child(glyph(&icon, 16.0, t.ink_2))
        .child(text(name.to_owned()).font(ui(T3, FIRM)).color(t.ink_2).truncate().grow(1.0).a11y_hidden())
        .child(glyph("arrow-square-out", 14.0, t.ink_2))
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            let place = if tx.mods().alt { Where::Here } else { Where::Beside };
            open(w, &id, Open::at(place));
        });
    let picture = note.content.as_ref().map(|content| editors::preview(w, note.kind, content, &note.title));
    col()
        .w_full()
        .child(head)
        .children(picture.filter(|_| matches!(note.kind, Kind::Sheet | Kind::Mindmap | Kind::Sketch)))
}

/// New people and places go next to the book's other notes, or to where the text is.
async fn shelf_for(id: &str) -> String {
    let Ok(note) = api::call::<Note>("note.get", json!({ "id": id })).await else { return ROOT.into() };
    let path = note.places.into_iter().next().unwrap_or_default();
    let Some(book) = path.iter().find(|crumb| crumb.kind == Kind::Book) else {
        return path.last().map_or(ROOT.into(), |crumb| crumb.id.clone());
    };
    let rows: Vec<Row> = api::call("tree.children", json!({ "parent": book.id })).await.unwrap_or_default();
    rows.into_iter().find(|row| row.outside && row.has_children).map_or(book.id.clone(), |row| row.id)
}

/// Shows why something didn't work, and goes on without it.
async fn told<T: 'static>(answer: huangnotes_base::api::Result<T>) -> Option<T> {
    match answer {
        Ok(answer) => Some(answer),
        Err(error) => {
            with(move |w, _| w.fail(&error)).await;
            None
        }
    }
}

fn create(own: &str, place: Place, kind: Kind, title: &str) -> Later<Option<String>> {
    let (own, title) = (own.to_owned(), title.to_owned());
    Box::pin(async move {
        let parent = if place == Place::Inside { own } else { shelf_for(&own).await };
        told(NewNote::new(&parent, kind, title).meta("include", false).create().await).await
    })
}

fn choose(several: bool) -> Later<Vec<FileInfo>> {
    Box::pin(async move { told(files::add_media(&MEDIA, several).await).await.unwrap_or_default() })
}

/// What a text can ask the app to do.
pub fn host() -> Host {
    Host {
        open: |w, note, beside, _| open(w, note, Open::at(if beside { Where::Beside } else { Where::Here })),
        create,
        choose,
        icon: found_icon,
        show,
        height,
    }
}
