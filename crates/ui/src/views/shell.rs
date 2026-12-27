//! The window as a whole: bar, tree, tabs, pages and the panel at the side.

use std::cell::Cell;
use std::rc::Rc;

use huangnotes_base::tasks::spawn;
use huangnotes_base::ui::{CALM, R3, STRIP, shadows};
use huangnotes_base::{Window, api};
use rune::{Cursor, Cx, Drag, El, Key, KeyEvent, Phase, Tx, col, el, memo, row};
use serde_json::json;

use crate::commands;
use crate::start::{Stage, stage};
use crate::state::settings::{change, settings};
use crate::state::workspace::{Tab, workspace, workspace_mut};
use crate::views::{aside, dialogs, pane, rail, sidebar, switcher, tabs, text_panel};

/// Below this width the tree lies over the page.
const NARROW: f32 = 760.0;
/// How wide the tree can be made.
const TREE: (f32, f32) = (208.0, 520.0);
pub const RAIL: f32 = 48.0;

/// A place in the window, shared with the program around it.
pub type Spot = Rc<Cell<Option<[f32; 4]>>>;

/// What the window looks like apart from its pages.
pub struct Frame {
    pub size: (f32, f32),
    /// In a narrow window, whether the tree is there at the moment.
    pub over: bool,
    /// Width of the tree when somebody took hold of its edge.
    held: Option<f32>,
    /// What was asked for last. Choosing a note puts the tree away again.
    asked: u64,
    /// The window fills the screen because of the focus mode.
    pub full: bool,
    /// Buttons for the window are drawn in the strip. A Mac has its own.
    pub buttons: bool,
    /// What the pointer does on the button for the full size, where the system takes its
    /// events.
    pub pointer: Pointer,
    /// Where that button is, for the system. Nothing while there is none.
    pub maximize: Spot,
    /// Whether anybody can see the window. Without that the core looks for news from
    /// other devices less often.
    seen: bool,
    /// Counts how often the window was drawn.
    turn: Cell<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    #[default]
    Out,
    Over,
    Down,
}

impl Frame {
    pub fn new(size: (f32, f32), buttons: bool, maximize: Spot) -> Self {
        Self {
            size,
            over: false,
            held: None,
            asked: 0,
            full: false,
            buttons,
            pointer: Pointer::Out,
            maximize,
            seen: true,
            turn: Cell::new(1),
        }
    }

    pub fn narrow(&self) -> bool {
        self.size.0 <= NARROW
    }
}

pub fn frame(w: &Window) -> &Frame {
    w.the::<Frame>()
}

pub fn toggle_tree(w: &mut Window) {
    if frame(w).narrow() {
        let frame = w.the_mut::<Frame>();
        frame.over = !frame.over;
    } else {
        change(w, |all| all.sidebar = !all.sidebar);
    }
}

/// Shows the tree, where the field for a search is.
pub fn show_tree(w: &mut Window) {
    if frame(w).narrow() {
        w.the_mut::<Frame>().over = true;
    } else if !settings(w).sidebar {
        change(w, |all| all.sidebar = true);
    }
}

pub fn follow(w: &mut Window, tx: &mut Tx) -> bool {
    let (asked, focus) = (workspace(w).asked, workspace(w).focus);
    let seen = tx.window_visible();
    let frame = w.the_mut::<Frame>();
    if std::mem::replace(&mut frame.seen, seen) != seen {
        spawn(async move {
            let _ = api::tell("sync.active", json!({ "active": seen })).await;
        });
    }
    let chosen = std::mem::replace(&mut frame.asked, asked) != asked;
    if frame.full != focus {
        frame.full = focus;
        tx.set_full_screen(focus);
        if focus {
            frame.maximize.set(None);
        }
    }
    chosen && std::mem::take(&mut frame.over)
}

/// How wide everything beside the tree is.
pub fn right_width(w: &Window) -> f32 {
    let frame = frame(w);
    if workspace(w).focus || frame.narrow() {
        return frame.size.0;
    }
    frame.size.0 - RAIL - if settings(w).sidebar { settings(w).sidebar_width } else { 0.0 }
}

/// How wide the pages are together.
fn main_width(w: &Window) -> f32 {
    let beside = aside::shown(w) && !workspace(w).focus && !frame(w).narrow();
    right_width(w) - if beside { aside::WIDTH } else { 0.0 }
}

/// How wide one page of the tab in front is.
pub fn page_width(w: &Window) -> f32 {
    (main_width(w) / workspace(w).tab().panes.len() as f32).max(1.0)
}

fn width_handle(w: &Window) -> El {
    let t = &w.theme;
    let line = el().pin(Some(3.0), Some(8.0), Some(3.0), Some(0.0)).fill(t.accent);
    let held = frame(w).held.is_some();
    let width = settings(w).sidebar_width;
    el().key("tree-width")
        .role("separator")
        .label("Width of the tree")
        .range_value(f64::from(width), f64::from(TREE.0), f64::from(TREE.1))
        .focusable(true)
        .no_focus_ring()
        .pin(None, Some(STRIP), Some(-4.0), Some(0.0))
        .w(8.0)
        .cursor(Cursor::ResizeColumn)
        .hover_group()
        .child(if held { line } else { line.group_opacity(0.0, 1.0).group_focus_within("tree-width") })
        .on_drag(|w: &mut Window, drag: &mut Drag, _: &mut Tx| {
            let now = settings(w).sidebar_width;
            let frame = w.the_mut::<Frame>();
            let from = *frame.held.get_or_insert(now);
            if drag.phase == Phase::Up {
                frame.held = None;
            }
            let width = if drag.cancelled() { from } else { from + drag.dx };
            change(w, |all| all.sidebar_width = width.clamp(TREE.0, TREE.1));
        })
        .on_key(|w: &mut Window, event: &KeyEvent, _: &mut Tx| {
            let by = match event.key {
                Key::Left => -16.0,
                Key::Right => 16.0,
                _ => return false,
            };
            change(w, |all| all.sidebar_width = (all.sidebar_width + by).clamp(TREE.0, TREE.1));
            true
        })
}

fn tree(w: &Window, cx: &mut Cx<Window>) -> El {
    // Its edge reaches over the page, where it can be taken hold of.
    el().key("tree-side")
        .paint_order(1)
        .w(settings(w).sidebar_width)
        .h_full()
        .child(sidebar::view(w, cx).w_full().h_full())
        .child(width_handle(w))
}

fn tab(tab: &Tab, w: &Window, cx: &mut Cx<Window>) -> El {
    let front = tab.number == workspace(w).tab().number;
    let line = w.theme.line;
    let page = |cx: &mut Cx<Window>| {
        let panes = tab.panes.iter().enumerate().map(|(at, one)| {
            let page = pane::view(tab, at, w, cx).grow(1.0).shrink().min_w(0.0).h_full();
            if at > 0 { page.border_sides([0.0, 0.0, 0.0, 1.0], line) } else { page }
                .key(format!("pane-{}", one.number))
        });
        row().w_full().h_full().children(panes)
    };
    // A page behind keeps its place in the text, the caret and what can be undone, and
    // costs nothing while nobody looks: it stays as it was drawn last.
    let turn = if front { frame(w).turn.get() } else { 0 };
    let content = memo(format!("page-{}", tab.number), turn, || page(cx));
    let place = el().key(format!("tab-page-{}", tab.number)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    place.hidden(!front).child(content.w_full().h_full())
}

pub fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let t = &w.theme;
    let frame = frame(w);
    frame.turn.set(frame.turn.get() + 1);
    let whole = !workspace(w).focus;
    let narrow = frame.narrow();
    let over = whole && narrow && frame.over;
    let main = el()
        .key("main")
        .role("main")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .children(workspace(w).tabs().iter().filter(|tab| tab.seen).map(|one| tab(one, w, cx)));
    let corner = if whole && !narrow { R3 } else { 0.0 };
    let sheet = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.page)
        .corners([corner, 0.0, 0.0, 0.0])
        .clip_corners([corner, 0.0, 0.0, 0.0])
        .child(main)
        .children(aside::shown(w).then(|| aside::view(w, cx)));
    let right = col().grow(1.0).shrink().min_w(0.0).h_full().children(whole.then(|| tabs::view(w, cx))).child(sheet);
    // Another note is there at once. Nothing of the one before may still shine through it.
    let shell = row()
        .key("shell")
        .instant_changes()
        .w_full()
        .h_full()
        .fill(t.side)
        .children((whole && !narrow).then(|| rail::view(w)))
        .children((whole && !narrow && settings(w).sidebar).then(|| tree(w, cx)))
        .child(right);
    let mut all = el().w_full().h_full().child(shell);
    if over {
        let veil = el()
            .key("tree-veil")
            .role("button")
            .label("Close the tree")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(t.veil)
            .on_press(|w: &mut Window| w.the_mut::<Frame>().over = false);
        let left = row()
            .key("tree-over")
            .instant_changes()
            .pin(Some(0.0), Some(0.0), None, Some(0.0))
            .max_w_frac(0.92)
            .fill(t.side);
        all = all.child(veil).child(shadows(t, left).motion(CALM).child(rail::view(w)).child(tree(w, cx)));
    }
    all.children(text_panel::view(w, cx)).children(switcher::view(w)).children(dialogs::view(w, cx)).on_key_preview(
        |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            // Together with Control it goes to the next tab, not to the next control.
            event.key == Key::Tab && on_key(w, event, tx)
        },
    )
}

/// Shortcuts that nobody else took, also while nothing has the keyboard. In a text the
/// editor comes first, where some of them make letters bold.
pub fn on_key(w: &mut Window, event: &KeyEvent, tx: &mut Tx) -> bool {
    if *stage(w) != Stage::Ready || dialogs::busy(w) {
        return false;
    }
    if event.key == Key::Escape && workspace(w).focus {
        workspace_mut(w).focus = false;
        return true;
    }
    commands::press(w, event, tx)
}
