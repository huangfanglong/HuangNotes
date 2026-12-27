//! What a search has found, in place of the tree.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, STRONG, T1, T2, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::types::{Found, Kind};
use huangnotes_base::ui::R1;
use rune::{Color, El, Key, KeyEvent, Span, Tx, col, row, text};

use crate::icons::found_icon;
use crate::rowmenu;
use crate::state::workspace::{Open, Where, open, workspace};
use crate::views::parts::{pieces, pressable, scroller, way};
use crate::views::sidebar::{FIELD, Search};

fn key(id: &str) -> String {
    format!("found-{id}")
}

/// Goes from the field to the first one.
pub fn enter(w: &mut Window, tx: &mut Tx) {
    if let Some(first) = w.the::<Search>().found.as_ref().and_then(|found| found.first()) {
        tx.focus(key(&first.id), true);
    }
}

/// Goes from one to the next with the arrows, and from the first back to the field.
fn step(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(found) = &w.the::<Search>().found else { return false };
    let Some(at) = found.iter().position(|note| tx.focused() == Some(&key(&note.id))) else { return false };
    match event.key {
        Key::Down => {
            if let Some(next) = found.get(at + 1) {
                tx.focus(key(&next.id), true);
            }
        }
        Key::Up if at == 0 => tx.focus(FIELD, true),
        Key::Up => tx.focus(key(&found[at - 1].id), true),
        _ => return false,
    }
    true
}

fn one(w: &Window, note: &Found) -> El {
    let t = &w.theme;
    let current = workspace(w).note() == Some(&note.id);
    let title = rowmenu::name(&note.title, false);
    // Only a text has words to go to.
    let word = note.excerpt.iter().find(|piece| piece.hit && note.kind == Kind::Text).map(|piece| piece.text.clone());
    let head = row()
        .w_full()
        .gap(6.0)
        .items_center()
        .child(glyph(&found_icon(note), 15.0, t.ink))
        .child(text(title.to_owned()).font(ui(T3, STRONG)).color(t.ink).truncate().a11y_hidden());
    let quiet = if current { t.ink } else { t.ink_2 };
    let path = (!note.path.is_empty()).then(|| text(way(&note.path)).font(ui(T1, NORMAL)).color(quiet).truncate());
    let excerpt = (!note.excerpt.is_empty()).then(|| {
        let hit = |span: Span| Span { weight: Some(700.0), underline: Some(t.ink), ..span };
        pieces(&note.excerpt, ui(T2, NORMAL), t.ink, hit).max_lines(3)
    });
    let id = note.id.clone();
    let line = pressable(title).key(key(&note.id)).w_full().px(10.0).pt(8.0).pb(9.0).radius(R1).fill(if current {
        t.label
    } else {
        Color::TRANSPARENT
    });
    let line = if current { line } else { line.hover_fill(t.side_over) };
    line.child(col().w_full().shrink().gap(2.0).child(head).children(path).children(excerpt))
        .on_press(move |w: &mut Window, tx: &mut Tx| open(w, &id, Open::at(Where::of(tx.mods())).jump(word.clone())))
}

pub fn view(w: &Window, found: &[Found]) -> El {
    let mut list = col().w_full().px(8.0).pb(24.0).children(found.iter().map(|note| one(w, note)));
    if found.is_empty() {
        let words = format!(
            "Nothing contains “{}”. Put words in quotes to find an exact phrase, or write tag:name for a tag.",
            w.the::<Search>().query.text.trim()
        );
        let style = rune::tok::TextStyle { line_height: T2 * 1.55, ..ui(T2, NORMAL) };
        list = list.child(text(words).font(style).color(w.theme.ink_2).wrap().padding(10.0));
    }
    scroller(&w.theme, "results", list).on_key(step)
}
