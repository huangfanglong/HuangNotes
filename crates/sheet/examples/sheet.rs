//! A sheet with a bit of everything:
//! `cargo run -p huangnotes-sheet --example sheet -- --scene dark --settle --scale 1 --snap sheet.png`
//!
//! `--script crates/sheet/examples/formula.json` types into it before the picture is taken.

use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::{Id, Window, testing, ui};
use huangnotes_sheet::{Sheet, enter, preview, view};
use rune::{Cx, El, Tx, col, el};
use serde_json::{Value, json};

struct Shown(Id<Sheet>);
/// The small tables that notes show are on the page instead.
struct Small;

fn chapters() -> Value {
    let mut cells = json!({
        "A1": { "v": "Chapter", "bold": true }, "B1": { "v": "Words", "bold": true, "align": "right" },
        "C1": { "v": "Goal", "bold": true, "align": "right" }, "D1": { "v": "Done", "bold": true, "align": "right" },
        "E1": { "v": "Due", "bold": true, "align": "right" }, "F1": { "v": "Notes", "bold": true },
        "A2": { "v": "The ferry" }, "B2": { "v": "4120", "format": "number" }, "F2": { "v": "Đêm ấy trời đổ mưa, and the ferry was late again" },
        "A3": { "v": "Rain", "fill": 1 }, "B3": { "v": "3875", "format": "number" }, "F3": { "v": "雨下了一夜。" },
        "A4": { "v": "A letter from home", "fill": 2 }, "B4": { "v": "2950", "format": "number" },
        "F4": { "v": "Too short?", "align": "center" }, "G4": { "v": "true" },
        "A5": { "v": "The mountain road goes on and on", "fill": 3 }, "B5": { "v": "5210", "format": "number" },
        "A6": { "v": "Morning", "fill": 4 }, "B6": { "v": "0", "format": "number" }, "F6": { "v": "=B6/A6" },
        "A8": { "v": "Together", "bold": true }, "B8": { "v": "=SUM(B2:B6)", "format": "number", "bold": true },
        "C8": { "v": "=SUM(C2:C6)", "format": "number", "bold": true }, "D8": { "v": "=B8/C8", "format": "percent" },
        "F8": { "v": "=1/3" }, "G8": { "v": "123456789012" },
        "A10": { "v": "A text that is long enough to run on over all of the empty cells to the right of it, and on, until it ends" }
    });
    for row in 2..=6 {
        cells[format!("C{row}")] = json!({ "v": "4000", "format": "number" });
        cells[format!("D{row}")] = json!({ "v": format!("=B{row}/C{row}"), "format": "percent" });
        cells[format!("E{row}")] = json!({ "v": format!("2027-0{}-15", row) });
    }
    json!({ "type": "sheet", "cells": cells, "widths": { "A": 168, "B": 84, "C": 84, "D": 72, "F": 180 } })
}

fn frozen() -> Value {
    let mut content = chapters();
    content["frozenRows"] = json!(1);
    content["frozenColumns"] = json!(1);
    content
}

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    cx.help_look(ui::help_look(&w.theme));
    let shown = if w.has::<Small>() {
        col().padding(40.0).w(660.0).gap(24.0).child(preview(&chapters(), w)).child(preview(&small(), w))
    } else {
        view(w.the::<Shown>().0, w, cx)
    };
    el().w_full().h_full().fill(w.theme.page).child(shown).children(ui::overlays(w))
}

fn small() -> Value {
    json!({ "cells": { "A1": { "v": "Name" }, "B1": { "v": "Age" }, "A2": { "v": "Mai" }, "B2": { "v": "31" } } })
}

fn show(w: &mut Window, content: &Value, readonly: bool) {
    let id = w.add(Sheet::new(content, readonly));
    w.set(Shown(id));
    enter(id, &mut Tx::default());
}

fn main() {
    let mut spec = testing::spec(page, (1000.0, 620.0));
    spec.scenes = &[
        ("light", |w| show(w, &chapters(), false)),
        ("dark", |w| {
            show(w, &chapters(), false);
            w.theme = Theme::new(true, Accent::Pine);
        }),
        ("frozen", |w| show(w, &frozen(), false)),
        ("frozen-dark", |w| {
            show(w, &frozen(), false);
            w.theme = Theme::new(true, Accent::Slate);
        }),
        ("readonly", |w| show(w, &chapters(), true)),
        ("empty", |w| show(w, &json!({}), false)),
        ("preview", |w| w.set(Small)),
        ("preview-dark", |w| {
            w.set(Small);
            w.theme = Theme::new(true, Accent::Pine);
        }),
    ];
    spec.init = || {
        let mut w = Window::new(page);
        show(&mut w, &chapters(), false);
        w
    };
    rune::App::new(spec).run();
}
