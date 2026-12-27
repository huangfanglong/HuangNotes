//! Sketches in pictures: `cargo run -p huangnotes-sketch --example drawings -- --scene dark --settle --scale 1 --snap sketch.png`
use huangnotes_base::theme::{Accent, Theme};
use huangnotes_base::ui::overlays;
use huangnotes_base::{Id, Window, testing};
use huangnotes_sketch::Sketch;
use rune::{Cx, El, el};
use serde_json::{Value, json};

struct Shown(Value);

/// The tool itself instead of what a note shows.
struct Open(Id<Sketch>);

fn page(w: &Window, cx: &mut Cx<Window>) -> El {
    if w.has::<Open>() {
        let sketch = huangnotes_sketch::view(w.the::<Open>().0, w, cx);
        return el().w_full().h_full().fill(w.theme.page).child(sketch).children(overlays(w));
    }
    let drawn = huangnotes_sketch::preview(&w.the::<Shown>().0, w);
    el().w_full().h_full().fill(w.theme.page).center().child(drawn)
}

fn elements() -> Value {
    let text = |id: &str, x: f64, y: f64, words: &str, font: Value, size: f64, more: Value| {
        let mut one = json!({
            "id": id, "type": "text", "x": x, "y": y, "width": 200, "height": size * 1.25 * words.lines().count() as f64,
            "text": words, "originalText": words, "fontSize": size, "fontFamily": font, "lineHeight": 1.25, "seed": 1, "version": 1,
        });
        more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
        one
    };
    let mut all = vec![];
    let fills = ["solid", "hachure", "cross-hatch", "zigzag"];
    for (i, kind) in ["rectangle", "diamond", "ellipse"].iter().enumerate() {
        for (j, fill) in fills.iter().enumerate() {
            all.push(json!({
                "id": format!("{kind}{j}"), "type": kind, "x": j * 150, "y": i * 110, "width": 120, "height": 80, "seed": 7 + i * 4 + j, "version": 1,
                "backgroundColor": (["#ffc9c9", "#b2f2bb", "#a5d8ff", "#ffec99"][j]), "fillStyle": fill, "strokeColor": (["#1e1e1e", "#e03131", "#2f9e44", "#1971c2"][j]),
                "strokeWidth": ([2, 1, 2, 4][j]), "strokeStyle": (["solid", "dashed", "dotted", "solid"][j]), "roughness": ([1, 1, 0, 2][j]),
                "roundness": if j % 2 == 0 { json!({ "type": if i == 1 { 2 } else { 3 } }) } else { Value::Null }, "angle": if j == 3 { 0.3 } else { 0.0 },
                "opacity": if j == 1 { 50 } else { 100 },
            }));
        }
    }
    let heads = [
        "arrow",
        "bar",
        "circle",
        "circle_outline",
        "triangle",
        "triangle_outline",
        "diamond",
        "diamond_outline",
        "crowfoot_one",
        "crowfoot_many",
        "crowfoot_one_or_many",
    ];
    for (i, head) in heads.iter().enumerate() {
        all.push(json!({
            "id": head, "type": "arrow", "x": 620, "y": i * 30, "points": [[0, 0], [70, if i % 2 == 0 { 20 } else { -12 }], [160, 4]], "seed": 40 + i, "version": 1,
            "startArrowhead": null, "endArrowhead": head, "roundness": { "type": 2 }, "strokeStyle": (["solid", "dashed", "dotted"][i % 3]),
        }));
    }
    let wave: Vec<Value> = (0..60)
        .map(|i| json!([i as f64 * 3.0, (i as f64 / 5.0).sin() * 24.0 + (i as f64 / 2.0).cos() * 4.0]))
        .collect();
    all.push(json!({ "id": "hand", "type": "freedraw", "x": 0, "y": 370, "points": wave, "simulatePressure": true, "pressures": [], "strokeColor": "#9c36b5", "seed": 3, "version": 1 }));
    all.push(json!({ "id": "thick", "type": "freedraw", "x": 200, "y": 370, "points": wave, "simulatePressure": true, "pressures": [], "strokeWidth": 4, "opacity": 60, "angle": 0.4, "seed": 3, "version": 1 }));
    all.push(json!({ "id": "loop", "type": "line", "x": 420, "y": 340, "points": [[0, 0], [90, 10], [120, 60], [30, 80], [0, 0]], "roundness": { "type": 2 }, "backgroundColor": "#eebefa", "fillStyle": "hachure", "seed": 9, "version": 1 }));
    all.push(json!({ "id": "said", "type": "arrow", "x": 620, "y": 360, "points": [[0, 0], [100, 60], [200, 0]], "roundness": { "type": 2 }, "seed": 5, "version": 1, "strokeStyle": "dashed", "boundElements": [{ "id": "says", "type": "text" }] }));
    all.push(text(
        "says",
        0.0,
        0.0,
        "leads to",
        json!(5),
        20.0,
        json!({ "containerId": "said", "width": 76, "textAlign": "center", "verticalAlign": "middle" }),
    ));
    all.push(json!({ "id": "corner", "type": "arrow", "x": 850, "y": 10, "points": [[0, 0], [60, 0], [60, 90], [130, 90]], "elbowed": true, "seed": 5, "version": 1 }));
    all.push(text("t1", 0.0, 430.0, "Excalifont: the harbour lay still", json!(5), 20.0, json!({})));
    all.push(text("t2", 0.0, 460.0, "Nunito: Đêm ấy trời đổ mưa", json!(6), 20.0, json!({ "strokeColor": "#e03131" })));
    all.push(text("t3", 0.0, 490.0, "Lilita One", json!(7), 28.0, json!({})));
    all.push(text("t4", 0.0, 530.0, "Comic Shanns 0123", json!(8), 20.0, json!({})));
    all.push(text(
        "t5",
        340.0,
        430.0,
        "Garamond, turned\nby a little",
        json!("garamond"),
        28.0,
        json!({ "angle": -0.15, "width": 220, "textAlign": "center" }),
    ));
    all.push(text("t6", 340.0, 520.0, "雨下了一夜。Quay & wall", json!(5), 20.0, json!({})));
    all.push(json!({ "id": "plan", "type": "frame", "x": 850, "y": 180, "width": 200, "height": 140, "name": "Plan", "seed": 1, "version": 1 }));
    all.push(json!({ "id": "cut", "type": "ellipse", "x": 960, "y": 260, "width": 140, "height": 100, "frameId": "plan", "backgroundColor": "#ffd8a8", "seed": 12, "version": 1 }));
    all.push(json!({ "id": "own", "type": "frame", "x": 850, "y": 360, "width": 200, "height": 120, "name": null, "strokeColor": "#1971c2", "strokeWidth": 6, "customData": { "line": true, "fit": true }, "seed": 1, "version": 1 }));
    all.push(json!({ "id": "photo", "type": "image", "x": 870, "y": 380, "width": 90, "height": 70, "fileId": "none", "seed": 1, "version": 1, "roundness": { "type": 3 } }));
    all.into()
}

fn begin(w: &mut Window) {
    w.set(Shown(json!({ "type": "sketch", "elements": elements() })));
}

fn open(w: &mut Window) {
    let id = w.add(Sketch::new(&json!({ "type": "sketch", "elements": elements() }), false));
    w.set(Open(id));
}

fn main() {
    let mut spec = testing::spec(page, (1160.0, 640.0));
    spec.scenes = &[
        ("light", begin),
        ("stroke", |w| {
            let wave: Vec<Value> = (0..60)
                .map(|i| json!([i as f64 * 15.0, (i as f64 / 5.0).sin() * 120.0 + (i as f64 / 2.0).cos() * 20.0]))
                .collect();
            let one = json!({ "id": "hand", "type": "freedraw", "x": 0, "y": 0, "points": wave, "simulatePressure": true, "pressures": [], "strokeWidth": 10, "seed": 3, "version": 1 });
            w.set(Shown(json!({ "type": "sketch", "elements": [one] })));
        }),
        ("tool", open),
        ("tool-dark", |w| {
            open(w);
            w.theme = Theme::new(true, Accent::Pine);
        }),
        ("dark", |w| {
            begin(w);
            w.theme = Theme::new(true, Accent::Pine);
        }),
    ];
    spec.init = || {
        let mut w = Window::new(page);
        begin(&mut w);
        w
    };
    rune::App::new(spec).run();
}
