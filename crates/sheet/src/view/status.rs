//! The line below the grid: why a cell shows an error, and what the selected cells add up to.

use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::words::number;
use rune::{El, LiveRegion, memo, row, text};

use super::cells::WHOLE;
use super::{Scene, key};
use crate::format::show_figure;
use crate::totals::{Totals, totals};

/// Adding up a large selection takes a while, so it is only done when something changed.
pub fn view(s: &Scene) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let (range, active) = (sheet.range(), sheet.selection.active);
    let places = (range.top, range.left, range.bottom, range.right, active.row, active.col);
    let version = (sheet.revision(), places, sheet.entry.is_open(), t.dark, t.accent_name);
    memo(key(id, "status"), version, || line(s))
}

fn line(s: &Scene) -> El {
    let (sheet, t) = (s.sheet, s.t);
    let error = if sheet.entry.is_open() { None } else { sheet.table.value(sheet.selection.active).err() };
    let mut why = row().key("error").role("status").live_region(LiveRegion::Polite).grow(1.0).min_w(0.0).gap(9.0);
    if let Some(error) = error {
        let reason = text(error.reason.to_string()).font(ui(T2, NORMAL)).color(t.ink_2).truncate();
        why = why.child(text(error.code.text()).font(ui(T2, WHOLE)).color(t.bad)).child(reason);
    }
    let range = sheet.range();
    let Totals { count, numbers, sum } = if range.is_cell() { Totals::default() } else { totals(&sheet.table, range) };
    let figure = |name: &'static str, figure: String| {
        let words = |words: String, ink| text(words).font(numeral(T2, NORMAL)).color(ink);
        row().key(name).gap(6.0).child(words(name.into(), t.ink_3)).child(words(figure, t.ink))
    };
    let mut sums = row().key("sums").gap(18.0);
    if count > 0 {
        sums = sums.child(figure("Count", number(count)));
    }
    if numbers > 0 {
        sums = sums.child(figure("Sum", show_figure(sum)));
        sums = sums.child(figure("Average", show_figure(sum / f64::from(numbers))));
    }
    let base = row().w_full().h(28.0).px(16.0).gap(18.0).items_center();
    base.border_sides([1.0, 0.0, 0.0, 0.0], t.line).child(why).child(sums)
}
