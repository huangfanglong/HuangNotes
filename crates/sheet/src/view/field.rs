//! The two fields to type into a cell: over the cell itself, or in the bar. The one over
//! the cell has the focus while the grid is used, so keys, input methods and pasting all
//! reach it. Nothing of it is seen until something is typed.

use huangnotes_base::theme::Theme;
use huangnotes_base::ui::menu::At;
use huangnotes_base::{Id, Window, window};
use rune::{
    ClipboardContent, ClipboardOffer, Cursor, El, InputPress, Key, KeyEvent, Live, PointerEvent, ScrollPos, TextEdit,
    TextStyle, Tx, el, text_input,
};

use super::scroll::BAR;
use super::{Scene, act, cells, field_key, key, menu};
use crate::address::Position;
use crate::clipboard::{Parcel, TYPE};
use crate::entry::Place;
use crate::geometry::{HEAD, PAD, ROW};
use crate::keys::{is_main, press};
use crate::lexer::is_formula;
use crate::measure::style;
use crate::selection::Ground;
use crate::sheet::Sheet;
use crate::typing::label_of;

const HELP: &str = "Arrow keys move between cells and typing replaces what a cell holds. Press F2 to change it. \
                    Press Escape and then Tab to leave the sheet.";
/// An open field keeps this far away from the edge of the window.
const APART: f32 = 4.0;

/// Whether these keys copy the selected cells, or cut them.
fn is_copy(event: &KeyEvent) -> Option<bool> {
    let mods = event.mods;
    match event.key {
        _ if !is_main(event) || mods.alt || mods.shift => None,
        Key::Command('c') | Key::Insert => Some(false),
        Key::Command('x') => Some(true),
        _ => None,
    }
}

/// Handles a key before the field gets it. What it leaves goes to the field and then to the
/// app.
fn on_key(id: Id<Sheet>, place: Place, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let is_open = w.get(id).is_some_and(|sheet| sheet.entry.is_open());
    if !is_open
        && place == Place::Cell
        && let Some(cut) = is_copy(event)
    {
        copy(id, w, cut, tx);
        return true;
    }
    if (is_open || place == Place::Cell) && press_in(id, place, w, event, tx) {
        return true;
    }
    // An empty field takes these from the app, and would even lose the focus over Escape.
    let is_escape = event.key == Key::Escape;
    let goes_back = event.mods.alt && matches!(event.key, Key::Left | Key::Right);
    (is_escape || goes_back) && (window::on_key(w, event, tx) || is_escape)
}

fn press_in(id: Id<Sheet>, place: Place, w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let handled = act(id, w, tx, |sheet| {
        let handled = press(sheet, event);
        if handled && place == Place::Bar && !sheet.entry.is_open() {
            sheet.hand = Some(Place::Cell);
        }
        handled
    });
    handled == Some(true)
}

pub fn copy(id: Id<Sheet>, w: &mut Window, cut: bool, tx: &mut Tx) {
    if let Some(offer) = act(id, w, tx, |sheet| sheet.copy(cut)) {
        let all = ClipboardOffer::new().text(offer.text).html(offer.html).mime(TYPE, offer.parcel.into_bytes());
        tx.copy_formats(all);
    }
}

/// Pastes cells of this app, with their formulas, or else what other programs give.
pub fn paste(id: Id<Sheet>, foreign: Option<(String, String)>, tx: &mut Tx) {
    tx.read_clipboard_format(TYPE, move |w: &mut Window, bytes, tx| {
        if let Some(parcel) = bytes.and_then(|bytes| Parcel::read(&bytes)) {
            act(id, w, tx, |sheet| sheet.paste_parcel(parcel));
        } else if let Some((html, text)) = foreign {
            act(id, w, tx, |sheet| sheet.paste_foreign(&html, &text));
        } else {
            tx.read_clipboard(move |w: &mut Window, content: &ClipboardContent, tx| {
                act(id, w, tx, |sheet| sheet.paste_foreign(content.html().unwrap_or_default(), content.text()));
            });
        }
    });
}

fn focus_changed(id: Id<Sheet>, w: &mut Window, place: Place, on: bool, tx: &mut Tx) {
    let goes_on = [Place::Cell, Place::Bar].iter().any(|place| tx.focused() == Some(&field_key(id, *place)[..]));
    act(id, w, tx, |sheet| {
        if on {
            sheet.focused = true;
            sheet.entry.place = place;
            if place == Place::Bar {
                sheet.begin_in_bar();
            }
            return;
        }
        sheet.focused = false;
        // From one of the two fields to the other, it is still the same entry.
        if !goes_on {
            sheet.commit(false);
        }
    });
}

fn edit_mut(w: &mut Window, id: Id<Sheet>, place: Place) -> Option<&mut TextEdit> {
    let entry = &mut w.get_mut(id)?.entry;
    Some(if place == Place::Cell { &mut entry.over } else { &mut entry.bar })
}

/// One of the two fields, without a place or a box.
pub fn field(s: &Scene, place: Place, font: TextStyle) -> El {
    let Scene { sheet, t, id } = *s;
    let entry = &sheet.entry;
    let edit = if place == Place::Cell { &entry.over } else { &entry.bar };
    let field = text_input(edit, font)
        .key(field_key(id, place))
        .read_only(sheet.is_readonly())
        .return_inserts_newline(true)
        .no_focus_ring()
        .color(t.ink)
        .caret(t.accent, t.selection())
        .on_edit_opt(move |w: &mut Window| edit_mut(w, id, place))
        .on_input_change(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sheet| sheet.typed(place));
        })
        .on_input_press(move |w: &mut Window, _: &InputPress, _: &mut Tx| {
            if let Some(sheet) = w.get_mut(id) {
                sheet.entry.quick = false;
            }
            false
        })
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(id, place, w, event, tx))
        .on_focus_change(move |w: &mut Window, on: bool, tx: &mut Tx| focus_changed(id, w, place, on, tx));
    if is_formula(&edit.text) { field } else { sheet.spelling.mark(field, &edit.text, sheet.near()) }
}

/// Moves the field over a cell along with the grid: both ways, or not across, not down, or
/// not at all where lines are frozen.
#[derive(Clone)]
pub struct Shifts([Live<[f32; 2]>; 4]);

impl Default for Shifts {
    fn default() -> Self {
        Self([(); 4].map(|()| Live::new([0.0; 2])))
    }
}

impl Shifts {
    pub fn follow(&self, at: ScrollPos) {
        let [x, y] = at.offset;
        for (live, shift) in self.0.iter().zip([[-x, -y], [0.0, -y], [-x, 0.0], [0.0, 0.0]]) {
            live.set(shift);
        }
    }

    fn of(&self, frozen_row: bool, frozen_column: bool) -> &Live<[f32; 2]> {
        &self.0[usize::from(frozen_column) + 2 * usize::from(frozen_row)]
    }
}

/// Where the cell that is typed into lies, and which of the edges it holds on to.
struct Spot {
    left: f32,
    top: f32,
    width: f32,
    frozen_row: bool,
    frozen_column: bool,
}

fn spot(sheet: &Sheet) -> Spot {
    let target = sheet.target();
    // Another device may have taken the last rows and columns away.
    let (rows, columns) = sheet.size();
    let Position { row, col } = Position::new(target.row.min(rows - 1), target.col.min(columns - 1));
    Spot {
        left: sheet.head() + sheet.edges().left(col),
        top: HEAD + row as f32 * ROW,
        width: sheet.edges().width(col),
        frozen_row: row < sheet.pinned_rows(),
        frozen_column: col < sheet.pinned_columns(),
    }
}

/// How far the selected cell has to be moved to be in view.
fn way_into_view(sheet: &Sheet) -> (f32, f32) {
    let (spot, port) = (spot(sheet), sheet.port);
    let into = |at: f32, least: f32, most: f32| at.min(most).max(least) - at;
    let left = sheet.head() + sheet.pinned_width();
    let top = HEAD + sheet.pinned_height();
    (
        if spot.frozen_column { 0.0 } else { into(spot.left - port.x, left, port.width - spot.width) },
        if spot.frozen_row { 0.0 } else { into(spot.top - port.y, top, port.height - ROW) },
    )
}

/// The field over a cell. While nothing is typed it lies below the grid, where no press
/// can land in it.
pub fn over(s: &Scene) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let entry = &sheet.entry;
    let is_open = entry.is_open();
    let Spot { left, top, width, frozen_row, frozen_column } = spot(sheet);
    // Frozen lines lie above a field that belongs to a cell below them.
    let edge = (
        if frozen_column { 0.0 } else { sheet.head() + sheet.pinned_width() },
        if frozen_row { 0.0 } else { HEAD + sheet.pinned_height() },
    );
    let room = sheet.port.width - left - APART + if frozen_column { 0.0 } else { sheet.port.x };
    let is_bold = sheet.table.cell(sheet.target()).is_some_and(|cell| cell.bold);
    let label = match entry.cell {
        Some(cell) => format!("Text of {}", cell.name()),
        None => label_of(&sheet.selection),
    };
    let field = field(s, Place::Cell, style(is_bold))
        .label(label)
        .description_static(HELP)
        .controls(key(id, "cells"))
        .px(PAD)
        .min_h(ROW - 1.0)
        .min_w(width - 1.0)
        .max_w(if is_open { room.max(width) } else { width - 1.0 })
        .w_fit();
    let field = if is_open {
        opened(field, t).wheel_scrolls(key(id, "cells")).on_layout_tx(
            move |w: &mut Window, [_, _, _, height]: [f32; 4], tx: &mut Tx| {
                if act(id, w, tx, |sheet| sheet.reveal_lines(height)) != Some(true) {
                    tx.live_only();
                }
            },
        )
    } else {
        field
            .active_descendant(cells::path_of(id, sheet, sheet.selection.active))
            .on_input_paste(move |w: &mut Window, content: &ClipboardContent, tx: &mut Tx| {
                let is_readonly = w.get(id).is_none_or(Sheet::is_readonly);
                let foreign = (content.html().unwrap_or_default().to_owned(), content.text().to_owned());
                if !is_readonly {
                    paste(id, Some(foreign), tx);
                }
                true
            })
            .on_secondary_press_local(move |w: &mut Window, p: PointerEvent, tx: &mut Tx| {
                let Some((x, y)) = w.get(id).map(way_into_view) else { return };
                menu::open(id, w, At::Point(p.window_x + x, p.window_y + y), tx);
            })
    };
    // Rune doesn't say that an input method has begun to write, but it draws the field anew.
    let composing = (!is_open && entry.over.is_composing()).then(|| {
        el().key("composing").on_mount(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sheet| sheet.begin(Some(""), true));
        })
    });
    let holder = el()
        .key("spot")
        .absolute(left - edge.0, top - edge.1)
        .live_offset(sheet.shifts.of(frozen_row, frozen_column))
        .child(field)
        .children(composing);
    el().key("floor")
        .pin(Some(edge.0), Some(edge.1), Some(BAR), Some(BAR))
        .clip_soft(0.0)
        .paint_order(if is_open { 1 } else { -1 })
        .child(holder)
}

fn opened(field: El, t: &Theme) -> El {
    field.fill(t.page).outline(2.0, 0.0, t.accent).cursor(Cursor::Text)
}
