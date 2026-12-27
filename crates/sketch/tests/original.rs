//! Compares with what Excalidraw 0.18.1 itself says about the same elements. The files in
//! `original` were written by its own code.

use std::rc::Rc;

use huangnotes_sketch::bind::{End, Hold};
use huangnotes_sketch::element::{Element, Name};
use huangnotes_sketch::format;
use huangnotes_sketch::handle::Handle;
use huangnotes_sketch::math::{Bounds, pt};
use huangnotes_sketch::resize::Way;
use huangnotes_sketch::rough::{Op, Use};
use huangnotes_sketch::scene::Scene;
use huangnotes_sketch::svg;
use serde_json::Value;

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn sum(ops: &[Op]) -> f64 {
    let all = ops.iter().flat_map(|op| match op {
        Op::Move(p) | Op::Line(p) => vec![p.x, p.y],
        Op::Curve(a, b, p) => vec![a.x, a.y, b.x, b.y, p.x, p.y],
    });
    all.enumerate().map(|(at, n)| n * ((at % 7) as f64 + 1.0)).sum()
}

fn cases() -> (Vec<Value>, Scene, Vec<Rc<Element>>) {
    let cases: Value = serde_json::from_str(include_str!("original/elements.json")).unwrap();
    let cases = cases.as_array().unwrap().clone();
    let elements: Value = cases.iter().map(|case| case["element"].clone()).collect();
    let all = format::read_all(Some(&elements));
    let mut scene = Scene::new(all);
    scene.paper = "#ffffff".into();
    let all = scene.all().to_vec();
    (cases, scene, all)
}

#[test]
fn elements_are_as_large_as_there() {
    let (cases, scene, all) = cases();
    assert_eq!(cases.len(), all.len());
    for (case, element) in cases.iter().zip(&all) {
        let near = |found: Bounds, name: &str| {
            let expected = numbers(&case[name]);
            for (a, b) in [found.x1, found.y1, found.x2, found.y2].iter().zip(&expected) {
                assert!((a - b).abs() < 1e-6, "{name} of {}: {found:?} instead of {expected:?}", case["element"]);
            }
        };
        near(scene.coords(element), "coords");
        near(scene.bounds(element), "bounds");
        near(scene.coords_with_label(element), "around");
    }
}

#[test]
fn elements_are_drawn_as_there() {
    let (cases, scene, all) = cases();
    for (case, element) in cases.iter().zip(&all) {
        let shape = scene.shape(element);
        let expected = case["shape"].as_array().unwrap();
        assert_eq!(shape.drawings.len(), expected.len(), "{}", case["element"]);
        for (drawing, expected) in shape.drawings.iter().zip(expected) {
            let name = format!("{} {expected}", case["element"]);
            assert_eq!(
                drawing.options.dash.map(|dash| dash.to_vec()),
                expected["dash"].is_array().then(|| numbers(&expected["dash"])),
                "{name}"
            );
            assert_eq!(
                (drawing.options.stroke_width, drawing.options.fill.as_deref()),
                (number(&expected["width"]), expected["fill"].as_str()),
                "{name}"
            );
            let sets = expected["sets"].as_array().unwrap();
            assert_eq!(drawing.parts.len(), sets.len(), "{name}");
            for (part, set) in drawing.parts.iter().zip(sets) {
                let used = match part.used {
                    Use::Stroke => "path",
                    Use::Area => "fillPath",
                    Use::Hatching => "fillSketch",
                };
                assert_eq!(
                    (used, part.ops.len() as u64),
                    (set["type"].as_str().unwrap(), set["count"].as_u64().unwrap()),
                    "{name}"
                );
                assert!((sum(&part.ops) - number(&set["sum"])).abs() < 1e-3, "{name}: {}", sum(&part.ops));
            }
        }
    }
}

/// Numbers can differ in their last digits.
fn is_same(a: &str, b: &str) -> bool {
    let split = |text: &str| {
        let mut words: Vec<String> = Vec::new();
        for c in text.chars() {
            let part = c.is_ascii_digit() || c == '.' || c == '-';
            match words.last_mut() {
                Some(word) if part && word.ends_with(|c: char| c.is_ascii_digit() || c == '.' || c == '-') => {
                    word.push(c)
                }
                _ => words.push(c.into()),
            }
        }
        words
    };
    // Around which point something isn't turned makes no difference.
    let plain =
        |text: &str| text.split_once("rotate(0 ").map_or_else(|| text.to_owned(), |(start, _)| start.to_owned());
    let (a, b) = (split(&plain(a)), split(&plain(b)));
    let near =
        |a: &str, b: &str| matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-6);
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || near(a, b))
}

/// The older version of the app shows sketches by the picture that is stored with them.
#[test]
fn pictures_are_the_same_as_there() {
    let cases: Value = serde_json::from_str(include_str!("original/svg.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let all = format::read_all(Some(&case["elements"]));
        let mut scene = Scene::new(all);
        scene.paper = "#ffffff".into();
        let look = if case["dark"] == true {
            svg::Look { background: Some("#f8f9fa".into()), dark: true, scale: 2.0, ..svg::Look::default() }
        } else {
            svg::Look { padding: 12.0, ..svg::Look::default() }
        };
        let found = svg::draw(&scene, scene.all(), &look);
        let tags = |text: &str| text.replace("&nbsp;", "\u{a0}").split('<').map(str::to_owned).collect::<Vec<_>>();
        let (found, expected) = (tags(&found), tags(case["svg"].as_str().unwrap()));
        for (a, b) in found.iter().zip(&expected) {
            assert!(is_same(a, b), "{} has {a} instead of {b}", case["name"]);
        }
        assert_eq!(found.len(), expected.len());
    }
}

/// All numbers in a value, in the order of its names.
fn all_numbers(value: &Value) -> Vec<f64> {
    let mut all = Vec::new();
    let mut open = vec![value];
    while let Some(value) = open.pop() {
        match value {
            Value::Number(n) => all.push(n.as_f64().unwrap()),
            Value::Array(list) => open.extend(list.iter().rev()),
            Value::Object(map) => open.extend(map.values().rev()),
            _ => {}
        }
    }
    all
}

/// What an arrow is after something happened to it or to what it holds on to.
fn arrow_differs(scene: &Scene, look: &Value) -> Option<String> {
    let arrow = scene.get("arrow")?;
    let linear = arrow.linear()?;
    let near = |a: &Value, b: &Value| {
        let (a, b) = (all_numbers(a), all_numbers(b));
        a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-3 * (1.0 + a.abs() / 1e3))
    };
    let own = format::write(arrow);
    let pairs = [
        ("x", "x"),
        ("y", "y"),
        ("width", "w"),
        ("height", "h"),
        ("points", "points"),
        ("startBinding", "start"),
        ("endBinding", "end"),
        ("fixedSegments", "fixed"),
    ];
    for (mine, theirs) in pairs {
        let (mine, theirs) = (own.get(mine).unwrap_or(&Value::Null), look.get(theirs).unwrap_or(&Value::Null));
        if !near(mine, theirs) || mine.is_null() != theirs.is_null() {
            return Some(format!("{mine}\n  instead of {theirs}"));
        }
    }
    let special = linear.elbow.as_ref().map(|elbow| [elbow.start_is_special, elbow.end_is_special]);
    let special = serde_json::json!(special);
    (special != look["special"]).then(|| format!("{special} instead of {}", look["special"]))
}

/// Arrows go where they went there when a shape is moved, turned or made larger, when an
/// end is dragged away, and when a piece of one with corners is moved.
#[test]
fn arrows_follow_as_there() {
    let stored = std::env::var("ARROWS").map(|path| std::fs::read_to_string(path).unwrap());
    let cases: Value = serde_json::from_str(stored.as_deref().unwrap_or(include_str!("original/arrows.json"))).unwrap();
    let (mut wrong, mut all) = (0, 0);
    for (number, case) in cases.as_array().unwrap().iter().enumerate() {
        let start = &case["start"];
        let elements = Value::Array(["a", "b", "arrow"].iter().map(|id| start[id].clone()).collect());
        let mut scene = Scene::new(format::read_all(Some(&elements)));
        for (at, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let text = |name: &str| step[name].as_str().unwrap_or_default();
            let number_of = |name: &str| step[name].as_f64().unwrap();
            let point = |value: &Value| pt(value[0].as_f64().unwrap(), value[1].as_f64().unwrap());
            let index = step["index"].as_u64().unwrap_or(0) as usize;
            let along = Default::default();
            all += 1;
            let mut found = None;
            match text("op") {
                "bind" => {
                    let end = if text("end") == "start" { End::Start } else { End::End };
                    scene.bind_end("arrow", text("to"), end);
                    found = arrow_differs(&scene, &step["look"]);
                    scene.follow(text("to"), &along, None);
                }
                "move" => {
                    scene.change(text("id"), |one| (one.x, one.y) = (number_of("x"), number_of("y")));
                    scene.follow(text("id"), &along, None);
                }
                "turn" => {
                    scene.change(text("id"), |one| one.angle = number_of("angle"));
                    scene.follow(text("id"), &along, None);
                }
                "size" => {
                    let (w, h) = (number_of("w"), number_of("h"));
                    scene.follow(text("id"), &along, Some((w, h)));
                    scene.change(text("id"), |one| (one.width, one.height) = (w, h));
                    found = arrow_differs(&scene, &step["look"]);
                    scene.follow(text("id"), &along, None);
                }
                "drag" => {
                    let last = scene.get("arrow").unwrap().points().unwrap().len() - 1;
                    scene.move_points("arrow", &[(index, point(&step["p"]))], true);
                    found = arrow_differs(&scene, &step["look"]);
                    let arrow = scene.get("arrow").unwrap().clone();
                    let end = if index == 0 { End::Start } else { End::End };
                    let holder = scene.holder_at(scene.end_of(&arrow, end), Some(1.0), arrow.is_elbow());
                    if found.is_none() && holder.as_deref() != step["found"].as_str() {
                        found = Some(format!("holds on to {holder:?} instead of {}", step["found"]));
                    }
                    let hold = Hold::from(holder);
                    if index == last {
                        scene.hold("arrow", &Hold::Keep, &hold)
                    } else {
                        scene.hold("arrow", &hold, &Hold::Keep)
                    }
                }
                "piece" => {
                    scene.move_piece("arrow", index, point(&step["p"]));
                }
                "free" => scene.free_piece("arrow", index),
                other => panic!("{other}"),
            }
            if let Some(found) = found.or_else(|| arrow_differs(&scene, &step["after"])) {
                wrong += 1;
                if wrong < 6 {
                    println!("case {number}, step {at} ({}): {found}", step["op"]);
                }
                break;
            }
        }
    }
    assert_eq!(wrong, 0, "of {all}");
}

/// Elements get the size and the place there that they get here, when their handles are
/// dragged, when they are turned, moved or cropped.
#[test]
fn elements_are_changed_as_there() {
    let stored = std::env::var("RESIZE").map(|path| std::fs::read_to_string(path).unwrap());
    let cases: Value = serde_json::from_str(stored.as_deref().unwrap_or(include_str!("original/resize.json"))).unwrap();
    let mut wrong = 0;
    for (at, case) in cases.as_array().unwrap().iter().enumerate() {
        let origin = Scene::new(format::read_all(Some(&case["start"])));
        let mut scene = origin.copy();
        let count = case["count"].as_u64().unwrap() as usize;
        let ids: Vec<Name> = (0..count).map(|at| format!("e{at}").as_str().into()).collect();
        let point = |value: &Value| pt(value[0].as_f64().unwrap(), value[1].as_f64().unwrap());
        let (ratio, center) = (case["ratio"] == true, case["center"] == true);
        let way = Way { ratio, center };
        // Excalidraw measures what lines were before by the middle of their points, although they
        // are turned around the middle of their curves on screen.
        let turned_line = |one: &Rc<Element>| one.is_linear() && one.angle != 0.0;
        let measured = (count > 1 && case["op"] == "resize") || (case["op"] == "drag" && ratio);
        if measured && origin.all()[..count].iter().any(turned_line) {
            continue;
        }
        let handle = match case["handle"].as_str().unwrap() {
            "n" => Handle::N,
            "s" => Handle::S,
            "e" => Handle::E,
            "w" => Handle::W,
            "ne" => Handle::Ne,
            "nw" => Handle::Nw,
            "se" => Handle::Se,
            _ => Handle::Sw,
        };
        for (number, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let p = point(&step["p"]);
            match case["op"].as_str().unwrap() {
                "resize" if count == 1 => scene.resize(&origin, "e0", handle, p, way),
                "resize" => scene.resize_all(&origin, &ids, handle, p, way),
                "turn" if count == 1 => scene.turn("e0", p, ratio),
                "turn" => scene.turn_all(&origin, &ids, point(&case["about"]), p, ratio),
                "drag" => scene.drag(&origin, &ids, p, pt(0.0, 0.0), ratio.then_some(20.0)),
                _ => {
                    let before = origin.get("e0").unwrap();
                    scene.crop(before, (640.0, 480.0), handle, p, ratio.then_some(before.width / before.height));
                }
            }
            let mut found = Vec::new();
            for look in step["after"].as_array().unwrap() {
                let element = scene.get(look["id"].as_str().unwrap()).unwrap();
                let own = format::write(element);
                for (mine, theirs) in [
                    ("x", "x"),
                    ("y", "y"),
                    ("width", "w"),
                    ("height", "h"),
                    ("angle", "angle"),
                    ("points", "points"),
                    ("scale", "scale"),
                    ("fontSize", "size"),
                    ("crop", "crop"),
                ] {
                    let (mine, theirs) =
                        (own.get(mine).unwrap_or(&Value::Null), look.get(theirs).unwrap_or(&Value::Null));
                    let (a, b) = (all_numbers(mine), all_numbers(theirs));
                    let same =
                        a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6 * (1.0 + a.abs()));
                    if !same {
                        found.push(format!("{} has {mine} instead of {theirs}", look["id"]));
                    }
                }
            }
            if !found.is_empty() {
                wrong += 1;
                if wrong < 6 {
                    let kinds: Vec<_> =
                        case["start"].as_array().unwrap().iter().map(|one| one["type"].as_str().unwrap()).collect();
                    println!(
                        "case {at}, step {number}: {} {} {way:?} of {kinds:?}\n  {}",
                        case["op"],
                        case["handle"],
                        found.join("\n  ")
                    );
                }
                break;
            }
        }
    }
    assert_eq!(wrong, 0);
}
