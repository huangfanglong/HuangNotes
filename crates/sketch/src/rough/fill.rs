//! Lines that fill an area: the fillers of Rough.js, and the package hachure-fill.

use std::cmp::Ordering;

use super::{Part, Pen, Use};
use crate::element::FillStyle;
use crate::math::{Line, Point, pt, round};

struct Edge {
    top: f64,
    bottom: f64,
    x: f64,
    slope: f64,
}

/// Turns points where they are. Going there and back leaves a trace, and it has to be the
/// same trace as in the original.
fn turn(points: &mut [Point], degrees: f64) {
    let (sin, cos) = (std::f64::consts::PI / 180.0 * degrees).sin_cos();
    for p in points {
        *p = pt(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
    }
}

fn hachure(areas: &mut [Vec<Point>], gap: f64, degrees: f64, step: f64) -> Vec<Line> {
    let gap = gap.max(0.1);
    if degrees != 0.0 {
        areas.iter_mut().for_each(|area| turn(area, degrees));
    }
    let mut lines = straight(areas, gap, step);
    if degrees != 0.0 {
        areas.iter_mut().for_each(|area| turn(area, -degrees));
        for line in &mut lines {
            let mut ends = [line.0, line.1];
            turn(&mut ends, -degrees);
            *line = Line(ends[0], ends[1]);
        }
    }
    lines
}

/// Goes down from line to line and keeps the edges that the line crosses.
fn straight(areas: &[Vec<Point>], gap: f64, step: f64) -> Vec<Line> {
    let mut edges: Vec<Edge> = Vec::new();
    for area in areas {
        let (Some(first), Some(last)) = (area.first(), area.last()) else { continue };
        let closing = (first != last).then_some(*first);
        let corners: Vec<Point> = area.iter().copied().chain(closing).collect();
        if corners.len() <= 2 {
            continue;
        }
        for pair in corners.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.y != b.y && a.is_finite() && b.is_finite() {
                let top = a.y.min(b.y);
                edges.push(Edge {
                    top,
                    bottom: a.y.max(b.y),
                    x: if top == a.y { a.x } else { b.x },
                    slope: (b.x - a.x) / (b.y - a.y),
                });
            }
        }
    }
    let order = |a: f64, b: f64| a.partial_cmp(&b).unwrap_or(Ordering::Equal);
    edges.sort_by(|a, b| order(a.top, b.top).then(order(a.x, b.x)).then(order(a.bottom, b.bottom)));
    let Some(first) = edges.first() else { return Vec::new() };
    let mut y = first.top;
    // Something from elsewhere can be so large that this would never end.
    let height = edges.iter().map(|edge| edge.bottom).fold(y, f64::max) - y;
    if height / step > 200_000.0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut active: Vec<Edge> = Vec::new();
    let mut coming = edges.into_iter().peekable();
    let mut count = 0.0;
    while !active.is_empty() || coming.peek().is_some() {
        while let Some(edge) = coming.next_if(|edge| edge.top <= y) {
            active.push(edge);
        }
        active.retain(|edge| edge.bottom > y);
        active.sort_by(|a, b| order(a.x, b.x));
        if step != 1.0 || count % gap == 0.0 {
            for pair in active.as_chunks::<2>().0 {
                lines.push(Line(pt(round(pair[0].x), y), pt(round(pair[1].x), y)));
            }
        }
        y += step;
        active.iter_mut().for_each(|edge| edge.x += step * edge.slope);
        count += 1.0;
    }
    lines
}

impl Pen {
    fn gap(&self) -> f64 {
        let gap = if self.o.hachure_gap < 0.0 { self.o.stroke_width * 4.0 } else { self.o.hachure_gap };
        gap.max(0.1)
    }

    fn hachure_lines(&mut self, areas: &mut [Vec<Point>], turned: f64) -> Vec<Line> {
        let gap = self.gap();
        let wide = self.o.roughness >= 1.0 && self.random.next() > 0.7;
        hachure(areas, gap, self.o.hachure_angle + turned + 90.0, if wide { gap } else { 1.0 })
    }

    fn draw_lines(&mut self, lines: &[Line], ops: &mut Vec<super::Op>) {
        for line in lines {
            ops.extend(self.double_line(line.0, line.1, true));
        }
    }

    pub(super) fn hatch(&mut self, mut areas: Vec<Vec<Point>>) -> Part {
        let mut ops = Vec::new();
        areas.retain(|area| !area.is_empty());
        match self.o.fill_style {
            FillStyle::Zigzag => {
                let gap = self.gap();
                let angle = std::f64::consts::PI / 180.0 * self.o.hachure_angle;
                let (dx, dy) = (gap * 0.5 * angle.cos(), gap * 0.5 * angle.sin());
                let lines = self.hachure_lines(&mut areas, 0.0);
                let zigzag: Vec<Line> = lines
                    .iter()
                    .filter(|line| line.length() != 0.0)
                    .flat_map(|Line(a, b)| [Line(pt(a.x - dx, a.y + dy), *b), Line(pt(a.x + dx, a.y - dy), *b)])
                    .collect();
                self.draw_lines(&zigzag, &mut ops);
            }
            FillStyle::CrossHatch => {
                for turned in [0.0, 90.0] {
                    let lines = self.hachure_lines(&mut areas, turned);
                    self.draw_lines(&lines, &mut ops);
                }
            }
            _ => {
                let lines = self.hachure_lines(&mut areas, 0.0);
                self.draw_lines(&lines, &mut ops);
            }
        }
        Part { used: Use::Hatching, ops }
    }
}
