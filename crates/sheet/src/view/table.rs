//! The small table that stands for a sheet in other notes.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, T2, ui};
use rune::{El, child_path, col, el, row, text};
use serde_json::Value;

use super::scroll::{Bars, Way};
use crate::measure::width;
use crate::preview::texts;

/// The most rows and columns that notes show.
const ROWS: i32 = 10;
const COLUMNS: i32 = 8;
/// A column is at least and at most so wide, with the space beside its text.
const NARROWEST: f32 = 72.0;
const WIDEST: f32 = 220.0;
const BESIDE: f32 = 12.0;

/// The upper left part of a sheet, without its tools. It is as wide as it is let.
pub fn preview(content: &Value, w: &Window) -> El {
    preview_rows(content, ROWS, w)
}

/// The same with more or fewer rows, as for an older version of a note.
pub fn preview_rows(content: &Value, most: i32, w: &Window) -> El {
    let t = &w.theme;
    let rows = texts(content, most, COLUMNS);
    let count = rows.first().map_or(0, Vec::len);
    let wide = |col: usize| {
        let widest = rows.iter().map(|row| width(&row[col], false)).fold(0.0, f32::max);
        (widest.ceil() + 2.0 * BESIDE).clamp(NARROWEST, WIDEST)
    };
    let widths: Vec<f32> = (0..count).map(wide).collect();
    let cell = |(words, wide): (&String, &f32)| {
        let words = text(words.clone()).font(ui(T2, NORMAL)).color(t.ink).min_w(0.0).truncate();
        // What room is left goes to all columns in proportion to their width.
        el().grow(*wide).flex_basis(*wide).min_w(*wide).px(BESIDE).py(4.0).child(words)
    };
    let line = |cells: &Vec<String>| {
        let base = row().role("row").w_full().pt(1.0).border_sides([1.0, 0.0, 0.0, 0.0], t.line);
        base.children(cells.iter().zip(&widths).map(cell))
    };
    let table = col().key("table").role("table").w(widths.iter().sum()).min_w_frac(1.0).children(rows.iter().map(line));
    let (bars, t) = (Bars::default(), *t);
    let own = bars.clone();
    let shown = row().key("preview").w_full().scroll_x().on_scroll_offset(move |at| own.follow(at)).child(table);
    // Several may stand on a page, so the bar goes by the whole path of its table.
    col().w_full().child(shown).bind_path(move |path, own| {
        let bar = bars.bar(&t, &child_path(path, "preview"), Way::Across).key("scroll");
        own.child(bar.w_full().live_height(bars.room(Way::Across)));
    })
}
