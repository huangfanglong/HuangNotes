//! What is on screen, and what somebody hears who can't see it.

mod common;

use common::{Screen, open, open_with, sheet};
use huangnotes_base::Window;
use huangnotes_base::testing::{self, settle, words};
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_sheet::{preview, preview_rows, to_csv};
use rune::{Cx, El, col};
use serde_json::{Value, json};

fn note() -> Value {
    json!({
        "cells": { "A1": { "v": "Chapter", "bold": true }, "B2": { "v": "=1/0" },
            "C3": { "v": "1200", "format": "number", "fill": 2 }, "C900": { "v": "far below" } },
        "frozenRows": 1,
        "frozenColumns": 1,
    })
}

#[test]
fn the_grid_has_its_roles_and_every_row_once() {
    let on = open_with(&note(), false, (1000.0, 600.0));
    let shown = words(&on.rt);
    assert!(shown.contains("1,200") && shown.contains("#DIV/0!") && !shown.contains("far below"));
    let all = on.rt.elements();
    let with = |role: &str| all.iter().filter(|part| part.role == role).count();
    assert_eq!((with("grid"), with("toolbar")), (1, 1));
    let rows = |role: &str| {
        let mut own: Vec<i32> = all
            .iter()
            .filter(|part| part.role == role)
            .filter_map(|part| part.key.as_deref()?.rsplit('-').next()?.parse().ok())
            .collect();
        own.sort_unstable();
        own
    };
    let (rows, numbers) = (rows("row"), rows("rowheader"));
    assert_eq!(rows, numbers, "each row and its number once");
    assert!(rows[0] == 1 && rows.windows(2).all(|pair| pair[0] < pair[1]) && rows.len() < 50);
    // Each cell is there once as well, frozen or not.
    let cells: Vec<&str> =
        all.iter().filter(|part| part.role == "gridcell").filter_map(|part| part.key.as_deref()).collect();
    let mut once = cells.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(cells.len(), once.len());
}

#[test]
fn what_is_selected_can_be_heard() {
    let mut on = open_with(&note(), false, (1000.0, 600.0));
    let find = |on: &Screen, test: &dyn Fn(&Value) -> bool| -> Option<Value> {
        fn walk(node: &Value, test: &dyn Fn(&Value) -> bool) -> Option<Value> {
            if test(node) {
                return Some(node.clone());
            }
            match node {
                Value::Array(all) => all.iter().find_map(|node| walk(node, test)),
                Value::Object(all) => all.values().find_map(|node| walk(node, test)),
                _ => None,
            }
        }
        let tree: Value = serde_json::from_str(&on.rt.accessibility_json().to_string()).unwrap();
        walk(&tree, test)
    };
    let named = |name: &'static str| move |node: &Value| node["label"] == name || node["name"] == name;
    assert!(find(&on, &named("Cells")).is_some(), "{}", on.rt.accessibility_json());
    assert!(find(&on, &named("A1")).is_some(), "the field says which cell is selected");
    on.press(&["Shift+ArrowRight"]);
    assert!(find(&on, &named("A1:B1")).is_some());
    on.write("x");
    assert!(find(&on, &named("Text of A1")).is_some());
    let tree = on.rt.accessibility_json().to_string();
    assert!(tree.contains("Press Escape and then Tab to leave the sheet."), "{tree}");
}

#[test]
fn an_empty_note_opens() {
    let on = open_with(&json!({}), false, (1000.0, 600.0));
    assert_eq!((on.name(), on.cells()), ("A1".into(), json!({})));
    let [_, _, width, height] = on.place("canvas");
    assert_eq!((width, height), (42.0 + 26.0 * 104.0, 24.0 + 200.0 * 24.0));
}

#[test]
fn a_large_sheet_draws_only_what_is_in_view() {
    let cells = (0..20_000).map(|row| (format!("A{}", row + 1), json!(row.to_string()))).collect();
    let mut on =
        open_with(&sheet(Value::Object(cells), json!({ "rows": 100_000, "columns": 1000 })), false, (1000.0, 600.0));
    let count = on.rt.elements().len();
    assert!(count < 1200, "{count} elements");
    on.press(&["Mod+ArrowDown"]);
    assert_eq!((on.name(), on.shown(&["A20000"])), ("A20000".into(), vec!["19999".into()]));
    on.press(&["Mod+ArrowDown", "Mod+ArrowRight"]);
    assert_eq!(on.name(), "ALL100000");
    assert!(on.rt.elements().len() < 1200);
    let ([x, y, width, height], [left, top, w, h]) =
        (on.place("ALL100000"), on.place(&format!("cells-{}", on.id.number())));
    assert_eq!((x + width, y + height), (left + w, top + h), "the very last cell lies in the corner");
}

#[test]
fn the_line_below_adds_up_and_explains_errors() {
    let mut on = open(json!({ "A1": "1", "A2": "2", "A3": "x", "B1": "=1/0", "B2": "2027-01-01" }));
    assert_eq!((on.words("sums"), on.words("error")), (String::new(), String::new()));
    on.drag_between("A1", "A4");
    assert_eq!(on.words("sums"), "Count 3 Sum 3 Average 1.5");
    on.click("B2");
    on.press(&["Shift+ArrowDown"]);
    assert_eq!(on.words("sums"), "Count 1", "a sum of dates would mean nothing");
    on.click("B1");
    assert!(on.words("error").starts_with("#DIV/0! "), "{}", on.words("error"));
    on.press(&["F2"]);
    assert_eq!(on.words("error"), "");
}

#[test]
fn text_runs_on_over_empty_cells_until_something_is_in_its_way() {
    let mut on = open(json!({ "A1": "a text that is longer than two of the columns are", "A2": "short" }));
    let lines = |on: &Screen, cell: &str| on.part(cell).unwrap().rect;
    let text = |on: &Screen| {
        let is_it = |part: &rune::ElementInfo| {
            part.path.contains("canvas") && part.text.as_deref().is_some_and(|text| text.starts_with("a text"))
        };
        on.rt.elements().into_iter().find(is_it).unwrap().rect
    };
    assert!(text(&on)[2] > 208.0 && text(&on)[0] == lines(&on, "A1")[0] + 7.0);
    on.click("C1");
    on.write("x");
    on.press(&["Enter"]);
    assert_eq!(on.shown(&["A1", "C1"])[1], "x");
    // Where the first column is out of view, the rest of its text still shows.
    on.press(&["Delete"]);
    let (x, y) = on.middle("D5");
    on.click("C1");
    on.press(&["Delete"]);
    on.rt.wheel_xy(x, y, -400.0, 0.0);
    testing::wait(&mut on.rt, 1.0);
    assert!(on.has("A1") || on.words("tail").starts_with("a text"), "{}", words(&on.rt));
}

#[test]
fn numbers_that_do_not_fit_are_hidden_and_long_texts_are_cut() {
    let on = open_with(
        &sheet(
            json!({ "A1": "123456789", "B1": "=2/3", "A2": "=1/3", "A3": "long enough", "B3": "x" }),
            json!({ "widths": { "A": 40, "B": 50 } }),
        ),
        false,
        (1000.0, 600.0),
    );
    let shown = on.shown(&["A1", "B1", "A2", "A3"]);
    assert!(shown[0].chars().all(|c| c == '#') && !shown[0].is_empty(), "{shown:?}");
    assert_eq!((&shown[1][..], &shown[2][..], &shown[3][..]), ("0.667", "0.33", "long enough"));
}

#[test]
fn a_narrow_window_puts_the_buttons_below_and_keeps_the_grid() {
    let on = open_with(&note(), false, (520.0, 400.0));
    let ([_, name, ..], [_, tools, ..], [_, words, ..]) =
        (on.place(&format!("name-{}", on.id.number())), on.place("tools"), on.place("words"));
    assert!(words == name && tools >= name + 34.0, "{name} {words} {tools}");
    let [_, _, _, height] = on.place(&format!("cells-{}", on.id.number()));
    assert!(height > 200.0, "{height}");
}

#[test]
fn a_small_window_freezes_no_more_than_leaves_room() {
    let content = json!({ "cells": {}, "frozenRows": 12, "frozenColumns": 6 });
    let on = open_with(&content, false, (520.0, 300.0));
    let frozen = on.place("top")[3] - 24.0;
    let [_, _, width, height] = on.place(&format!("cells-{}", on.id.number()));
    assert!(frozen > 0.0 && frozen <= (height - 24.0) * 0.7, "{frozen} of {height}");
    assert!(on.place("side")[2] <= width * 0.75);
}

#[test]
fn colours_follow_the_theme() {
    let mut on = open_with(&note(), false, (1000.0, 600.0));
    let light = on.part("C3").unwrap().fill;
    assert_eq!(light, on.rt.state.theme.marks[1]);
    on.rt.update(|w, _| w.theme = Theme::new(true, Accent::Slate));
    settle(&mut on.rt);
    testing::wait(&mut on.rt, 0.5);
    let dark = on.part("C3").unwrap().fill;
    assert!(dark == on.rt.state.theme.marks[1] && dark != light);
}

#[test]
fn a_formula_with_today_moves_on_at_midnight() {
    let mut on = open(json!({ "A1": "=TODAY()" }));
    // More than a day goes by on the clock of the window. The one on the wall says the same
    // day, so nothing may change and nothing may be saved.
    for _ in 0..25 {
        on.rt.frame(3600.0);
    }
    settle(&mut on.rt);
    assert_eq!((on.shown(&["A1"]), on.edits()), (vec![huangnotes_base::time::today()], 0));
}

fn picture(w: &Window, _: &mut Cx<Window>) -> El {
    let content = json!({ "cells": { "A1": { "v": "Name" }, "B1": { "v": "Age" }, "A2": { "v": "Mai" }, "B2": { "v": "=30+1" },
        "A40": { "v": "far below" } } });
    let wide: serde_json::Map<String, Value> =
        ('A'..='L').map(|c| (format!("{c}1"), json!({ "v": "somewhat longer than usual" }))).collect();
    let mut wide = json!({ "cells": wide });
    wide["cells"]["A2"] =
        json!({ "v": "a text that is so long that nobody would want to see all of it here ".repeat(3) });
    let page = col()
        .w(600.0)
        .child(col().key("small").w_full().child(preview(&content, w)))
        .child(col().key("wide").w_full().child(preview(&wide, w)))
        .child(col().key("all").w_full().child(preview_rows(&content, 60, w)))
        .child(col().key("nothing").w_full().child(preview(&json!({}), w)));
    rune::el().child(page)
}

#[test]
fn a_small_table_stands_for_a_sheet_in_other_notes() {
    let mut rt = testing::open(picture, (800.0, 1600.0), |_| {});
    let inside = |rt: &rune::Runtime<Window>, key: &str| {
        let all = rt.elements();
        let part = all.iter().find(|part| part.key.as_deref() == Some(key)).unwrap();
        let path = format!("{}/", part.path);
        all.iter().filter(|own| own.path.starts_with(&path)).cloned().collect::<Vec<_>>()
    };
    let small = inside(&rt, "small");
    let texts: Vec<_> = small.iter().filter_map(|part| part.text.clone()).filter(|text| !text.is_empty()).collect();
    assert_eq!(texts, ["Name", "Age", "Mai", "31"]);
    let table = small.iter().find(|part| part.role == "table").unwrap().rect;
    assert_eq!(table[2], 600.0, "as wide as the page");
    let bar = |rt: &rune::Runtime<Window>, key: &str| {
        inside(rt, key).iter().find(|part| part.key.as_deref() == Some("scroll")).unwrap().rect[3]
    };
    assert_eq!((bar(&rt, "small"), bar(&rt, "wide")), (0.0, 12.0), "a bar only where it is needed");
    let thumb = small.iter().find(|part| part.key.as_deref() == Some("thumb")).unwrap().rect;
    assert_eq!(thumb[2] * thumb[3], 0.0);
    assert!(inside(&rt, "all").iter().any(|part| part.text.as_deref() == Some("far below")));
    assert!(inside(&rt, "nothing").iter().all(|part| part.text.as_deref().unwrap_or_default().is_empty()));

    // Columns get no wider than 220, there are at most eight, and the rest is scrolled to.
    let wide = inside(&rt, "wide");
    assert_eq!(wide.iter().filter(|part| part.text.as_deref() == Some("somewhat longer than usual")).count(), 8);
    let table = wide.iter().find(|part| part.role == "table").unwrap().rect;
    assert!(table[2] > 600.0 && table[2] <= 8.0 * 220.0, "{table:?}");
    let thumb = wide.iter().find(|part| part.key.as_deref() == Some("thumb")).unwrap().rect;
    assert!(thumb[3] == 12.0 && thumb[2] < 600.0, "{thumb:?}");
    let from = (thumb[0] + 20.0, thumb[1] + 6.0);
    rt.pointer_move(from.0, from.1);
    rt.pointer_down(from.0, from.1);
    settle(&mut rt);
    rt.pointer_move(from.0 + 60.0, from.1);
    settle(&mut rt);
    rt.pointer_up(from.0 + 60.0, from.1);
    settle(&mut rt);
    let moved = inside(&rt, "wide").iter().find(|part| part.role == "table").unwrap().rect[0];
    assert!(moved < table[0] - 60.0, "{moved}");
}

#[test]
fn a_sheet_is_written_for_other_programs() {
    let content = json!({ "cells": { "A1": { "v": "say \"hi\", you" }, "B1": { "v": "1234.5", "format": "number" }, "B2": { "v": "=B1*2" } } });
    assert_eq!(to_csv(&content), "\"say \"\"hi\"\", you\",1234.5\r\n,2469\r\n");
    assert_eq!(to_csv(&json!({})), "");
}

#[test]
fn no_content_is_too_strange_to_open() {
    let strange = [
        json!(null),
        json!([1, 2]),
        json!("text"),
        json!({ "cells": [1], "widths": 5, "rows": "many", "columns": null }),
        json!({ "cells": { "A1": null, "A2": 5, "A3": { "v": 7 }, "A4": { "v": { "x": 1 } }, "a5": { "v": "x" }, "": {}, "A0": {} } }),
        json!({ "rows": 0, "columns": 0, "frozenRows": 5, "frozenColumns": 5 }),
        json!({ "rows": -3, "columns": 1e300, "frozenRows": 1e9, "frozenColumns": -1, "widths": { "A": -5, "B": 1e9, "?": 3 } }),
        json!({ "cells": { "A1": { "v": "x", "fill": 200, "align": "up", "format": "odd", "decimals": 99, "bold": "yes" } } }),
        json!({ "cells": { "A1": { "v": "\u{0}\u{202e}abc\u{200d}👩‍👩‍👧‍👦\n\r\t" }, "B1": { "v": "=A1:ZZZ99999999*(((" }, "C1": { "v": "=\"" } } }),
    ];
    for content in strange {
        let mut on = open_with(&content, false, (900.0, 500.0));
        on.press(&["ArrowDown", "ArrowRight", "Mod+A", "Mod+End", "Mod+Shift+Home", "Mod+C", "Shift+Space", "Mod+D"]);
        on.press(&["Mod+Home", "F2", "Enter"]);
        on.write("fine");
        on.press(&["Enter", "PageDown", "PageUp"]);
        assert_eq!(on.cells()["A2"]["v"], "fine", "in {content}");
    }
}

#[test]
fn a_window_without_room_draws_what_fits() {
    let mut on = open_with(&note(), false, (120.0, 90.0));
    on.press(&["ArrowDown", "ArrowRight", "PageDown", "Mod+End", "Mod+Home"]);
    on.write("x");
    on.press(&["Enter"]);
    assert_eq!(on.cells()["A1"]["v"], "x");
}

#[test]
fn what_other_versions_have_stored_is_kept() {
    let content = json!({ "type": "sheet", "cells": { "A1": { "v": "x", "note": "later" }, "ZZZ9": { "v": "beyond" } },
        "widths": { "B": 60 }, "rows": 300, "columns": 30, "frozenRows": 0, "frozenColumns": 0, "charts": [1, 2] });
    let mut on = open_with(&content, false, (1000.0, 600.0));
    assert_eq!(on.content(), content);
    on.write("y");
    on.press(&["Enter"]);
    let mut expected = content;
    expected["cells"]["A1"]["v"] = "y".into();
    assert_eq!(on.content(), expected);
}
