//! All keys of a sketch.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, T3, ui};
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{key_cap, keys};
use huangnotes_base::{Id, Window};
use rune::{El, Tx, col, row, text};

use super::{act, key};
use crate::state::Sketch;
use crate::tool::Tool;

const DOING: [(&str, &str); 25] = [
    ("Move the view", "Space+drag"),
    ("Select more", "Shift+click"),
    ("Select inside a group", "Mod+click"),
    ("Make a copy by dragging", "Alt+drag"),
    ("Move the selection", "ArrowRight"),
    ("Write in a shape", "Enter"),
    ("End writing", "Escape"),
    ("Change the points of a line", "Mod+Enter"),
    ("Crop a picture", "Enter"),
    ("Not hold on to shapes", "Mod"),
    ("Lead on to a new shape", "Mod+ArrowRight"),
    ("Go along arrows", "Alt+ArrowRight"),
    ("Duplicate", "Mod+D"),
    ("Group", "Mod+G"),
    ("Ungroup", "Mod+Shift+G"),
    ("Lock or unlock", "Mod+Shift+L"),
    ("Link", "Mod+K"),
    ("Send backward", "Mod+["),
    ("Bring forward", "Mod+]"),
    ("Align", "Mod+Shift+ArrowLeft"),
    ("Flip", "Shift+H"),
    ("Copy the style", "Mod+Alt+C"),
    ("Paste the style", "Mod+Alt+V"),
    ("Larger letters", "Mod+Shift+>"),
    ("Smaller letters", "Mod+Shift+<"),
];

const LOOKING: [(&str, &str); 16] = [
    ("Zoom in", "Mod+="),
    ("Zoom out", "Mod+-"),
    ("Normal size", "Mod+0"),
    ("Show everything", "Shift+1"),
    ("Show the selection", "Shift+2"),
    ("Show the selection as large as it fits", "Shift+3"),
    ("Up or down by a page", "PageDown"),
    ("Colour of lines", "S"),
    ("Colour between lines", "G"),
    ("Font", "Shift+F"),
    ("Take a colour from the canvas", "I"),
    ("Grid", "Mod+'"),
    ("Snap to other elements", "Alt+S"),
    ("Only the canvas", "Alt+Z"),
    ("Size and place in numbers", "Alt+/"),
    ("Paste words as one text", "Mod+Shift+V"),
];

pub fn view(id: Id<Sketch>, w: &Window) -> El {
    let t = &w.theme;
    let line = |name: &str, caps: Vec<String>| {
        let caps = caps.iter().map(|cap| key_cap(t, cap));
        row()
            .w_full()
            .min_h(26.0)
            .gap(10.0)
            .items_center()
            .justify_between()
            .child(text(name.to_owned()).font(ui(T3, NORMAL)).color(t.ink).wrap().shrink())
            .child(row().gap(3.0).children(caps))
    };
    let caps =
        |shortcut: &str| shortcut.split('+').filter(|part| !part.is_empty()).map(keys::write).collect::<Vec<_>>();
    let group = |name: &'static str, lines: Vec<El>| {
        let title = text(name).font(ui(T2, STRONG)).color(t.ink_3).pb(4.0);
        col().w(270.0).child(title).children(lines)
    };
    let tools = Tool::ALL.iter().map(|tool| {
        let letters = tool.keys().iter().take(2).map(|c| c.to_uppercase().to_string());
        line(tool.name(), letters.collect())
    });
    let stay = line("Keep the tool after drawing", vec!["Q".into()]);
    let of = |all: &[(&str, &str)]| all.iter().map(|(name, shortcut)| line(name, caps(shortcut))).collect::<Vec<_>>();
    let first = col()
        .gap(18.0)
        .child(group("Tools", tools.chain([stay]).collect()))
        .child(group("View and colours", of(&LOOKING)));
    let body = row().w_full().flex_wrap().gap(32.0).items_start().child(first).child(group("Drawing", of(&DOING)));
    let close = move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, _| sketch.close());
        tx.focus(key(id, "canvas"), false);
    };
    Dialog::new("sketch-help", "Keys in a sketch").width(650.0).build(t, body, Vec::new(), close)
}
