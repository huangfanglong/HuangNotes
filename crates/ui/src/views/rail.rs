//! The bar at the left: notes above, the program itself below.

use huangnotes_base::Window;
use huangnotes_base::types::Protection;
use huangnotes_base::ui::{On, STRIP, icon_button, off, with_keys};
use rune::{El, Side, col, el};

use crate::commands::{self, Command};
use crate::state::library::library;
use crate::state::workspace::{View, workspace};
use crate::views::shell::{RAIL, toggle_tree};
use crate::views::sync_line;

fn tool(w: &Window, key: &'static str, command: &'static Command, on: bool) -> El {
    let button = icon_button(&w.theme, On::Frame, command.icon, command.label, 20.0, on).size(36.0, 36.0).key(key);
    let button = with_keys(button, command.shortcut).help_side(Side::Right).on_press(command.run);
    off(button, !(command.when)(w))
}

pub fn view(w: &Window) -> El {
    let view = &workspace(w).pane().view;
    let tree = icon_button(&w.theme, On::Frame, commands::TREE.icon, commands::TREE.label, 20.0, false);
    let tree = with_keys(tree, commands::TREE.shortcut).help_side(Side::Right).size(36.0, 36.0);
    let corner = el().w_full().h(STRIP).center().window_drag().child(tree.key("tree").on_press(toggle_tree));
    let lock = match library(w).protection {
        Protection::Locked => Some(tool(w, "unlock", &commands::UNLOCK, false)),
        Protection::Unlocked => Some(tool(w, "lock", &commands::LOCK, false)),
        Protection::Unset => None,
    };
    let theme = if w.theme.dark { &commands::LIGHT } else { &commands::DARK };
    col()
        .key("tools")
        .role("navigation")
        .label("Tools")
        .w(RAIL)
        .h_full()
        .pb(8.0)
        .gap(2.0)
        .items_center()
        .fill(w.theme.side)
        .clip_y()
        .child(corner)
        .child(tool(w, "new-note", &commands::NEW_NOTE, false))
        .child(tool(w, "search", &commands::SEARCH, false))
        .child(tool(w, "go-to", &commands::GO_TO, false))
        .child(tool(w, "recent", &commands::RECENT, *view == View::Recent))
        .child(tool(w, "connections", &commands::CONNECTIONS, matches!(view, View::Graph(_))))
        .child(el().grow(1.0))
        .children(lock)
        .child(sync_line::small(w))
        .child(tool(w, "theme", theme, false))
        .child(tool(w, "trash", &commands::TRASH, *view == View::Trash))
        .child(tool(w, "settings", &commands::SETTINGS, matches!(view, View::Settings(_))))
}
