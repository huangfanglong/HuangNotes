//! The grid. Only the rows and columns in view are drawn. Names and frozen lines hold on to
//! the edges of the window, so Rune moves them with the rest without a new view. That
//! splits the grid into up to four panes, which each show their cells and outlines.

use std::ops::Range as Lines;

use huangnotes_base::ui::menu::At;
use huangnotes_base::{Id, Window};
use rune::{Cursor, Drag, El, Phase, PointerEvent, ScrollPos, Tx, el};

use super::marks::{Mark, Pane, all, handle_place, outlines};
use super::scroll::{BAR, Way};
use super::{Scene, act, cells, field, key, menu};
use crate::address::{Axis, column_name};
use crate::geometry::HEAD;
use crate::pointer::Moment;
use crate::selection::Ground;
use crate::sheet::{Port, Sheet};

pub fn view(s: &Scene) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let across = sheet.bars.bar(t, &key(id, "cells"), Way::Across).key("scroll-x");
    let down = sheet.bars.bar(t, &key(id, "cells"), Way::Down).key("scroll-y");
    let window = el()
        .key(key(id, "cells"))
        .pin(Some(0.0), Some(0.0), Some(BAR), Some(BAR))
        .scroll_xy()
        .cursor(Cursor::Cell)
        // The field over the cells keeps the keys.
        .preserve_focus_on_press(true)
        // A finger scrolls down by itself, and sideways through the drag.
        .touch_drag_axis(true)
        .on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
            let begin = |sheet: &mut Sheet, now: Moment| sheet.press_cells(now);
            drag(id, w, d, tx, |_| Some([0.0; 2]), begin);
        })
        .on_secondary_press_local(move |w: &mut Window, p: PointerEvent, tx: &mut Tx| {
            act(id, w, tx, |sheet| {
                sheet.finish();
                sheet.aim(p.x, p.y);
            });
            menu::open(id, w, At::Point(p.window_x, p.window_y), tx);
        })
        .on_scroll_offset({
            let (bars, shifts) = (sheet.bars.clone(), sheet.shifts.clone());
            move |at: ScrollPos| {
                bars.follow(at);
                shifts.follow(at);
            }
        })
        .on_scroll_offset_state(move |w: &mut Window, at: ScrollPos, tx: &mut Tx| scrolled(id, w, at, tx))
        .child(canvas(s));
    el().key("grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(window)
        .child(across.pin(Some(0.0), None, Some(BAR), Some(0.0)).h(BAR))
        .child(down.pin(None, Some(0.0), Some(0.0), Some(BAR)).w(BAR))
        .child(field::over(s))
}

/// Tells the sheet what of it is in view. Most steps show no other rows and need no new view.
fn scrolled(id: Id<Sheet>, w: &mut Window, at: ScrollPos, tx: &mut Tx) {
    let changed = act(id, w, tx, |sheet| {
        let before = sheet.drawn();
        let [mut x, mut y] = at.offset;
        sheet.told = (x, y);
        // A grid that comes back on screen begins at its first cell. It goes on where it was.
        if !std::mem::replace(&mut sheet.mounted, true) {
            (x, y) = (sheet.port.x, sheet.port.y);
        }
        sheet.scrolled(Port { x, y, width: at.viewport[0], height: at.viewport[1] });
        sheet.drawn() != before || sheet.entry.is_open()
    });
    if changed != Some(true) {
        tx.live_only();
    }
}

/// Follows a press, which begins at a place of the grid's window. `origin` is where in
/// that window the pressed element lies.
fn drag(
    id: Id<Sheet>,
    w: &mut Window,
    d: &mut Drag,
    tx: &mut Tx,
    origin: impl FnOnce(&Sheet) -> Option<[f32; 2]>,
    begin: impl FnOnce(&mut Sheet, Moment),
) {
    let [x, y] = d.window_point();
    if d.phase == Phase::Down {
        let Some([left, top]) = w.get(id).and_then(origin) else { return };
        d.set_data_xy([x - d.x - left, y - d.y - top]);
    }
    let (again, mods) = (tx.drag_repeat(), tx.mods());
    let [left, top] = d.data_xy();
    let now = Moment {
        x: x - left,
        y: y - top,
        way: (d.dx, d.dy),
        shift: d.press_mods().shift,
        main: mods.cmd || mods.ctrl,
        touch: d.touch(),
        clicks: d.clicks,
    };
    let goes_on = act(id, w, tx, |sheet| {
        match d.phase {
            Phase::Down => begin(sheet, now),
            Phase::Move => sheet.pull(now, again),
            Phase::Up => sheet.release(!d.cancelled()),
        }
        sheet.pull.scrolling
    });
    if goes_on == Some(true) {
        tx.drag_repeat_next_frame();
    }
}

fn canvas(s: &Scene) -> El {
    let Scene { sheet, t, .. } = *s;
    let ((rows, columns), (width, height)) = (sheet.size(), sheet.full_size());
    let (pinned_rows, pinned_columns) = (sheet.pinned_rows(), sheet.pinned_columns());
    let (side_width, top_height) = (sheet.head() + sheet.pinned_width(), HEAD + sheet.pinned_height());
    let (is_split, is_cut) = (pinned_columns > 0, pinned_rows > 0);
    let frozen_rows = 0..pinned_rows;
    let (drawn_rows, drawn_columns) = (sheet.drawn_rows(), sheet.drawn_columns());
    let marks = all(sheet);
    let marks = |pane: Pane| marks_in(s, &marks, pane);
    let scrolled = |pane: Pane, rows: &Lines<i32>| -> Vec<El> {
        let row = |row: i32| cells::row(s, pane, row, drawn_columns.clone(), width);
        // For who listens to the grid, a row is one, though its frozen cells lie elsewhere.
        rows.clone().map(|i| row(i).role("row").row_index(i as usize + 1)).collect()
    };
    let frozen = |pane: Pane, rows: &Lines<i32>| -> Vec<El> {
        let rows = if is_split { rows.clone() } else { 0..0 };
        rows.map(|row| cells::row(s, pane, row, 0..pinned_columns, side_width)).collect()
    };
    let numbers = |rows: &Lines<i32>| -> Vec<El> { rows.clone().map(|row| cells::number(s, row)).collect() };
    let across = || el().absolute(0.0, top_height - 1.0).h(1.0).fill(t.line_strong);
    let down = |height: f32| el().absolute(side_width - 1.0, 0.0).size(1.0, height).fill(t.line_strong);

    let side = el()
        .key("side")
        .absolute(0.0, 0.0)
        .size(side_width, height)
        .sticky_left(0.0)
        .children(frozen(Pane::Side, &drawn_rows))
        .children(numbers(&drawn_rows))
        .children(is_split.then(|| down(height)))
        .children(marks(Pane::Side));
    let corner = el()
        .key("corner")
        .absolute(0.0, 0.0)
        .size(side_width, top_height)
        .sticky_left(0.0)
        .children(frozen(Pane::Corner, &frozen_rows))
        .children(numbers(&frozen_rows))
        .child(names(s, &(0..pinned_columns), side_width))
        .child(cells::name(t, String::new(), false, false, sheet.head()).absolute(0.0, 0.0))
        .children(is_split.then(|| down(top_height)))
        .children(marks(Pane::Corner))
        .children(is_cut.then(|| across().w(side_width)));
    let top = el()
        .key("top")
        .absolute(0.0, 0.0)
        .size(width, top_height)
        .fill(t.page)
        .sticky_top(0.0)
        .children(scrolled(Pane::Top, &frozen_rows))
        .child(names(s, &drawn_columns, width))
        .children(marks(Pane::Top))
        .children(is_cut.then(|| across().w(width)))
        .child(corner);

    el().key("canvas")
        .role("grid")
        .label("Cells")
        .row_count(rows as usize)
        .column_count(columns as usize)
        .read_only(sheet.is_readonly())
        .multiselectable(true)
        .size(width, height)
        .fill(t.page)
        .children(scrolled(Pane::Body, &drawn_rows))
        .children(marks(Pane::Body))
        .child(side)
        .child(top)
}

fn marks_in(s: &Scene, marks: &[Mark], pane: Pane) -> Vec<El> {
    let id = s.id;
    outlines(s, marks, pane, move |handle| {
        handle.cursor(Cursor::Crosshair).touch_drags_at_once().on_drag(
            move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
                drag(id, w, d, tx, handle_place, |sheet, now| sheet.press_handle(now));
            },
        )
    })
}

/// The names of columns, with an edge after each that makes it wider.
fn names(s: &Scene, cols: &Lines<i32>, pane_width: f32) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let (range, edges, head) = (sheet.range(), sheet.edges(), sheet.head());
    let name = |col: i32| {
        let is_chosen = (range.left..=range.right).contains(&col);
        let is_whole = is_chosen && sheet.selection.has_whole(Axis::Col);
        cells::name(t, column_name(col), is_chosen, is_whole, edges.width(col))
            .key(format!("name-{}", column_name(col)))
            .role("columnheader")
            .column_index(col as usize + 1)
            .absolute(head + edges.left(col), 0.0)
    };
    let last = sheet.size().1 - 1;
    let edge = |col: i32| {
        // At the end of the sheet nothing may stick out.
        let left = edges.right(col) - if col == last { 7.0 } else { 3.0 };
        el().key(format!("edge-{}", column_name(col)))
            .absolute(head + left, 0.0)
            .size(7.0, HEAD)
            .cursor(Cursor::ResizeColumn)
            .touch_drags_at_once()
            .hover_group()
            .on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
                drag(id, w, d, tx, |_| Some([0.0; 2]), |sheet, now| sheet.press_edge(col, now));
            })
            .child(el().absolute(2.0, 0.0).size(3.0, HEAD).group_fill(t.accent))
    };
    let edges_of = |cols: &Lines<i32>| if sheet.is_readonly() { 0..0 } else { cols.clone() };
    el().key("names")
        .role("row")
        .absolute(0.0, 0.0)
        .size(pane_width, HEAD)
        .fill(t.panel)
        .children(cols.clone().map(name))
        .children(edges_of(cols).map(edge))
}
