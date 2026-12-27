//! The bar above the grid: which cell it is, what it holds, and how it looks.

use huangnotes_base::Window;
use huangnotes_base::fonts::{NORMAL, T2, numeral, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::theme::Theme;
use huangnotes_base::ui::{On, R1, R2, icon_button, with_keys};
use rune::tok::TextStyle;
use rune::{
    Align, El, HasPopup, Icon, InputPress, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text, text_input,
};

use super::{Scene, act, field, key, menu};
use crate::content::Align as Side;
use crate::entry::Place;
use crate::sheet::Sheet;
use crate::typing::read_name;

/// Height of the controls. The bar takes a second line for them in a narrow window.
const TALL: f32 = 30.0;
/// A long text opens over the grid while it is written, up to this height.
const TALLEST: f32 = 210.0;

const ALIGNMENTS: [(Side, &str, &str); 3] = [
    (Side::Left, "text-align-left", "Align left"),
    (Side::Center, "text-align-center", "Centre"),
    (Side::Right, "text-align-right", "Align right"),
];
/// The markers, in the order in which notes store them.
const FILLS: [&str; 4] = ["Green fill", "Blue fill", "Rose fill", "Sand fill"];

/// .0 with an arrow back, .00 with an arrow on. Drawn in the stroke of the other icons.
static FEWER: Icon = Icon {
    name: "fewer-decimals",
    view: 284.0,
    body: r#"<g transform="translate(0 14)" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"><circle cx="36" cy="128" r="4" fill="currentColor"/><rect x="76" y="40" width="60" height="96" rx="30"/><path d="M236 200H76M104 172l-28 28 28 28"/></g>"#,
};
static MORE: Icon = Icon {
    name: "more-decimals",
    view: 284.0,
    body: r#"<g transform="translate(0 14)" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"><circle cx="36" cy="128" r="4" fill="currentColor"/><rect x="76" y="40" width="60" height="96" rx="30"/><rect x="176" y="40" width="60" height="96" rx="30"/><path d="M76 200h160M208 172l28 28-28 28"/></g>"#,
};

pub fn view(s: &Scene) -> El {
    let bar = row().key("bar").w_full().flex_wrap().items_center().gaps(4.0, 8.0).px(10.0).pt(5.0).pb(6.0);
    let bar = bar.border_sides([0.0, 0.0, 1.0, 0.0], s.t.line).child(name(s)).child(words(s));
    // Above the grid, over which a long text opens.
    bar.children((!s.sheet.is_readonly()).then(|| tools(s))).paint_order(1)
}

/// The box around something to write in.
fn boxed(t: &Theme, field: El, is_focused: bool) -> El {
    let field = field.radius(R2).fill(t.page);
    if is_focused {
        field.border(1.0, t.accent).outline(1.0, 0.0, t.accent)
    } else {
        field.border(1.0, t.line).hover_border(t.line_strong)
    }
}

/// Shows which cells are selected, and goes to those that are named in it.
fn name(s: &Scene) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let select = |sheet: &mut Sheet| sheet.name.set_selection(0, sheet.name.text.len());
    let own = key(id, "name");
    let field = text_input(&sheet.name, numeral(T2, NORMAL))
        .key(own.clone())
        .label("Cell. Type a name such as B12 to go there.")
        .single_line()
        .size(84.0, TALL)
        .px(7.0)
        .align(Align::Center)
        .align_y(Align::Center)
        .color(if sheet.naming { t.ink } else { t.ink_2 })
        .caret(t.accent, t.selection())
        .no_focus_ring()
        .on_edit_opt(move |w: &mut Window| Some(&mut w.get_mut(id)?.name))
        .on_focus_change(move |w: &mut Window, on: bool, tx: &mut Tx| {
            act(id, w, tx, |sheet| {
                sheet.naming = on;
                if on {
                    select(sheet);
                }
            });
        })
        .on_input_press(move |w: &mut Window, _: &InputPress, tx: &mut Tx| {
            act(id, w, tx, select);
            tx.focus(own.clone(), false);
            true
        })
        .on_input_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let handled = act(id, w, tx, |sheet| {
                let goes = match event.key {
                    Key::Escape => true,
                    Key::Enter => sheet.go_to_name(read_name(sheet.name.text.trim())),
                    _ => return false,
                };
                if goes {
                    sheet.hand = Some(Place::Cell);
                } else {
                    select(sheet);
                }
                true
            });
            handled == Some(true)
        });
    boxed(t, field, sheet.naming)
}

/// What the cell holds, to be read and changed.
fn words(s: &Scene) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let is_focused = sheet.focused && sheet.entry.place == Place::Bar;
    let font = TextStyle { line_height: 20.0, ..ui(T2, NORMAL) };
    let field = field::field(s, Place::Bar, font)
        .label(format!("Text of {}", sheet.target().name()))
        .w_full()
        .min_h(TALL)
        .px(10.0)
        .py(5.0)
        .wrap_anywhere();
    let shown = col().key(key(id, "bar-text")).pin(Some(0.0), Some(0.0), Some(0.0), None).child(field);
    // Only its first line shows otherwise.
    let shown = if is_focused {
        shown.min_h(TALL).max_h(TALLEST).scroll(ScrollSpec::default())
    } else {
        shown.h(TALL).clip_soft(0.0)
    };
    el().key("words").grow(1.0).shrink().flex_basis(220.0).h(TALL).child(boxed(t, shown, is_focused))
}

/// A press on a button leaves the caret where it is.
fn quiet(button: El) -> El {
    button.keyboard_focus_only().preserve_focus_on_press(true)
}

/// A button that shows something other than an icon of the set. It looks like the others.
fn tool(t: &Theme, label: &str, is_on: bool) -> El {
    let base = row()
        .role("button")
        .label(label)
        .help(label.to_owned())
        .focusable(true)
        .press_on_return()
        .min_w(26.0)
        .h(TALL)
        .gap(6.0)
        .center()
        .radius(R2);
    quiet(if is_on { base.checked(true).fill(t.tint) } else { base.hover_fill(t.well) })
}

fn tools(s: &Scene) -> El {
    let Scene { sheet, t, id, .. } = *s;
    let look = sheet.table.cell(sheet.target()).map(|cell| cell.look()).unwrap_or_default();
    let does = |button: El, work: fn(&mut Sheet)| {
        button.on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, work);
        })
    };
    let line = || el().size(1.0, 18.0).mx(5.0).fill(t.line);

    let bold = with_keys(icon_button(t, On::Page, "text-b", "Bold", 18.0, look.bold), Some("Mod+B"));
    let sides = ALIGNMENTS.map(|(side, icon, label)| {
        let button = icon_button(t, On::Page, icon, label, 18.0, look.align == Some(side)).key(icon);
        quiet(button).on_press(move |w: &mut Window, tx: &mut Tx| {
            act(id, w, tx, |sheet| sheet.set_align(side));
        })
    });
    let now = menu::format_of(sheet);
    let name = menu::FORMATS.iter().find(|(format, _)| *format == now).map_or("As typed", |(_, label)| label);
    let own = key(id, "format");
    let format = tool(t, &format!("Format: {name}"), false)
        .key(own.clone())
        .has_popup(HasPopup::Menu)
        .child(text(name).font(ui(T2, NORMAL)).color(t.ink_2).min_w(58.0).pl(8.0).a11y_hidden())
        .child(glyph("caret-down", 12.0, t.ink_2).mr(6.0))
        .on_press(move |w: &mut Window, tx: &mut Tx| menu::choose_format(id, w, own.clone(), tx));
    let decimals = |own: &'static str, label: &str, drawing: &'static Icon| {
        tool(t, label, false).key(own).child(icon(drawing, 20.0).color(t.ink_2))
    };
    let fills = (1u8..).zip(FILLS).map(|(fill, label)| {
        let square = el().size(16.0, 16.0).radius(R1).border(1.0, t.line_strong);
        let square = square.fill(t.marks[usize::from(fill) - 1]);
        tool(t, label, look.fill == Some(fill)).key(format!("fill-{fill}")).child(square).on_press(
            move |w: &mut Window, tx: &mut Tx| {
                act(id, w, tx, |sheet| sheet.set_fill(fill));
            },
        )
    });
    row()
        .key("tools")
        .role("toolbar")
        .label("Look of the cells")
        .items_center()
        .gap(1.0)
        .preserve_focus_on_press(true)
        .child(does(quiet(bold).key("bold"), Sheet::toggle_bold))
        .child(line())
        .children(sides)
        .child(line())
        .child(format)
        .child(does(decimals("fewer", "Fewer decimals", &FEWER), |sheet| sheet.change_decimals(false)))
        .child(does(decimals("more", "More decimals", &MORE), |sheet| sheet.change_decimals(true)))
        .child(line())
        .children(fills)
}
