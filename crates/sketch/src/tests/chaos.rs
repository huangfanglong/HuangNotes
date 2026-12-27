//! Contents that nobody would write, and people who press everything.

use huangnotes_base::testing;
use serde_json::{Value, json};

use super::Page;
use crate::{Export, Sketch, to_png, to_svg};

#[test]
fn strange_contents_do_no_harm() {
    let strange = [
        json!([null, 5, "x", {}, { "id": 7 }, { "type": "rectangle" }, { "id": "", "type": "ellipse" }]),
        json!([{ "id": "a", "type": "rectangle", "x": "left", "width": null, "height": [], "groupIds": "g", "boundElements": 3 }]),
        json!([{ "id": "a", "type": "rectangle", "x": 1e300, "y": -1e300, "width": 1e200, "height": -5, "strokeWidth": -3, "opacity": 900 }]),
        json!([{ "id": "a", "type": "text", "text": "x", "containerId": "a", "boundElements": [{ "id": "a", "type": "text" }], "fontSize": 0, "lineHeight": 0 }]),
        json!([{ "id": "a", "type": "frame", "frameId": "a", "width": 0, "height": 0 }, { "id": "b", "type": "text", "text": "", "frameId": "a" }]),
        json!([{ "id": "a", "type": "arrow", "points": [], "startBinding": { "elementId": "a" }, "endBinding": 4, "elbowed": true, "fixedSegments": [{}] }]),
        json!([{ "id": "a", "type": "line", "points": [[0, 0], [1e18, null], [5], [3, 3]], "backgroundColor": "nothing", "fillStyle": "plaid" }]),
        json!([{ "id": "a", "type": "freedraw", "points": [[0, 0]], "pressures": [1, 2, 3], "simulatePressure": false }]),
        json!([{ "id": "a", "type": "image", "width": 10, "height": 10, "scale": [0, 0], "crop": { "x": 0, "y": 0, "width": 0, "height": 0, "naturalWidth": 0, "naturalHeight": 0 } }]),
        json!([{ "id": "a", "type": "diamond", "width": 0.0001, "height": 0, "angle": 1e9, "roundness": { "type": 9 }, "roughness": 1e6, "seed": -1 }]),
        json!([{ "id": "a", "type": "ellipse", "width": 100, "height": 50 }, { "id": "a", "type": "ellipse", "width": 100, "height": 50 }]),
    ];
    for elements in strange {
        let content =
            json!({ "elements": elements, "background": 5, "images": [], "fonts": { "a": 1 }, "preview": null });
        let mut page = Page::new(content.clone());
        for key in [
            "Mod+A",
            "ArrowRight",
            "Shift+H",
            "Mod+D",
            "Mod+G",
            "Mod+Shift+G",
            "Mod+C",
            "Alt+/",
            "Mod+]",
            "Mod+Shift+>",
            "Enter",
            "Escape",
            "Mod+Z",
            "Mod+Y",
        ] {
            page.key(key);
        }
        page.key("Mod+A");
        page.drag((600.0, 450.0), (650.0, 480.0));
        page.sketch().read();
        page.change(move |_| {
            huangnotes_base::tasks::spawn(async move {
                // Something this large makes no picture, which is all right.
                let _ = to_png(&content, &Export::default()).await;
                to_svg(&content, &Export::default()).await;
            });
        });
        assert!(page.sketch().room.is_some());
    }
}

/// Numbers that are the same every time.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }

    fn place(&mut self) -> (f64, f64) {
        (260.0 + self.throw(80) as f64 * 10.0, 100.0 + self.throw(70) as f64 * 10.0)
    }
}

/// The elements without what says when they were changed.
fn plain(page: &mut Page) -> Vec<Value> {
    let mut all = page.elements();
    for one in &mut all {
        for name in ["version", "versionNonce", "updated"] {
            one.as_object_mut().unwrap().remove(name);
        }
    }
    all
}

/// What is different between two states of the elements.
fn differences(a: &[Value], b: &[Value]) -> String {
    let names = |all: &[Value]| {
        all.iter().map(|one| one["id"].as_str().unwrap().chars().take(4).collect()).collect::<Vec<String>>()
    };
    if names(a) != names(b) {
        return format!("{:?} instead of {:?}", names(a), names(b));
    }
    let fields = |(a, b): (&Value, &Value)| {
        let (a, b) = (a.as_object().unwrap().clone(), b.as_object().unwrap().clone());
        let all: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
        let other = all.into_iter().filter(|name| a.get(*name) != b.get(*name));
        other
            .map(|name| format!("{} {name}: {:?} instead of {:?}", a["id"], a.get(name), b.get(name)))
            .collect::<Vec<_>>()
    };
    a.iter().zip(b).flat_map(fields).collect::<Vec<_>>().join("; ")
}

/// The same but for a trace. An arrow never holds on to exactly the middle of a side.
fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 0.0003,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(name, one)| b.get(name).is_some_and(|other| near(one, other)))
        }
        _ => a == b,
    }
}

/// Elements that name each other do so on both sides, and their order has names that the
/// old version can sort by.
fn faults(all: &[Value]) -> Vec<String> {
    let find = |id: &Value| all.iter().find(|one| one["id"] == *id);
    let holds = |one: &Value, id: &Value| {
        one["boundElements"].as_array().is_some_and(|all| all.iter().any(|bound| bound["id"] == *id))
    };
    let mut out = Vec::new();
    for one in all {
        let id = &one["id"];
        for bound in one["boundElements"].as_array().into_iter().flatten() {
            let back = find(&bound["id"]).is_some_and(|other| {
                let ends =
                    [&other["startBinding"]["elementId"], &other["endBinding"]["elementId"], &other["containerId"]];
                ends.contains(&id)
            });
            if !back {
                out.push(format!("{id} holds {bound}, which doesn't know"));
            }
        }
        for (name, holder) in [
            ("containerId", &one["containerId"]),
            ("start", &one["startBinding"]["elementId"]),
            ("end", &one["endBinding"]["elementId"]),
        ] {
            if !holder.is_null() && !find(holder).is_some_and(|holder| holds(holder, id)) {
                out.push(format!("{id} is held by {holder} ({name}), which doesn't know"));
            }
        }
        if !one["frameId"].is_null() && find(&one["frameId"]).is_none() {
            out.push(format!("{id} is in a frame that isn't there"));
        }
        for name in ["x", "y", "width", "height", "angle"] {
            if !one[name].as_f64().is_some_and(f64::is_finite) {
                out.push(format!("{id} has {name} {}", one[name]));
            }
        }
    }
    let order: Vec<&str> = all.iter().map(|one| one["index"].as_str().unwrap_or_default()).collect();
    if !order.is_sorted_by(|a, b| a < b) {
        out.push(format!("in no order: {order:?}"));
    }
    out
}

fn press_everything(seed: u64) {
    const KEYS: [&str; 44] = [
        "R",
        "D",
        "O",
        "A",
        "L",
        "P",
        "T",
        "E",
        "F",
        "V",
        "Q",
        "ArrowUp",
        "ArrowLeft",
        "Shift+ArrowDown",
        "Mod+A",
        "Mod+D",
        "Mod+G",
        "Mod+Shift+G",
        "Mod+Shift+L",
        "Mod+[",
        "Mod+]",
        "Mod+Shift+[",
        "Mod+Shift+]",
        "Shift+H",
        "Shift+V",
        "Mod+Alt+C",
        "Mod+Alt+V",
        "Mod+Shift+>",
        "Mod+Shift+<",
        "Mod+Shift+ArrowLeft",
        "Mod+Shift+ArrowDown",
        "Mod+ArrowRight",
        "Mod+ArrowDown",
        "Alt+ArrowLeft",
        "Mod+Enter",
        "Enter",
        "Escape",
        "Delete",
        "Mod+'",
        "Alt+S",
        "Mod+Z",
        "Mod+Y",
        "Mod+=",
        "Mod+-",
    ];
    let mut dice = Dice(seed);
    let words = json!({ "id": "t", "type": "text", "x": 300, "y": 40, "width": 44, "height": 25, "text": "Quay", "originalText": "Quay", "fontSize": 20, "fontFamily": 5 });
    let square = |id: &str, x: i32| json!({ "id": id, "type": "rectangle", "x": x, "y": 0, "width": 100, "height": 100, "backgroundColor": "#a5d8ff" });
    let mut page = Page::new(json!({ "elements": [square("a", 0), square("b", 200), words] }));
    let first = plain(&mut page);
    for _ in 0..60 {
        match dice.throw(10) {
            0..=4 => page.key(KEYS[dice.throw(KEYS.len() as u64) as usize]),
            5 | 6 => {
                let (from, to) = (dice.place(), dice.place());
                page.drag(from, to);
            }
            7 => {
                let (x, y) = dice.place();
                page.click(x, y);
            }
            8 => {
                let (x, y) = dice.place();
                page.double_click(x, y);
                if page.sketch().writing.is_some() {
                    page.write("Sea");
                }
            }
            _ => {
                page.hold(dice.throw(3) == 0, dice.throw(3) == 0, dice.throw(3) == 0);
                let (from, to) = (dice.place(), dice.place());
                page.drag(from, to);
                page.hold(false, false, false);
            }
        }
    }
    // Everything can be taken back, and done again.
    for _ in 0..4 {
        page.key("Escape");
    }
    let last = plain(&mut page);
    let content = page.sketch().read();
    assert_eq!(faults(&page.elements()), Vec::<String>::new(), "seed {seed}");
    if let Ok(folder) = std::env::var("KEEP") {
        // To be opened with the old version.
        std::fs::write(std::path::Path::new(&folder).join(format!("{seed}.json")), content.to_string()).unwrap();
    }
    // Stored and opened again, it is the same.
    let again = Sketch::new(&content, false).read();
    let same = again["elements"].as_array().unwrap().iter().zip(&page.elements()).all(|(a, b)| near(a, b));
    assert!(same, "seed {seed}: opened again {}", differences(again["elements"].as_array().unwrap(), &page.elements()));
    let mut steps = 0;
    while page.sketch().history.can_undo() {
        page.sketch().go(true);
        steps += 1;
    }
    let now = differences(&plain(&mut page), &first);
    assert!(now.is_empty(), "seed {seed}: back to the beginning {now}");
    assert_eq!(faults(&page.elements()), Vec::<String>::new(), "seed {seed}");
    (0..steps).for_each(|_| page.sketch().go(false));
    let now = differences(&plain(&mut page), &last);
    assert!(now.is_empty(), "seed {seed}: and to the end again {now}");
}

#[test]
fn whatever_is_pressed_can_be_taken_back() {
    let seeds: Vec<u64> = match std::env::var("SEEDS") {
        // As in `SEEDS=100-200`, for looking further.
        Ok(range) => {
            let (from, to) = range.split_once('-').unwrap();
            (from.parse().unwrap()..to.parse().unwrap()).collect()
        }
        Err(_) => (1..=6).collect(),
    };
    for seed in seeds {
        press_everything(seed);
    }
    testing::press(&mut Page::empty().rt, "Escape");
}
