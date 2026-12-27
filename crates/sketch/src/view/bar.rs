//! The bars around the canvas: tools above it, and below how close one looks at it.

use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::menu::At;
use huangnotes_base::ui::{self, On, R2, R3, keys as names};
use huangnotes_base::{Id, Window};
use rune::{El, Tx, col, el, row, text};

use super::{Does, act, key, menus};
use crate::clipboard;
use crate::state::{LEAST_ZOOM, MOST_ZOOM, Sketch};
use crate::tool::Tool;

/// Between a bar and the edge of the canvas.
pub const EDGE: f32 = 12.0;

pub fn bar(t: &Theme, label: &str, tools: impl IntoIterator<Item = El>) -> El {
    let base = row().key(label.to_owned()).role("toolbar").label(label.to_owned()).items_center().gap(1.0).padding(3.0);
    // Nothing is drawn on the canvas below it.
    base.hit().radius(R3).border(1.0, t.line).fill(t.page).preserve_focus_on_press(true).children(tools)
}

/// A press on it leaves the keyboard with the canvas.
pub fn aside(button: El) -> El {
    button.keyboard_focus_only().preserve_focus_on_press(true)
}

fn divider(t: &Theme) -> El {
    el().size(1.0, 18.0).mx(4.0).fill(t.line)
}

fn button(t: &Theme, icon: &str, label: &str, keys: Option<&str>, pressed: bool) -> El {
    aside(ui::with_keys(ui::icon_button(t, On::Page, icon, label, 18.0, pressed), keys))
}

fn tool(id: Id<Sketch>, sketch: &Sketch, t: &Theme, tool: Tool) -> El {
    let letters: Vec<String> = tool.keys().iter().take(2).map(|c| c.to_uppercase().to_string()).collect();
    let base = button(t, tool.icon(), tool.name(), Some(&letters.join("+").replace('+', " or ")), sketch.tool == tool);
    base.key(key(id, &format!("tool-{}", tool.name()))).does(id, move |sketch, _, _| {
        sketch.choose_tool(tool);
        if tool == Tool::Image {
            clipboard::choose_picture(id);
        }
    })
}

fn tools(id: Id<Sketch>, sketch: &Sketch, t: &Theme) -> El {
    let icon = if sketch.stay { "lock-simple" } else { "lock-simple-open" };
    let stay = button(t, icon, "Keep the tool after drawing", Some("Q"), sketch.stay)
        .key(key(id, "stay"))
        .does(id, |sketch, _, _| sketch.stay = !sketch.stay);
    let mut all = vec![stay, divider(t)];
    for (at, one) in Tool::ALL.into_iter().enumerate() {
        if at == 2 {
            all.push(divider(t));
        }
        all.push(tool(id, sketch, t, one));
    }
    bar(t, "Tools", all).flex_wrap().shrink()
}

fn zoom(id: Id<Sketch>, sketch: &Sketch, t: &Theme) -> El {
    let zoom = sketch.eye.zoom;
    let percent = format!("{}%", (zoom * 100.0).round());
    let out = button(t, "minus", "Zoom out", Some("Mod+-"), false)
        .key(key(id, "zoom-out"))
        .does(id, |sketch, _, _| sketch.zoom_step(false));
    let closer = button(t, "plus", "Zoom in", Some("Mod+="), false)
        .key(key(id, "zoom-in"))
        .does(id, |sketch, _, _| sketch.zoom_step(true));
    let plain = row().role("button").label(format!("{} percent. Back to normal size.", (zoom * 100.0).round()));
    let plain = aside(ui::with_keys(plain.focusable(true).press_on_return().help("Normal size"), Some("Mod+0")));
    let plain = plain
        .key(key(id, "zoom-plain"))
        .min_w(50.0)
        .h(30.0)
        .center()
        .radius(R2)
        .hover_fill(t.well)
        .child(text(percent).font(numeral(T2, NORMAL)).color(t.ink_2).a11y_hidden())
        .does(id, |sketch, _, _| sketch.zoom_plain());
    let all = button(t, "corners-out", "Show everything", Some("Shift+1"), false)
        .key(key(id, "zoom-all"))
        .does(id, |sketch, _, _| sketch.zoom_to_fit(false, 1.0));
    bar(t, "Zoom", [ui::off(out, zoom <= LEAST_ZOOM), plain, ui::off(closer, zoom >= MOST_ZOOM), all])
}

fn steps(id: Id<Sketch>, sketch: &Sketch, t: &Theme) -> El {
    let can = sketch.can_go();
    let back = button(t, "arrow-u-up-left", "Undo", Some("Mod+Z"), false)
        .key(key(id, "undo"))
        .does(id, |sketch, _, _| sketch.go(true));
    let on = button(t, "arrow-u-up-right", "Redo", Some("Mod+Y"), false)
        .key(key(id, "redo"))
        .does(id, |sketch, _, _| sketch.go(false));
    bar(
        t,
        "Steps",
        [ui::off(back, !(can && sketch.history.can_undo())), ui::off(on, !(can && sketch.history.can_redo()))],
    )
}

/// What can be done now, in a line below the tools.
fn hint(sketch: &Sketch) -> Option<String> {
    let mod_key = names::write("Mod");
    let resizing = sketch.gesture.as_ref().is_some_and(|gesture| gesture.is_resizing());
    let single = sketch.single();
    let words = match sketch.tool {
        _ if sketch.search.is_some() => return None,
        _ if sketch.writing.is_some() => format!("Escape or {mod_key}+Enter ends the writing."),
        _ if sketch.cropping.is_some() => "A press outside of the picture, Enter or Escape ends the cropping.".into(),
        Tool::Eraser => "With Alt held, what was touched stays.".into(),
        Tool::Arrow | Tool::Line if sketch.multi.is_some() => {
            "A press on the last point, Escape or Enter ends the line.".into()
        }
        Tool::Arrow => "Press for each point, or drag for a single line. A once more changes how arrows go.".into(),
        Tool::Line => "Press for each point, or drag for a single line.".into(),
        Tool::Image if sketch.in_hand.is_some() => "Press where the picture goes, or drag to give it a size.".into(),
        Tool::Select if resizing && single.is_some_and(|one| one.points().is_some_and(|points| points.len() == 2)) => {
            "With Shift held, it turns in steps.".into()
        }
        Tool::Select if resizing => "Shift changes whether the sides keep their ratio. Alt keeps the middle.".into(),
        Tool::Select if sketch.gesture.is_none() => {
            let one = single?;
            match &sketch.line {
                Some(line) if line.open && line.chosen.is_empty() => {
                    "Press a point to choose it. Alt and a press adds one.".into()
                }
                Some(line) if line.open => format!("Delete removes the points, {mod_key}+D doubles them."),
                _ if one.is_image() => "A double click or Enter crops the picture.".into(),
                _ if one.is_text() => "A double click or Enter changes the text.".into(),
                _ if one.is_linear() && !one.is_elbow() => format!("{mod_key}+Enter changes the points."),
                _ if one.can_hold_text() && !one.is_linear() => {
                    format!("Enter writes in it. {mod_key} and an arrow key leads on to another one.")
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(words)
}

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Vec<El> {
    let t = &w.theme;
    if sketch.ui.zen {
        let show = button(t, "eye", "Show the tools", Some("Alt+Z"), false).key(key(id, "zen"));
        return vec![
            show.pin(None, None, Some(EDGE), Some(EDGE))
                .radius(R3)
                .border(1.0, t.line)
                .fill(t.page)
                .does(id, |sketch, _, _| sketch.ui.zen = false),
        ];
    }
    let menu_key = key(id, "menu");
    let back = menu_key.clone();
    let menu =
        button(t, "list", "Menu", None, false).key(menu_key.clone()).on_press(move |w: &mut Window, tx: &mut Tx| {
            let at = At::Below(back.clone());
            act(id, w, tx, |sketch, w, tx| menus::main(id, sketch, at, w, tx));
        });
    let menu = bar(t, "Sketch", [menu]);
    let hint = hint(sketch).filter(|_| !sketch.readonly);
    let hint = hint.map(|words| {
        text(words).key(key(id, "hint")).font(ui(T2, NORMAL)).color(t.ink_3).align(rune::Align::Center).wrap()
    });
    let middle = col()
        .key("middle")
        .items_center()
        .gap(6.0)
        .shrink()
        .children((!sketch.readonly).then(|| tools(id, sketch, t)))
        .children(hint.map(El::inert));
    // One button at each end, so that the tools are in the middle.
    let above =
        row().key("above").pin(Some(EDGE), Some(EDGE), Some(EDGE), None).justify_between().items_start().gap(8.0);
    let shapes = button(t, "shapes", "Shapes for all sketches", None, sketch.ui.shapes)
        .key(key(id, "show-shapes"))
        .does(id, |sketch, w, _| sketch.show_shapes(w, !sketch.ui.shapes));
    let other = if sketch.readonly { el().size(38.0, 1.0) } else { bar(t, "Shapes", [shapes]) };
    let above = above.child(menu).child(middle).child(other);
    let help = button(t, "question", "Keys and help", Some("?"), false).key(key(id, "help")).on_press(
        move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sketch, _, _| sketch.ui.open = Some(super::Open::Help));
        },
    );
    let left = row().gap(8.0).child(zoom(id, sketch, t)).children((!sketch.readonly).then(|| steps(id, sketch, t)));
    // Where the panel has no place of its own, it only comes when it is wanted.
    let looks = (sketch.is_narrow() && !sketch.readonly && sketch.has_looks()).then(|| {
        let look = button(t, "sliders-horizontal", "Properties", None, sketch.ui.panel).key(key(id, "show-panel"));
        bar(t, "Look", [look.does(id, |sketch, _, _| sketch.ui.panel = !sketch.ui.panel)])
    });
    let left = left.flex_wrap().shrink().children(looks);
    let below = row().key("below").pin(Some(EDGE), None, Some(EDGE), Some(EDGE)).justify_between().items_end().gap(8.0);
    let below = below.child(left).child(bar(t, "Help", [help]));
    let lost = sketch.is_out_of_sight().then(|| {
        let back =
            row().key(key(id, "back")).role("button").label("Back to the drawing").focusable(true).press_on_return();
        let back = aside(back)
            .h(34.0)
            .px(14.0)
            .gap(7.0)
            .center()
            .radius(R3)
            .fill(t.page)
            .border(1.0, t.line)
            .hover_fill(t.panel);
        let words = text("Back to the drawing").font(ui(T2, NORMAL)).color(t.ink).a11y_hidden();
        let back = back
            .child(glyph("frame-corners", 17.0, t.ink_2))
            .child(words)
            .does(id, |sketch, _, _| sketch.zoom_to_fit(false, 1.0));
        row().key("lost").pin(Some(0.0), None, Some(0.0), Some(EDGE + 48.0)).justify_center().child(back)
    });
    vec![above, below].into_iter().chain(lost).collect()
}
