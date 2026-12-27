//! Single lines, curves and ellipses: `renderer.js` of Rough.js.

use std::f64::consts::PI;

use super::{BOWING, OFFSET, Op, Part, Pen, Random, STEPS, Segment, Use};
use crate::math::{Point, pt};

pub(super) struct EllipseMeasures {
    increment: f64,
    rx: f64,
    ry: f64,
}

impl Pen {
    pub(super) fn double_line(&mut self, a: Point, b: Point, filling: bool) -> Vec<Op> {
        let mut ops = Vec::with_capacity(4);
        self.line(a, b, false, &mut ops);
        // Lines that fill are always double.
        if filling || !self.o.single {
            self.line(a, b, true, &mut ops);
        }
        ops
    }

    fn line(&mut self, a: Point, b: Point, second: bool, ops: &mut Vec<Op>) {
        let length_square = (a.x - b.x).powi(2) + (a.y - b.y).powi(2);
        let length = length_square.sqrt();
        // Long lines aren't as much rougher as they are longer.
        let gain = if length < 200.0 {
            1.0
        } else if length > 500.0 {
            0.4
        } else {
            -0.001_666_8 * length + 1.233_334
        };
        let offset = if OFFSET * OFFSET * 100.0 > length_square { length / 10.0 } else { OFFSET };
        let far = if second { offset / 2.0 } else { offset };
        let bend = 0.2 + self.random.next() * 0.2;
        let middle = pt(BOWING * OFFSET * (b.y - a.y) / 200.0, BOWING * OFFSET * (a.x - b.x) / 200.0);
        let middle = pt(self.between(-middle.x, middle.x, gain), self.between(-middle.y, middle.y, gain));
        let keep = self.o.keep_corners;
        let mut off = |keep: bool| {
            if keep { pt(0.0, 0.0) } else { pt(self.between(-far, far, gain), self.between(-far, far, gain)) }
        };
        ops.push(Op::Move(a + off(keep)));
        let on = |part: f64, off: Point| {
            pt(middle.x + a.x + (b.x - a.x) * part + off.x, middle.y + a.y + (b.y - a.y) * part + off.y)
        };
        let double = pt(2.0 * (b.x - a.x) * bend, 2.0 * (b.y - a.y) * bend);
        let first = on(bend, off(false));
        let second = off(false);
        let second = pt(middle.x + a.x + double.x + second.x, middle.y + a.y + double.y + second.y);
        ops.push(Op::Curve(first, second, b + off(keep)));
    }

    pub(super) fn lines(&mut self, points: &[Point], close: bool) -> Vec<Op> {
        match points {
            [] | [_] => Vec::new(),
            [a, b] => self.double_line(*a, *b, false),
            [first, .., last] => {
                let mut ops = Vec::new();
                for pair in points.windows(2) {
                    ops.extend(self.double_line(pair[0], pair[1], false));
                }
                if close {
                    ops.extend(self.double_line(*last, *first, false));
                }
                ops
            }
        }
    }

    pub(super) fn curve(&mut self, points: &[Point]) -> Vec<Op> {
        let mut ops = self.curve_beside(points, 1.0 + self.o.roughness * 0.2);
        if !self.o.single {
            // The second line has random numbers of its own.
            let seed = if self.o.seed == 0 { 0 } else { self.o.seed + 1 };
            let first = std::mem::replace(&mut self.random, Random(seed as i32));
            ops.extend(self.curve_beside(points, 1.5 * (1.0 + self.o.roughness * 0.22)));
            self.random = first;
        }
        ops
    }

    fn curve_beside(&mut self, points: &[Point], offset: f64) -> Vec<Op> {
        let mut beside = Vec::with_capacity(points.len() + 2);
        for (at, p) in points.iter().enumerate() {
            let ends = usize::from(at == 0) + usize::from(at > 0 && at + 1 == points.len());
            for _ in 0..=ends {
                let (x, y) = (self.off(offset), self.off(offset));
                beside.push(pt(p.x + x, p.y + y));
            }
        }
        self.smooth(&beside)
    }

    /// A curve through all points but the first and the last, which say how it begins and ends.
    fn smooth(&mut self, points: &[Point]) -> Vec<Op> {
        match points {
            [] | [_] => Vec::new(),
            [a, b] => self.double_line(*a, *b, false),
            [_, a, b] => vec![Op::Move(*a), Op::Curve(*a, *b, *b)],
            _ => {
                let mut ops = vec![Op::Move(points[1])];
                for four in points.windows(4) {
                    let [before, a, b, after] = [four[0], four[1], four[2], four[3]];
                    ops.push(Op::Curve(
                        pt(a.x + (b.x - before.x) / 6.0, a.y + (b.y - before.y) / 6.0),
                        pt(b.x + (a.x - after.x) / 6.0, b.y + (a.y - after.y) / 6.0),
                        b,
                    ));
                }
                ops
            }
        }
    }

    pub(super) fn ellipse_measures(&mut self, width: f64, height: f64) -> EllipseMeasures {
        let square = (PI * 2.0 * (((width / 2.0).powi(2) + (height / 2.0).powi(2)) / 2.0).sqrt()).sqrt();
        let steps = STEPS.max(STEPS / 200f64.sqrt() * square).ceil();
        let (rx, ry) = ((width / 2.0).abs(), (height / 2.0).abs());
        let miss = 1.0 - self.o.curve_fitting;
        let rx = rx + self.off(rx * miss);
        let ry = ry + self.off(ry * miss);
        EllipseMeasures { increment: PI * 2.0 / steps, rx, ry }
    }

    /// Also returns points on it, for lines that fill it.
    pub(super) fn ellipse(&mut self, center: Point, measures: &EllipseMeasures) -> (Vec<Op>, Vec<Point>) {
        let far = self.between(0.4, 1.0, 1.0);
        let overlap = measures.increment * self.between(0.1, far, 1.0);
        let (all, core) = self.around(center, measures, 1.0, overlap);
        let mut ops = self.smooth(&all);
        if !self.o.single && self.o.roughness != 0.0 {
            let (all, _) = self.around(center, measures, 1.5, 0.0);
            ops.extend(self.smooth(&all));
        }
        (ops, core)
    }

    fn around(&mut self, center: Point, m: &EllipseMeasures, offset: f64, overlap: f64) -> (Vec<Point>, Vec<Point>) {
        let on = |angle: f64, part: f64| pt(part * m.rx * angle.cos(), part * m.ry * angle.sin());
        let (mut core, mut all) = (Vec::new(), Vec::new());
        if self.o.roughness == 0.0 {
            let increment = m.increment / 4.0;
            all.push(center + on(-increment, 1.0));
            let mut angle = 0.0;
            while angle <= PI * 2.0 {
                core.push(center + on(angle, 1.0));
                angle += increment;
            }
            all.extend_from_slice(&core);
            all.push(center + on(0.0, 1.0));
            all.push(center + on(increment, 1.0));
            return (all, core);
        }
        let start = self.off(0.5) - PI / 2.0;
        let mut put = |angle: f64, part: f64| {
            let (x, y) = (self.off(offset), self.off(offset));
            let p = on(angle, part);
            pt(x + center.x + p.x, y + center.y + p.y)
        };
        all.push(put(start - m.increment, 0.9));
        let end = PI * 2.0 + start - 0.01;
        let mut angle = start;
        while angle < end {
            let p = put(angle, 1.0);
            core.push(p);
            all.push(p);
            angle += m.increment;
        }
        all.push(put(start + PI * 2.0 + overlap * 0.5, 1.0));
        all.push(put(start + overlap, 0.98));
        all.push(put(start + overlap * 0.5, 0.9));
        (all, core)
    }

    pub(super) fn path(&mut self, segments: &[Segment]) -> Vec<Op> {
        let mut ops = Vec::new();
        let (mut first, mut now) = (pt(0.0, 0.0), pt(0.0, 0.0));
        for segment in segments {
            match *segment {
                Segment::Move(p) => (first, now) = (p, p),
                Segment::Line(p) => {
                    ops.extend(self.double_line(now, p, false));
                    now = p;
                }
                Segment::Curve(a, b, p) => {
                    self.bend_to(now, a, b, p, &mut ops);
                    now = p;
                }
                Segment::Close => {
                    ops.extend(self.double_line(now, first, false));
                    now = first;
                }
            }
        }
        ops
    }

    fn bend_to(&mut self, from: Point, a: Point, b: Point, to: Point, ops: &mut Vec<Op>) {
        let keep = self.o.keep_corners;
        for second in [false, true] {
            if second && self.o.single {
                break;
            }
            let far = if second { OFFSET + 0.3 } else { OFFSET };
            let mut off = |by: f64| {
                let x = self.off(by);
                pt(x, self.off(by))
            };
            ops.push(Op::Move(if second && !keep { from + off(OFFSET) } else { from }));
            let end = if keep { to } else { to + off(far) };
            let a = a + off(far);
            let b = b + off(far);
            ops.push(Op::Curve(a, b, end));
        }
    }

    pub(super) fn solid(&mut self, areas: &[Vec<Point>]) -> Part {
        let mut ops = Vec::new();
        for points in areas.iter().filter(|points| points.len() > 2) {
            for (at, p) in points.iter().enumerate() {
                let (x, y) = (self.off(OFFSET), self.off(OFFSET));
                let p = pt(p.x + x, p.y + y);
                ops.push(if at == 0 { Op::Move(p) } else { Op::Line(p) });
            }
        }
        Part { used: Use::Area, ops }
    }
}
