//! The strip at the top: the open notes, and the buttons of the window.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, T2, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::ui::{On, QUICK, R1, R2, STRIP, icon_button, with_keys};
use rune::{
    Color, Cx, Drag, El, Key, KeyEvent, Phase, PointerPress, Shape, Transition, Tx, canvas_with, el, row, text,
};

use crate::commands;
use crate::rowmenu;
use crate::state::library::library;
use crate::state::workspace::{Tab, View, workspace, workspace_mut};
use crate::views::shell::{frame, right_width, toggle_tree};
use crate::views::window_buttons;

const ROUND: f32 = 8.0;
/// The tabs begin as far down as the search field.
const ABOVE: f32 = 6.0;
const ROW: &str = "tabs";
/// How wide a tab is if there is room, how wide the one in front is at least, and the
/// others, of which only the icon may be left.
const WIDE: f32 = 200.0;
const FRONT: f32 = 120.0;
const LEAST: f32 = 38.0;
/// A button beside the tabs, and what stays free for moving the window.
const BUTTON: f32 = 36.0;
const FREE: f32 = 72.0;

/// Where the tabs are, for taking one of them somewhere else.
#[derive(Default)]
pub struct Strip {
    places: Rc<RefCell<HashMap<u64, [f32; 4]>>>,
    dragged: Option<u64>,
    /// The tab that was brought into view last.
    shown: u64,
}

fn key(tab: u64) -> String {
    format!("tab-{tab}")
}

pub fn follow(w: &mut Window, tx: &mut Tx) {
    let front = workspace(w).tab().number;
    if std::mem::replace(&mut w.the_mut::<Strip>().shown, front) != front {
        tx.scroll_into_view_in(ROW, key(front));
    }
}

/// Icon and title of a tab.
fn face(w: &Window, tab: &Tab) -> (String, String) {
    let pane = tab.pane();
    let (title, icon) = pane.view.face();
    match &pane.view {
        View::Note(id) => {
            let holds = || library(w).find(id).is_some_and(|row| row.has_children);
            let icon = pane.icon.clone().unwrap_or_else(|| if holds() { "folder" } else { "file-text" }.into());
            (icon, rowmenu::name(&pane.title, false).into())
        }
        view if view.id().is_some() && !pane.title.is_empty() => (icon.into(), pane.title.clone()),
        _ => (icon.into(), title.into()),
    }
}

/// The tab in front is of a piece with its page and stands on a rounded foot.
fn ground(color: Color) -> El {
    let shape = move |[w, h]: [f32; 2], _: f32| {
        let (r, a) = (ROUND, ABOVE);
        let (left, right) = (r, w - r);
        let path = format!(
            "M0 {h}A{r} {r} 0 0 0 {left} {foot}L{left} {top}A{r} {r} 0 0 1 {in_left} {a}L{in_right} {a}\
             A{r} {r} 0 0 1 {right} {top}L{right} {foot}A{r} {r} 0 0 0 {w} {h}Z",
            foot = h - r,
            top = a + r,
            in_left = left + r,
            in_right = right - r,
        );
        Shape::new().fill_svg(&path, color)
    };
    canvas_with(shape).pin(Some(-ROUND), Some(0.0), Some(-ROUND), Some(0.0)).a11y_hidden()
}

fn on_drag(w: &mut Window, tab: u64, drag: &mut Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => workspace_mut(w).go(tab),
        Phase::Up => w.the_mut::<Strip>().dragged = None,
        Phase::Move => {
            let strip = w.the_mut::<Strip>();
            if strip.dragged.is_none() && drag.dx.abs() < 6.0 {
                return;
            }
            strip.dragged = Some(tab);
            // By their places in the row, not by where they are on the way there.
            let places = strip.places.clone();
            let x = drag.window_point()[0];
            let tabs = workspace(w).tabs();
            let begins = |tab: &Tab| places.borrow().get(&tab.number).is_some_and(|place| place[0] <= x);
            let to = tabs.iter().rposition(begins).unwrap_or(0);
            if workspace(w).position(tab) != Some(to) {
                workspace_mut(w).shift(tab, to);
                tx.animated();
            }
        }
    }
}

fn menu(w: &Window, tab: u64) -> Vec<Entry> {
    let numbers: Vec<u64> = workspace(w).tabs().iter().map(|tab| tab.number).collect();
    let at = numbers.iter().position(|number| *number == tab).unwrap_or(0);
    let others: Vec<u64> = numbers.iter().copied().filter(|number| *number != tab).collect();
    let after = numbers[at + 1..].to_vec();
    let shut =
        |which: Vec<u64>| move |w: &mut Window, _: &mut Tx| which.iter().for_each(|tab| workspace_mut(w).shut(*tab));
    vec![
        Item::new("Close").icon("x").run(shut(vec![tab])).into(),
        Item::new("Close the others").off(others.is_empty()).run(shut(others)).into(),
        Item::new("Close those to the right").off(after.is_empty()).run(shut(after)).into(),
        Entry::Line,
        commands::NEW_TAB.item().icon("plus").into(),
        commands::REOPEN_TAB.item().off(!workspace(w).reopens()).into(),
    ]
}

fn on_key(w: &mut Window, tab: u64, event: &KeyEvent, tx: &mut Tx) -> bool {
    match event.key {
        Key::Left | Key::Right if !event.mods.alt => {
            workspace_mut(w).cycle(if event.key == Key::Left { -1 } else { 1 });
            tx.focus(key(workspace(w).tab().number), true);
        }
        Key::Delete => workspace_mut(w).shut(tab),
        _ => return false,
    }
    true
}

/// How wide the tab in front and each of the others is.
fn widths(count: usize, room: f32) -> (f32, f32) {
    let each = (room / count as f32).floor();
    if each >= FRONT || count == 1 {
        let each = each.clamp(FRONT, WIDE);
        return (each, each);
    }
    (FRONT, ((room - FRONT) / (count - 1) as f32).floor().max(LEAST))
}

fn one(w: &Window, tab: &Tab, width: f32, after_front: bool, first: bool) -> El {
    let (t, number) = (&w.theme, tab.number);
    let on = number == workspace(w).tab().number;
    let (icon, title) = face(w, tab);
    let ink = if on { t.ink } else { t.ink_2 };
    let cross = el()
        .key(format!("close-{number}"))
        .role("button")
        .label(format!("Close {title}"))
        .size(20.0, 20.0)
        .center()
        .radius(R1)
        .hover_fill(t.well)
        .child(glyph("x", 12.0, ink))
        .focusable(false)
        .on_press(move |w: &mut Window| workspace_mut(w).shut(number));
    let words = text(title.clone()).font(ui(T2, NORMAL)).color(ink).truncate().grow(1.0).a11y_hidden();
    let content = row()
        .w_full()
        .grow(1.0)
        .pl(11.0)
        .pr(7.0)
        .gap(8.0)
        .items_center()
        .clip_x()
        .child(glyph(&icon, 15.0, ink))
        .child(words);
    let places = w.the::<Strip>().places.clone();
    let base = row()
        .key(key(number))
        .role("tab")
        .label(title.clone())
        .help(title)
        .a11y_selected(on)
        .focusable(true)
        .tab_index(if on { 0 } else { -1 })
        .focus_ring(2.0, -3.0, t.accent)
        .preserve_focus_on_press(true)
        .no_window_drag()
        .w(width)
        .h_full()
        .pt(ABOVE)
        .items_center()
        .hover_group()
        .animated_changes()
        .transition(Transition::none())
        .motion(QUICK);
    let base = if on {
        base.paint_order(1).child(ground(t.page).key("ground")).child(content.child(cross))
    } else {
        // The ground of a tab under the pointer, and the line between two others.
        let over =
            el().key("over").pin(Some(2.0), Some(ABOVE + 2.0), Some(2.0), Some(5.0)).radius(R2).fill(t.side_over);
        let line = (!first && !after_front).then(|| {
            let line = el().key("line").pin(Some(0.0), Some(ABOVE + 10.0), None, Some(12.0)).w(1.0).fill(t.side_line);
            line.group_opacity(1.0, 0.0)
        });
        // Takes no room from the title.
        let close = el().key("cross").pin(None, Some(ABOVE), Some(7.0), Some(0.0)).center().group_opacity(0.0, 1.0);
        base.child(over.group_opacity(0.0, 1.0))
            .children(line)
            .child(content)
            .child(close.child(cross.fill(t.side_over)))
    };
    base.on_layout_any(move |area, tx| {
        places.borrow_mut().insert(number, area);
        tx.live_only();
    })
    .on_drag(move |w: &mut Window, drag: &mut Drag, tx: &mut Tx| on_drag(w, number, drag, tx))
    .on_middle_press(move |w: &mut Window| workspace_mut(w).shut(number))
    .on_secondary_press(move |w: &mut Window, at: PointerPress, tx: &mut Tx| {
        let entries = menu(w, number);
        w.open_menu(At::Point(at.x, at.y), entries, tx);
    })
    .on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| on_key(w, number, event, tx))
}

/// A button at the foot of the strip.
fn foot(t: &Theme, icon: &str, label: &str, size: f32) -> El {
    icon_button(t, On::Frame, icon, label, size, false).mx(4.0).mb(3.0).self_end().no_window_drag()
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let (t, workspace) = (&w.theme, workspace(w));
    let narrow = frame(w).narrow();
    let front = workspace.position(workspace.tab().number).unwrap_or(0);
    let buttons = if frame(w).buttons { 3.0 * window_buttons::WIDTH } else { 0.0 };
    let beside = buttons + FREE + 2.0 * ROUND + if narrow { 2.0 * BUTTON } else { BUTTON };
    let (wide, other) = widths(workspace.tabs().len(), right_width(w) - beside);
    let tabs = workspace.tabs().iter().enumerate();
    let tabs = tabs.map(|(at, tab)| one(w, tab, if at == front { wide } else { other }, at == front + 1, at == 0));
    let list = row()
        .key(ROW)
        .role("tablist")
        .label("Open notes")
        .h_full()
        .shrink()
        .min_w(0.0)
        // Room for the foot of the first and the last tab.
        .px(ROUND)
        .scroll_x()
        .scroll_x_wheel(true)
        .children(tabs);
    let show = narrow.then(|| foot(t, "list", "Show the tree", 18.0).key("show-tree").on_press(toggle_tree));
    let add = foot(t, "plus", commands::NEW_TAB.label, 16.0).key("new-tab");
    let add = with_keys(add, commands::NEW_TAB.shortcut).on_press(commands::NEW_TAB.run);
    row()
        .key("strip")
        .role("banner")
        .w_full()
        .h(STRIP)
        .items_center()
        .fill(t.side)
        .window_drag()
        .children(show)
        .child(list)
        .child(add)
        .child(el().grow(1.0).min_w(FREE).h_full())
        .children(frame(w).buttons.then(|| window_buttons::view(w, cx)))
}
