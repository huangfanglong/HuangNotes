//! A sheet on the page: the bar with what a cell holds, the grid, and a line with totals.

mod bar;
mod cells;
mod field;
mod grid;
mod marks;
mod menu;
mod status;
mod table;

use huangnotes_base::tasks;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::bars as scroll;
use huangnotes_base::{Id, Window, with};
use rune::{Cx, El, Tx, col, el};

use crate::dates::until_tomorrow;
use crate::entry::Place;
use crate::sheet::Sheet;

pub use field::Shifts;
pub use huangnotes_base::ui::bars::Bars;
pub use table::{preview, preview_rows};

/// Whether fields underline words that the system doesn't know. They do unless the window
/// has one of these that says otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spelling(pub bool);

/// What every part of the view needs.
#[derive(Clone, Copy)]
struct Scene<'a> {
    sheet: &'a Sheet,
    t: &'a Theme,
    id: Id<Sheet>,
    spelling: bool,
}

/// The name of a part in the window, where another sheet may stand beside this one.
fn key(id: Id<Sheet>, part: &str) -> String {
    format!("{part}-{}", id.number())
}

fn field_key(id: Id<Sheet>, place: Place) -> String {
    key(id, if place == Place::Cell { "cell-field" } else { "bar-field" })
}

pub fn view(id: Id<Sheet>, w: &Window, _: &mut Cx<Window>) -> El {
    let Some(sheet) = w.get(id) else { return el() };
    let spelling = !w.has::<Spelling>() || w.the::<Spelling>().0;
    let scene = Scene { sheet, t: &w.theme, id, spelling };
    col()
        .key(key(id, "sheet"))
        .role("group")
        .label("Sheet")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .fill(w.theme.page)
        // Cells don't glide to their places.
        .instant_changes()
        .on_mount(move |w: &mut Window, _: &mut Tx| watch(id, w))
        .on_unmount(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sheet| {
                sheet.finish();
                sheet.mounted = false;
            });
        })
        .child(bar::view(&scene))
        .child(grid::view(&scene))
        .child(status::view(&scene))
}

/// Gives the keys to the cells.
pub fn enter(id: Id<Sheet>, tx: &mut Tx) {
    tx.focus_when_shown(field_key(id, Place::Cell), false);
}

/// Does something with the sheet. Then the fields show it, and the focus and the scrolled
/// grid follow.
fn act<R>(id: Id<Sheet>, w: &mut Window, tx: &mut Tx, work: impl FnOnce(&mut Sheet) -> R) -> Option<R> {
    let sheet = w.get_mut(id)?;
    sheet.new_day();
    let result = work(sheet);
    sheet.sync();
    if let Some(place) = sheet.hand.take() {
        tx.focus(field_key(id, place), false);
    }
    let place = (sheet.port.x, sheet.port.y);
    if sheet.told != place {
        sheet.told = place;
        tx.scroll_to_instant(key(id, "cells"), place.0, place.1);
    }
    Some(result)
}

/// Formulas with today's date move on at midnight.
fn watch(id: Id<Sheet>, w: &mut Window) {
    let Some(sheet) = w.get_mut(id).filter(|sheet| !sheet.watched) else { return };
    sheet.watched = true;
    tasks::spawn(async move {
        loop {
            tasks::sleep(until_tomorrow()).await;
            if !with(move |w, _| w.get_mut(id).map(Sheet::new_day).is_some()).await {
                break;
            }
        }
    });
}
