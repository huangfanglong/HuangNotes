//! What a place of a sketch belongs to, as `collision.ts` of Excalidraw 0.18 (MIT) finds it.

use std::rc::Rc;

use crate::edge;
use crate::element::{Element, Kind};
use crate::math::{Bounds, Curve, Line, Point, inside};
use crate::rough::Op;
use crate::scene::Scene;
use crate::shape;

/// So close to a line is on it, at normal size on screen.
pub const REACH: f64 = 8.0 - 0.00001;

/// What an element looks like to somebody who points at it.
enum Form {
    /// Its corners, the first one again at the end.
    Closed(Vec<Point>),
    /// Lines that hold nothing.
    Open(Vec<Vec<Point>>),
    Ellipse(Bounds),
}

/// Whether an element can be taken hold of between its lines.
pub fn is_solid(element: &Element) -> bool {
    let full = element.has_background() || element.label().is_some() || element.is_embed() || element.is_text();
    match &element.kind {
        Kind::Arrow(_) => false,
        Kind::Line(linear) => full && shape::is_loop(&linear.points, 1.0),
        Kind::Freedraw(stroke) => full && shape::is_loop(&stroke.points, 1.0),
        _ => full || element.is_image(),
    }
}

/// A curve as short lines.
fn steps(curve: &Curve, out: &mut Vec<Point>) {
    out.extend((1..=10).map(|step| curve.at(f64::from(step) / 10.0)));
}

impl Scene {
    fn form(&self, element: &Rc<Element>) -> Form {
        let center = self.center(element);
        let place = |p: Point| (p + element.at()).turned(center, element.angle);
        let around = element.frame_box();
        match &element.kind {
            Kind::Ellipse => Form::Ellipse(around),
            Kind::Diamond => {
                let corners = shape::diamond(element.width, element.height);
                Form::Closed(corners.iter().chain([&corners[0]]).map(|p| place(*p)).collect())
            }
            Kind::Freedraw(stroke) => {
                let mut points: Vec<Point> = stroke.points.iter().map(|p| place(*p)).collect();
                if !is_solid(element) {
                    return Form::Open(vec![points]);
                }
                points.extend(points.first().copied());
                Form::Closed(points)
            }
            Kind::Line(linear) | Kind::Arrow(linear) => {
                if is_solid(element) && element.roundness.is_none() {
                    return Form::Closed(
                        linear.points.iter().chain(linear.points.first()).map(|p| place(*p)).collect(),
                    );
                }
                let mut runs: Vec<Vec<Point>> = Vec::new();
                let shape = self.shape(element);
                for op in shape.drawings.first().map(|line| line.outline()).unwrap_or_default() {
                    match (op, runs.last_mut()) {
                        (Op::Move(p), _) => runs.push(vec![*p]),
                        (Op::Line(p), Some(run)) => run.push(*p),
                        (Op::Curve(a, b, p), Some(run)) => {
                            let from = run.last().copied().unwrap_or(*p);
                            steps(&Curve(from, *a, *b, *p), run);
                        }
                        _ => {}
                    }
                }
                runs.iter_mut().flatten().for_each(|p| *p = place(*p));
                // A line that is drawn twice counts once.
                if is_solid(element) {
                    Form::Closed(runs.into_iter().next().unwrap_or_default())
                } else {
                    Form::Open(runs)
                }
            }
            _ => {
                let corners = around.corners();
                Form::Closed(
                    corners.iter().chain([&corners[0]]).map(|p| p.turned(around.center(), element.angle)).collect(),
                )
            }
        }
    }

    /// Whether an element itself is at a place, or closer to it than `reach`.
    pub fn is_at(&self, element: &Rc<Element>, p: Point, reach: f64) -> bool {
        self.meets_form(element, p, reach, is_solid(element))
    }

    /// The same, but what is between its lines doesn't count.
    pub fn is_on_line(&self, element: &Rc<Element>, p: Point, reach: f64) -> bool {
        self.meets_form(element, p, reach, false)
    }

    fn meets_form(&self, element: &Rc<Element>, p: Point, reach: f64, solid: bool) -> bool {
        let on = |points: &[Point]| points.windows(2).any(|pair| Line(pair[0], pair[1]).distance(p) < reach);
        match self.form(element) {
            Form::Closed(points) => (solid && inside(&points, p)) || on(&points),
            Form::Open(runs) => runs.iter().any(|run| on(run)),
            Form::Ellipse(around) => {
                let p = p.turned(around.center(), -element.angle) - around.center();
                let (a, b) = (around.width() / 2.0, around.height() / 2.0);
                let within = (p.x / a).powi(2) + (p.y / b).powi(2) <= 1.0;
                (solid && within) || edge::from_ellipse(p, a, b) <= reach
            }
        }
    }

    /// Whether a place is in the box around an element, which is turned with it.
    pub fn in_box(&self, element: &Rc<Element>, p: Point, grown: f64) -> bool {
        let around = self.coords_with_label(element);
        around.grown(grown).has(p.turned(around.center(), -element.angle))
    }

    /// Whether a place is on the text of an element.
    pub fn on_label(&self, element: &Element, p: Point) -> bool {
        self.label_of(element).is_some_and(|label| {
            let around = self.coords(label);
            around.has(p.turned(around.center(), -label.angle))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format;
    use serde_json::{Value, json};

    fn scene(elements: Value) -> Scene {
        Scene::new(format::read_all(Some(&elements)))
    }

    fn at(scene: &Scene, x: f64, y: f64) -> bool {
        scene.is_at(&scene.all()[0], Point { x, y }, REACH)
    }

    #[test]
    fn an_empty_shape_is_only_taken_at_its_line() {
        for (kind, corner) in [("rectangle", true), ("diamond", false), ("ellipse", false)] {
            let one = |background: &str| {
                scene(
                    json!([{ "id": "a", "type": kind, "x": 0, "y": 0, "width": 200, "height": 100, "backgroundColor": background }]),
                )
            };
            let (empty, full) = (one("transparent"), one("#ffc9c9"));
            assert!(at(&empty, 100.0, 3.0) && !at(&empty, 100.0, 50.0), "{kind}");
            assert!(at(&full, 100.0, 50.0) && !at(&full, 100.0, 120.0), "{kind}");
            assert_eq!(at(&full, 4.0, 4.0), corner, "{kind}");
        }
    }

    #[test]
    fn lines_are_taken_where_they_are_drawn() {
        let line = |more: Value| {
            let mut one = json!({ "id": "a", "type": "line", "x": 0, "y": 0, "points": [[0, 0], [100, 80], [200, 0]], "roughness": 0 });
            more.as_object().unwrap().iter().for_each(|(name, value)| one[name] = value.clone());
            scene(json!([one]))
        };
        let straight = line(json!({}));
        assert!(at(&straight, 50.0, 40.0) && !at(&straight, 50.0, 60.0) && !at(&straight, 100.0, 20.0));
        // A round line goes below the straight one there.
        let round = line(json!({ "roundness": { "type": 2 } }));
        assert!(!at(&round, 50.0, 40.0 - 7.0) && at(&round, 50.0, 52.0));
        let closed = line(json!({ "points": [[0, 0], [100, 80], [200, 0], [0, 0]], "backgroundColor": "#ffc9c9" }));
        assert!(at(&closed, 100.0, 40.0));
    }

    #[test]
    fn what_is_turned_is_taken_where_it_is() {
        let turned = scene(
            json!([{ "id": "a", "type": "text", "x": 0, "y": 0, "width": 200, "height": 20, "text": "Quay", "fontSize": 20, "angle": std::f64::consts::FRAC_PI_2 }]),
        );
        assert!(at(&turned, 100.0, 100.0) && !at(&turned, 20.0, 10.0));
        assert!(turned.in_box(&turned.all()[0], Point { x: 100.0, y: 105.0 }, 0.0));
    }
}
