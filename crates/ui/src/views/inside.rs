//! The notes inside one, below its text.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::types::Row;
use huangnotes_base::ui::menu::At;
use huangnotes_base::ui::{self as controls, On, R2, icon_button, line};
use huangnotes_base::words::plural;
use rune::{El, PointerPress, Tx, col, row, text};

use crate::icons::row_icon;
use crate::rowmenu;
use crate::state::library::library;
use crate::state::workspace::{Open, Where, open, workspace};
use crate::views::parts::{group_heading, pressable};

/// A folder of thousands is for the tree, which draws only what is in view.
const MOST: usize = 200;

fn one(w: &Window, row_: &Row, line: &str, width: f32) -> El {
    let t = &w.theme;
    let name = rowmenu::name(&row_.title, row_.locked);
    let (row_, key) = (row_.clone(), format!("{line}/{}", row_.id));
    let opens = |place: fn(rune::Mods) -> Where| {
        let (id, key) = (row_.id.clone(), key.clone());
        move |w: &mut Window, tx: &mut Tx| open(w, &id, Open::from(key.clone(), place(tx.mods())))
    };
    pressable(name)
        .key(format!("inside-{}", row_.id))
        .w(width)
        .h(36.0)
        .px(10.0)
        .gap(10.0)
        .radius(R2)
        .hover_fill(t.panel)
        .on_press(opens(Where::of))
        .on_middle_press(opens(Where::of_middle))
        .on_secondary_press({
            let (row_, key) = (row_.clone(), key.clone());
            move |w: &mut Window, at: PointerPress, tx: &mut Tx| {
                let (id, from) = (row_.id.clone(), key.clone());
                let rename = move |w: &mut Window, _: &mut Tx| open(w, &id, Open::from(from.clone(), Where::Here));
                let entries = rowmenu::row(w, &row_, &key, rename);
                w.open_menu(At::Point(at.x, at.y), entries, tx);
            }
        })
        .child(glyph(&row_icon(&row_), 18.0, t.ink_3))
        .child(text(name.to_owned()).font(ui(T3, NORMAL)).color(t.ink).truncate().a11y_hidden())
}

/// `width` is that of the text above.
pub fn view(w: &Window, id: &str, width: f32) -> El {
    let t = &w.theme;
    let rows = library(w).children(id).cloned().unwrap_or_default();
    let line_ = workspace(w).selected().unwrap_or(id).to_owned();
    let (parent, line_key) = (id.to_owned(), line_.clone());
    let add = icon_button(t, On::Page, "plus", "New note inside", 16.0, false).key("new-inside");
    let add = add.on_press(move |w: &mut Window, tx: &mut Tx| {
        let in_book = library(w).in_book(&format!("{line_key}/"));
        w.open_menu(At::BelowRight("new-inside".into()), rowmenu::kinds(&parent, None, in_book), tx);
    });
    let head = row()
        .w_full()
        .pt(6.0)
        .pb(4.0)
        .items_center()
        .justify_between()
        .child(group_heading(t, &format!("{} inside", plural(rows.len() as u64, "note"))))
        .child(add);
    // As many columns as fit, a little wider than the text so that the icons stand below
    // its edge.
    let (gap, wide) = (14.0, width + 20.0);
    let columns = ((wide + gap) / (230f32.min(width) + gap)).floor().max(1.0);
    let column = ((wide - gap * (columns - 1.0)) / columns).floor();
    let lines = rows
        .chunks(columns as usize)
        .take(MOST.div_ceil(columns as usize))
        .map(|chunk| row().gap(gap).children(chunk.iter().map(|one_| one(w, one_, &line_, column))));
    let list = col().role("list").ml(-10.0).w(wide).children(lines);
    let more = (rows.len() > MOST)
        .then(|| controls::quiet(t, &format!("The other {} are in the tree.", rows.len() - MOST)).pt(8.0));
    col()
        .key("inside")
        .role("region")
        .label("Notes inside this one")
        .w_full()
        .child(line(t))
        .child(head)
        .child(list)
        .children(more)
}
