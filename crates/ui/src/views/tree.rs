//! The tree of notes. Only the lines in view are drawn, so its size doesn't matter.

use std::time::Duration;

use huangnotes_base::fonts::{FIRM, NORMAL, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::Timer;
use huangnotes_base::types::{Kind, Place, Row};
use huangnotes_base::ui::bars::{BAR, beside};
use huangnotes_base::ui::menu::{At, Entry};
use huangnotes_base::ui::{On, Plain, QUICK, R1, icon_button, icon_text_button, status_mark};
use huangnotes_base::{Window, api, attempt};
use rune::tok::TextStyle;
use rune::{
    Color, Cx, DragPayload, El, GrowthSpec, Key, KeyEvent, PayloadHover, PointerPress, ScrollSpec, TextEdit, Tx, col,
    el, row, text,
};
use serde_json::json;

use crate::commands::create;
use crate::icons::row_icon;
use crate::rowmenu;
use crate::state::library::{self, Line, ROOT, library};
use crate::state::workspace::{Open, Where, open, workspace};
use crate::views::sidebar::message;

/// Every line has this height.
const LINE: f32 = 30.0;
pub const KEY: &str = "tree-lines";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Before,
    Inside,
    After,
}

/// What somebody does in the tree.
#[derive(Default)]
pub struct Tree {
    /// The line the keys are at. Without one it is that of the open note.
    cursor: Option<String>,
    renaming: Option<(String, TextEdit)>,
    /// Where something that is dragged would go.
    drop: Option<(String, Side)>,
    /// Opens a line on which something is held for a while.
    opening: Timer,
    /// The line that was brought into view last.
    shown: Option<String>,
    height: f32,
}

/// Notes that are dragged out of the tree. Editors take them as links.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    pub key: String,
    pub row: Row,
}

/// The notes in something that is dragged, for the editors that take them.
pub fn carried(payload: &DragPayload) -> Vec<String> {
    payload.downcast_ref::<Carried>().map(|what| what.row.id.clone()).into_iter().collect()
}

fn line_key(key: &str) -> String {
    format!("line-{key}")
}

fn lines(w: &Window) -> std::rc::Rc<[Line]> {
    let library = library(w);
    library.lines(library.shelf())
}

fn find(w: &Window, key: &str) -> Option<Line> {
    lines(w).iter().find(|line| line.key == key).cloned()
}

/// Brings the open note into view, but leaves the tree alone while it is used.
pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let top = library(w).shelf().to_owned();
    if !library(w).has(&top) && library(w).has(ROOT) {
        attempt(library::load(vec![top]));
    }
    let used = tx.focus_within(KEY);
    let menu = w.menu.is_some();
    let selected = workspace(w).selected().map(str::to_owned);
    let tree = w.the_mut::<Tree>();
    let mut changed = false;
    if !used && !menu {
        // The line that was marked for its menu.
        changed = tree.cursor.take().is_some();
    }
    if selected != tree.shown && !used {
        let there = selected.as_ref().is_some_and(|key| find(w, key).is_some());
        if there || selected.is_none() {
            if let Some(key) = &selected {
                tx.scroll_into_view_in(KEY, line_key(key));
            }
            w.the_mut::<Tree>().shown = selected;
        }
    }
    changed
}

fn active(w: &Window) -> Option<&str> {
    w.the::<Tree>().cursor.as_deref().or(workspace(w).selected())
}

fn toggle(line: &Line) {
    let (key, open) = (line.key.clone(), !line.open);
    attempt(async move { library::unfold(&key, open).await });
}

fn open_line(w: &mut Window, line: &Line, place: Where) {
    w.the_mut::<Tree>().cursor = None;
    open(w, &line.row.id, Open::from(line.key.clone(), place));
}

fn start_rename(w: &mut Window, key: &str, tx: &mut Tx) {
    let Some(line) = find(w, key).filter(|line| !line.row.locked) else { return };
    let mut edit = TextEdit::new(line.row.title.clone());
    edit.set_selection(0, line.row.title.len());
    w.the_mut::<Tree>().renaming = Some((line.key, edit));
    tx.focus_when_shown("tree-name", false);
}

fn finish_rename(w: &mut Window, keep: bool, tx: &mut Tx) {
    let Some((key, edit)) = w.the_mut::<Tree>().renaming.take() else { return };
    tx.focus(KEY, false);
    let Some(line) = find(w, &key).filter(|line| keep && edit.text.trim() != line.row.title) else { return };
    let args = json!({ "id": line.row.id, "title": edit.text });
    attempt(async move { api::tell("note.rename", args).await });
}

fn menu(w: &Window, line: &Line) -> Vec<Entry> {
    let key = line.key.clone();
    rowmenu::row(w, &line.row, &line.key, move |w, tx| start_rename(w, &key, tx))
}

fn on_key(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    if w.the::<Tree>().renaming.is_some() {
        return false;
    }
    let all = lines(w);
    let at = active(w).and_then(|key| all.iter().position(|line| line.key == key));
    let line = at.map(|at| all[at].clone());
    let page = (w.the::<Tree>().height / LINE) as usize;
    let page = page.saturating_sub(1).max(1);
    let end = all.len().saturating_sub(1);
    let next = at.map_or(0, |at| at + 1);
    let to = match &event.key {
        Key::Text(_) | Key::Command(_) if event.mods.cmd || event.mods.ctrl || event.mods.alt => return false,
        Key::Down => next,
        Key::Up => at.unwrap_or(0).saturating_sub(1),
        Key::PageDown => at.unwrap_or(0) + page,
        Key::PageUp => at.unwrap_or(0).saturating_sub(page),
        Key::Home => 0,
        Key::End => end,
        Key::Right => match &line {
            Some(line) if line.row.has_children && !line.open => {
                toggle(line);
                return true;
            }
            _ => next,
        },
        Key::Left => match &line {
            Some(line) if line.open => {
                toggle(line);
                return true;
            }
            Some(line) => {
                let above = line.key.rsplit_once('/').map_or("", |(above, _)| above);
                match all.iter().position(|other| other.key == above) {
                    Some(at) => at,
                    None => return true,
                }
            }
            None => return true,
        },
        Key::Enter => {
            if let Some(line) = &line {
                open_line(w, line, if event.mods.cmd { Where::Tab } else { Where::Here });
            }
            return true;
        }
        Key::Function(2) => {
            if let Some(line) = &line {
                start_rename(w, &line.key, tx);
            }
            return true;
        }
        Key::Delete => match (&line, at) {
            (Some(line), Some(at)) => {
                rowmenu::remove(line.row.clone());
                if at < end { at + 1 } else { at.saturating_sub(1) }
            }
            _ => return true,
        },
        // Typing a letter jumps to the next title that starts with it.
        Key::Text(letter) if letter != " " => {
            let starts = |line: &Line| line.row.title.to_lowercase().starts_with(&letter.to_lowercase());
            let after = all.iter().skip(next).position(starts).map(|found| found + next);
            match after.or_else(|| all.iter().position(starts)) {
                Some(at) => at,
                None => return true,
            }
        }
        _ => return false,
    };
    if let Some(line) = all.get(to.min(end)) {
        w.the_mut::<Tree>().cursor = Some(line.key.clone());
        tx.scroll_into_view_in(KEY, line_key(&line.key));
    }
    true
}

/// Where something goes that is let go at this height of a line.
fn side(share: f32, open: bool) -> Side {
    match share {
        ..0.28 => Side::Before,
        0.72.. if !open => Side::After,
        _ => Side::Inside,
    }
}

fn on_hover(w: &mut Window, key: &str, hover: &PayloadHover) {
    let Some(line) = find(w, key) else { return };
    let to = hover.point().filter(|_| !hover.left()).map(|at| (line.key.clone(), side(at.y / LINE, line.open)));
    let tree = w.the_mut::<Tree>();
    if to.is_none() && tree.drop.as_ref().is_some_and(|(there, _)| there != key) {
        // The next line has said already that it is above that one.
        return;
    }
    if tree.drop == to {
        return;
    }
    tree.opening.stop();
    if matches!(to, Some((_, Side::Inside))) && line.row.has_children && !line.open {
        tree.opening.set(Duration::from_millis(650), async move {
            let _ = library::unfold(&line.key, true).await;
        });
    }
    tree.drop = to;
}

fn on_drop(w: &mut Window, key: &str, what: &Carried, y: f32, tx: &mut Tx) {
    let Some(line) = find(w, key) else { return };
    let tree = w.the_mut::<Tree>();
    tree.opening.stop();
    tree.drop = None;
    let side = side(y / LINE, line.open);
    let (to, place) = match side {
        Side::Inside => (line.row.id.clone(), Place::Last),
        Side::Before => (line.row.parent.clone(), Place::Before(line.row.id.clone())),
        Side::After => (line.row.parent.clone(), Place::After(line.row.id.clone())),
    };
    let mods = tx.mods();
    let (id, from) = (what.row.id.clone(), what.row.parent.clone());
    attempt(async move {
        // With Control held it gets a second place instead of leaving the first.
        if mods.cmd || mods.alt {
            api::tell("note.place", json!({ "id": id, "parent": to, "place": place })).await?;
        } else {
            api::tell("note.move", json!({ "id": id, "from": from, "to": to, "place": place })).await?;
        }
        if side == Side::Inside && !line.open {
            library::unfold(&line.key, true).await?;
        }
        Ok(())
    });
}

/// Nothing goes into itself or into what it holds.
fn takes(key: &str, payload: &DragPayload) -> bool {
    payload.downcast_ref::<Carried>().is_some_and(|what| key != what.key && !key.starts_with(&format!("{}/", what.key)))
}

/// It turns down when the line unfolds.
fn caret(ink: Color, open: bool) -> El {
    let turn = if open { 90f32.to_radians() } else { 0.0 };
    glyph("caret-right", 12.0, ink).rotate(turn).animated_changes().motion(QUICK)
}

fn style(weight: f32) -> TextStyle {
    TextStyle { line_height: 20.0, ..ui(T3, weight) }
}

/// Opens a menu at a button of a line, which stays marked while the pointer is in it.
fn tool(w: &Window, key: &str, name: &'static str, icon: &str, label: &str, size: f32) -> El {
    let (line, button) = (key.to_owned(), format!("{name}-{key}"));
    icon_button(&w.theme, On::Frame, icon, label, size, false)
        .key(button.clone())
        .size(24.0, 24.0)
        .focusable(false)
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            let Some(line) = find(w, &line) else { return };
            let entries = if name == "inside" {
                let mut all = vec![Entry::Heading("New inside".into())];
                all.extend(rowmenu::inside(w, &line.row, &line.key));
                all
            } else {
                menu(w, &line)
            };
            w.the_mut::<Tree>().cursor = Some(line.key);
            w.open_menu(At::Below(button.clone()), entries, tx);
        })
}

fn name(w: &Window, edit: &TextEdit) -> El {
    let t = &w.theme;
    huangnotes_base::ui::bare_field(t, edit, "")
        .key("tree-name")
        .label("Title")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h(24.0)
        .px(6.0)
        .radius(R1)
        .fill(t.label)
        .on_edit_opt(|w: &mut Window| Some(&mut w.the_mut::<Tree>().renaming.as_mut()?.1))
        .on_submit(|w: &mut Window, tx: &mut Tx| finish_rename(w, true, tx))
        .on_focus_lost(|w: &mut Window, tx: &mut Tx| finish_rename(w, true, tx))
        .on_key_preview(|w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let escape = event.key == Key::Escape;
            if escape {
                finish_rename(w, false, tx);
            }
            escape
        })
}

fn view_line(w: &Window, line: &Line) -> El {
    let (t, tree, row_) = (&w.theme, w.the::<Tree>(), &line.row);
    let selected = workspace(w).selected() == Some(&line.key);
    let cursor = tree.cursor.as_ref() == Some(&line.key);
    let indent = line.depth as f32 * 15.0 + 2.0;
    let shown = rowmenu::name(&row_.title, row_.locked);
    let key = line.key.clone();
    let with_line = |work: fn(&mut Window, Line, &mut Tx)| {
        let key = key.clone();
        move |w: &mut Window, tx: &mut Tx| {
            if let Some(line) = find(w, &key) {
                work(w, line, tx);
            }
        }
    };

    let fold = el()
        .key(format!("fold-{key}"))
        .size(18.0, 24.0)
        .mr(-3.0)
        .center()
        .opacity(if row_.has_children { 0.8 } else { 0.0 })
        .child(caret(t.ink, line.open));
    let fold = if row_.has_children { fold.on_press(with_line(|_, line, _| toggle(&line))) } else { fold };
    let ink = if row_.outside && !selected { t.ink_2 } else { t.ink };
    let mut content =
        row().w_full().h(LINE).pl(indent).pr(4.0).gap(6.0).items_center().child(fold.focusable(false)).child(glyph(
            &row_icon(row_),
            16.0,
            if selected { t.ink } else { t.ink_3 },
        ));
    if let Some((_, edit)) = tree.renaming.as_ref().filter(|(renamed, _)| *renamed == key) {
        content = content.child(name(w, edit));
    } else {
        let title = TextStyle { italic: row_.title.is_empty(), ..style(if selected { FIRM } else { NORMAL }) };
        let quiet = if row_.title.is_empty() { ink.alpha(0.8) } else { ink };
        let title = text(shown.to_owned()).font(title).color(quiet).truncate().grow(1.0).a11y_hidden();
        let places = (row_.places > 1).then(|| {
            let sign = glyph("copy-simple", 13.0, t.ink_3).key("places");
            sign.help(format!("In {} places", row_.places)).group_opacity(1.0, 0.0)
        });
        let status = row_
            .status
            .map(|status| status_mark(Some(status), 11.0, t.ink_3).key("status").mr(5.0).group_opacity(1.0, 0.0));
        // They lie over the end of the line, so that nothing moves when they appear.
        let ground = if selected { t.label } else { t.side_over };
        let tools = row()
            .key("tools")
            .pin(None, Some(3.0), Some(4.0), None)
            .fill(ground)
            .group_opacity(0.0, 1.0)
            .child(tool(w, &key, "inside", "plus", "New inside", 15.0))
            .child(tool(w, &key, "more", "dots-three", "More", 17.0));
        content = content.child(title).children(places).children(status).child(tools);
    }

    let ground = match (selected, cursor) {
        (true, _) => t.label,
        (_, true) => t.side_over,
        _ => Color::TRANSPARENT,
    };
    let mut out = el()
        .role("treeitem")
        .label(shown.to_owned())
        .level(line.depth as u32 + 1)
        .a11y_selected(selected)
        .w_full()
        .h(LINE)
        .radius(R1)
        .fill(ground)
        .hover_group()
        .child(content);
    if !selected {
        out = out.hover_fill(t.side_over);
    }
    if row_.has_children {
        out = out.expanded(line.open);
    }
    if cursor || (selected && tree.cursor.is_none()) {
        out = out.focus_ring_for(KEY, 2.0, -2.0, t.ink);
    }
    if let Some((_, side)) = tree.drop.as_ref().filter(|(there, _)| *there == key) {
        let mark = |top: Option<f32>, bottom: Option<f32>| {
            el().key("mark").pin(Some(indent + 18.0), top, Some(0.0), bottom).h(2.0).fill(t.ink)
        };
        out = match side {
            Side::Before => out.child(mark(Some(-1.0), None)),
            Side::After => out.child(mark(None, Some(-1.0))),
            Side::Inside => out.outline(2.0, -2.0, t.ink),
        };
    }
    let carried = Carried { key: key.clone(), row: row_.clone() };
    let label = shown.to_owned();
    let (hovered, target, accepted, marked) = (key.clone(), key.clone(), key.clone(), key.clone());
    let out = out
        .on_press(with_line(|w, line, tx| open_line(w, &line, Where::of(tx.mods()))))
        .on_double_press(with_line(|_, line, _| {
            if line.row.has_children {
                toggle(&line);
            }
        }))
        .on_middle_press(with_line(|w, line, tx| open_line(w, &line, Where::of_middle(tx.mods()))))
        .on_secondary_press(move |w: &mut Window, at: PointerPress, tx: &mut Tx| {
            let Some(line) = find(w, &marked) else { return };
            let entries = menu(w, &line);
            w.the_mut::<Tree>().cursor = Some(line.key);
            w.open_menu(At::Point(at.x, at.y), entries, tx);
        })
        .focusable(false)
        .drag_preview_label(label)
        .accepts_payload(move |_: &Window, payload| takes(&accepted, payload))
        .on_payload_hover(move |w: &mut Window, hover, _: &mut Tx| on_hover(w, &hovered, hover))
        .on_payload_drop_as(move |w: &mut Window, what: &Carried, at, tx: &mut Tx| on_drop(w, &target, what, at.y, tx));
    if tree.renaming.is_some() { out } else { out.drag_payload(carried) }
}

pub fn view(w: &Window, _: &mut Cx<Window>) -> El {
    let library = library(w);
    let shelf = library.shelf();
    let all = library.lines(shelf);
    if all.is_empty() && library.has(shelf) {
        let empty = col().w_full().px(16.0).py(18.0).gap(12.0).items_start();
        if shelf == ROOT {
            return empty.child(message(w, "No notes yet."));
        }
        let parent = shelf.to_owned();
        let new = icon_text_button(&w.theme, Plain, Some("note-pencil"), "New note").key("first-note");
        let new = new.on_press(move |_: &mut Window, _: &mut Tx| create(parent.clone(), Kind::Text, None));
        return empty.child(message(w, "Nothing inside yet.")).child(new);
    }
    let count = all.len();
    let keys = all.clone();
    // The names and heights of thousands of lines aren't asked for again while they are the same.
    let rows = col()
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            LINE,
            move |_: &Window, at| line_key(&keys[at].key).into(),
            move |w: &Window, at| view_line(w, &all[at]),
        )
        .virtual_rows_version(library.version())
        .virtual_row_heights(|_: &Window, _| LINE)
        .virtual_row_heights_version(())
        // Usually five screens of lines are kept ready, which is a lot to exchange while it scrolls.
        .virtual_overscan(1.0, 0.5);
    // The bar for scrolling would lie over the buttons of the lines.
    let room = if count as f32 * LINE + 24.0 > w.the::<Tree>().height { BAR } else { 0.0 };
    let out = col()
        .key(KEY)
        .role("tree")
        .label("Notes")
        .focusable(true)
        .no_focus_ring()
        .w_full()
        .h_full()
        .pl(8.0)
        .pr(8.0 + room)
        .pb(24.0)
        .scroll(ScrollSpec::default())
        .on_layout(|w: &mut Window, area: [f32; 4]| w.the_mut::<Tree>().height = area[3])
        .on_key(on_key)
        .child(rows);
    let out = match active(w) {
        Some(key) => out.active_descendant(line_key(key)),
        None => out,
    };
    beside(&w.theme, KEY, el().w_full().h_full(), out)
}
