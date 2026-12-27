//! Small drawings that show what a choice looks like.

use std::collections::HashSet;
use std::rc::Rc;

use rune::{Color, El, LineCap, Shape, StrokeStyle as Dashes, canvas, el};

use crate::element::{Arrowhead, Element, FillStyle, Kind, Linear, StrokeStyle};
use crate::math::pt;
use crate::paint::{Eye, Painter};
use crate::pictures::Pictures;
use crate::scene::Scene;
use crate::tool::ArrowKind;

const SIZE: f32 = 20.0;
const THIN: f32 = 1.3;

fn drawn(shape: Shape) -> El {
    canvas(shape).size(SIZE, SIZE).inert()
}

fn lines(shape: Shape, all: &[[[f32; 2]; 2]], width: f32, colour: Color) -> Shape {
    all.iter().fold(shape, |shape, line| shape.stroke_with(*line, false, width, LineCap::Round, colour))
}

fn square(shape: Shape, colour: Color) -> Shape {
    shape.stroke_with([[3.5, 3.5], [16.5, 3.5], [16.5, 16.5], [3.5, 16.5]], true, THIN, LineCap::Round, colour)
}

pub fn fill(fill: &FillStyle, colour: Color) -> El {
    const DOWN: [[[f32; 2]; 2]; 3] =
        [[[3.5, 9.0], [9.0, 3.5]], [[3.5, 16.5], [16.5, 3.5]], [[11.0, 16.5], [16.5, 11.0]]];
    const UP: [[[f32; 2]; 2]; 3] = [[[11.0, 3.5], [16.5, 9.0]], [[3.5, 3.5], [16.5, 16.5]], [[3.5, 11.0], [9.0, 16.5]]];
    drawn(match fill {
        FillStyle::Solid => {
            square(Shape::new().fill([[3.5, 3.5], [16.5, 3.5], [16.5, 16.5], [3.5, 16.5]], colour), colour)
        }
        FillStyle::CrossHatch => lines(lines(square(Shape::new(), colour), &DOWN, THIN, colour), &UP, THIN, colour),
        FillStyle::Zigzag => {
            let zigzag = [[3.5, 9.0], [9.0, 3.5], [3.5, 16.5], [16.5, 3.5], [11.0, 16.5], [16.5, 11.0]];
            square(Shape::new(), colour).stroke_with(zigzag, false, THIN, LineCap::Round, colour)
        }
        _ => lines(square(Shape::new(), colour), &DOWN, THIN, colour),
    })
}

pub fn width(width: f32, colour: Color) -> El {
    drawn(lines(Shape::new(), &[[[3.5, 10.0], [16.5, 10.0]]], width, colour))
}

pub fn dashes(style: &StrokeStyle, colour: Color) -> El {
    let line = [[2.5, 10.0], [17.5, 10.0]];
    let with =
        |dash: [f32; 2]| Shape::new().stroke_styled(line, false, 1.7, Dashes::new().with_dash_array(dash), colour);
    drawn(match style {
        StrokeStyle::Dashed => with([3.6, 3.0]),
        StrokeStyle::Dotted => with([1.3, 2.6]),
        _ => lines(Shape::new(), &[line], 1.7, colour),
    })
}

/// How steady the hand is.
pub fn roughness(roughness: f64, colour: Color) -> El {
    let wave = |shape: Shape, high: f32, turns: f32, shift: f32| {
        let at = |step: i32| {
            let along = step as f32 / 24.0;
            [2.5 + along * 15.0, 10.0 + ((along * turns + shift) * std::f32::consts::TAU).sin() * high]
        };
        shape.stroke_with((0..=24).map(at).collect::<Vec<_>>(), false, 1.4, LineCap::Round, colour)
    };
    drawn(match roughness {
        r if r < 0.5 => wave(Shape::new(), 0.0, 1.0, 0.0),
        r if r < 1.5 => wave(Shape::new(), 2.4, 1.0, 0.0),
        _ => wave(Shape::new(), 3.6, 2.4, 0.0),
    })
}

pub fn corner(round: bool, colour: Color) -> El {
    let shape = if round {
        let at = |step: i32| {
            let turn = (180.0 + step as f32 * 9.0).to_radians();
            [12.0 + 7.5 * turn.cos(), 12.0 + 7.5 * turn.sin()]
        };
        let mut points = vec![[4.5, 16.5]];
        points.extend((0..=10).map(at));
        points.push([16.5, 4.5]);
        Shape::new().stroke_with(points, false, 1.5, LineCap::Round, colour)
    } else {
        Shape::new().stroke_with([[4.5, 16.5], [4.5, 4.5], [16.5, 4.5]], false, 1.5, LineCap::Round, colour)
    };
    drawn(shape)
}

pub fn arrow(kind: ArrowKind, colour: Color) -> El {
    let points: Vec<[f32; 2]> = match kind {
        ArrowKind::Sharp => vec![[4.0, 16.0], [16.0, 4.0]],
        ArrowKind::Elbow => vec![[4.0, 16.0], [4.0, 10.0], [16.0, 10.0], [16.0, 4.0]],
        ArrowKind::Round => (0..=16)
            .map(|step| {
                let turn = (180.0 + f32::from(step as u8) * 90.0 / 16.0).to_radians();
                [16.0 + 12.0 * turn.cos(), 16.0 + 12.0 * turn.sin()]
            })
            .collect(),
    };
    let head = match kind {
        ArrowKind::Round => [[12.0, 0.8], [16.0, 4.0], [12.6, 7.6]],
        ArrowKind::Sharp => [[10.8, 4.0], [16.0, 4.0], [16.0, 9.2]],
        ArrowKind::Elbow => [[12.4, 7.4], [16.0, 3.8], [19.6, 7.4]],
    };
    let shape = Shape::new().stroke_with(points, false, 1.5, LineCap::Round, colour);
    drawn(shape.stroke_with(head, false, 1.5, LineCap::Round, colour))
}

/// The end of an arrow, drawn as in the sketch.
pub fn head(head: Option<&Arrowhead>, at_start: bool, dark: bool) -> El {
    let linear = Linear {
        points: vec![pt(0.0, 0.0), pt(44.0, 0.0)].into(),
        start_head: head.filter(|_| at_start).cloned(),
        end_head: head.filter(|_| !at_start).cloned(),
        ..Linear::default()
    };
    let mut arrow = Element::new(Kind::Arrow(linear), pt(0.0, 0.0));
    (arrow.roughness, arrow.width) = (0.0, 44.0);
    arrow.id = format!("mark-{at_start}-{head:?}").into();
    let arrow = Rc::new(arrow);
    let mut scene = Scene::new(vec![arrow.clone()]);
    // Hollow ones have the colour of the panel in them.
    scene.paper = "#ffffff".into();
    let (pictures, nothing) = (Pictures::default(), HashSet::new());
    let painter = Painter::new(&scene, &pictures, Eye { scroll: pt(4.0, 18.0), zoom: 0.55 }, dark, &nothing);
    el().size(SIZE + 8.0, SIZE).child(painter.element(&arrow)).inert()
}
