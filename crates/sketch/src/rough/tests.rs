//! Compares with numbers of Rough.js 4.6.4, which `original.json` has.

use serde_json::Value;

use super::*;

fn points(value: &Value) -> Vec<Point> {
    let side = |p: &Value, at: usize| p[at].as_f64().unwrap();
    value.as_array().unwrap().iter().map(|p| pt(side(p, 0), side(p, 1))).collect()
}

fn round_box(r: f64, w: f64, h: f64) -> Vec<Segment> {
    let mut path = vec![Segment::Move(pt(r, 0.0))];
    for (before, corner, after) in [
        (pt(w - r, 0.0), pt(w, 0.0), pt(w, r)),
        (pt(w, h - r), pt(w, h), pt(w - r, h)),
        (pt(r, h), pt(0.0, h), pt(0.0, h - r)),
        (pt(0.0, r), pt(0.0, 0.0), pt(r, 0.0)),
    ] {
        path.extend([Segment::Line(before), Segment::quadratic(before, corner, after)]);
    }
    path
}

fn draw(case: &Value) -> Drawing {
    let given = &case["options"];
    let number = |name: &str, usual: f64| given[name].as_f64().unwrap_or(usual);
    let flag = |name: &str| given[name].as_bool().unwrap_or(false);
    let o = Options {
        seed: number("seed", 1968410350.0) as i64,
        roughness: number("roughness", 1.0),
        stroke_width: 2.0,
        hachure_gap: 8.0,
        fill_weight: 1.0,
        fill: given["fill"].as_str().map(Into::into),
        fill_style: given["fillStyle"].as_str().unwrap_or("hachure").into(),
        single: flag("disableMultiStroke"),
        keep_corners: flag("preserveVertices"),
        curve_fitting: number("curveFitting", 0.95),
        ..Options::default()
    };
    let args = &case["args"];
    let n = |at: usize| args[at].as_f64().unwrap();
    match case["call"].as_str().unwrap() {
        "rectangle" => rectangle(n(2), n(3), &o),
        "line" => line(pt(n(0), n(1)), pt(n(2), n(3)), &o),
        "ellipse" => ellipse(pt(n(0), n(1)), n(2), n(3), &o),
        "curve" => curve(&points(&args[0]), &o),
        "polygon" => polygon(&points(&args[0]), &o),
        "linearPath" => lines(&points(&args[0]), &o),
        "path" => path(&round_box(n(0), n(1), n(2)), &o),
        other => panic!("{other}"),
    }
}

fn numbers(ops: &[Op]) -> Vec<f64> {
    ops.iter()
        .flat_map(|op| match op {
            Op::Move(p) | Op::Line(p) => vec![p.x, p.y],
            Op::Curve(a, b, p) => vec![a.x, a.y, b.x, b.y, p.x, p.y],
        })
        .collect()
}

#[test]
fn lines_are_those_of_the_original() {
    let cases: Value = serde_json::from_str(include_str!("original.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = format!("{} with {}", case["call"], case["options"]);
        let drawing = draw(case);
        let sets = case["sets"].as_array().unwrap();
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
            let kinds: String = part
                .ops
                .iter()
                .take(12)
                .map(|op| match op {
                    Op::Move(_) => 'm',
                    Op::Line(_) => 'l',
                    Op::Curve(..) => 'b',
                })
                .collect();
            assert_eq!(kinds, set["kinds"], "{name}");
            let close = |found: &[f64], expected: &Value| {
                let expected: Vec<f64> = expected.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect();
                assert_eq!(found.len(), expected.len(), "{name}");
                for (a, b) in found.iter().zip(&expected) {
                    assert!((a - b).abs() < 1e-7, "{name}: {found:?} instead of {expected:?}");
                }
            };
            close(&numbers(&part.ops[..part.ops.len().min(2)]), &set["first"]);
            close(&numbers(&part.ops[part.ops.len().saturating_sub(1)..]), &set["last"]);
            let sum: f64 = numbers(&part.ops).iter().enumerate().map(|(at, n)| n * ((at % 7) as f64 + 1.0)).sum();
            assert!((sum - set["sum"].as_f64().unwrap()).abs() < 1e-3, "{name}: {sum} instead of {}", set["sum"]);
        }
    }
}

#[test]
fn nothing_makes_it_stumble() {
    let odd = [f64::NAN, f64::INFINITY, -1.0, 0.0, 1e300];
    for w in odd {
        for style in [FillStyle::Solid, FillStyle::Hachure, FillStyle::Zigzag, FillStyle::Other("dots".into())] {
            let o = Options { seed: 5, fill: Some("red".into()), fill_style: style, ..Options::default() };
            ellipse(pt(0.0, 0.0), if w.is_finite() && w < 1e9 { w } else { 0.0 }, 3.0, &o);
            rectangle(w, 5.0, &o);
            curve(&[pt(w, 0.0), pt(0.0, w), pt(3.0, 3.0)], &o);
            path(&[], &o);
            polygon(&[], &o);
        }
    }
}
