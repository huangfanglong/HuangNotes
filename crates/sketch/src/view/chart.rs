//! What to make of numbers that were pasted.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::fonts::{NORMAL, T2, ui as style};
use huangnotes_base::ui::dialog::Dialog;
use huangnotes_base::ui::{self, Plain, R3};
use huangnotes_base::{Id, Window};
use rune::{El, Tx, col, el, row, text};

use super::{Does, act, key};
use crate::math::pt;
use crate::paint::{Eye, Painter};
use crate::pictures::Pictures;
use crate::scene::Scene;
use crate::state::Sketch;
use crate::svg;
use crate::table::{self, Chart};

/// Of a chart to choose.
const SIZE: (f64, f64) = (210.0, 170.0);

pub fn view(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Option<El> {
    let (table, _) = sketch.ui.table.as_ref()?;
    let t = &w.theme;
    let choice = |chart: Chart, label: &'static str, name: &str| {
        // The same colour as long as the choice is open.
        let elements = table::draw(table, chart, pt(0.0, 0.0), 2);
        let scene = Scene::new(elements.into_iter().map(Rc::new).collect());
        let area = svg::area(&scene, scene.all()).grown(8.0);
        let (pictures, nothing) = (Pictures::default(), HashSet::new());
        let eye = Eye::around(area, SIZE.0, SIZE.1, 1.0);
        let painter = Painter::new(&scene, &pictures, eye, t.dark, &nothing);
        let drawn = el().size(SIZE.0 as f32, SIZE.1 as f32).clip_soft(0.0).children(painter.all(area)).inert();
        let base = col()
            .key(key(id, name))
            .role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
            .gap(4.0)
            .padding(8.0);
        let base = base.items_center().radius(R3).border(1.0, t.line).hover_fill(t.panel).child(drawn);
        base.child(text(label).font(style(T2, NORMAL)).color(t.ink).a11y_hidden()).does(id, move |sketch, _, _| {
            if let Some((table, at)) = sketch.ui.table.take() {
                let colour = crate::chance::integer() as usize;
                let elements = table::draw(&table, chart, pt(0.0, 0.0), colour).into_iter().map(Rc::new).collect();
                sketch.close();
                sketch.put_elements(elements, HashMap::new(), at, true);
            }
        })
    };
    let body = row().gap(12.0).child(choice(Chart::Bars, "Bars", "chart-bars")).child(choice(
        Chart::Line,
        "Line",
        "chart-line",
    ));
    let plain = ui::button(t, Plain, "Only the text").key(key(id, "chart-text")).does(id, |sketch, _, _| {
        if let Some((table, at)) = sketch.ui.table.take() {
            sketch.close();
            sketch.add_words(&table.words, at, true);
        }
    });
    let close = move |w: &mut Window, tx: &mut Tx| {
        act(id, w, tx, |sketch, _, _| {
            sketch.ui.table = None;
            sketch.close();
        });
        tx.focus(key(id, "canvas"), false);
    };
    Some(Dialog::new("sketch-chart", "Paste as a chart").width(520.0).build(t, body, vec![plain], close))
}
