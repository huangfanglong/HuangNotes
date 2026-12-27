//! The search for the way of an arrow with corners: over a grid of lines beside the two
//! shapes, with as few corners as possible. From `elbowArrow.ts` and `binaryheap.ts` of
//! Excalidraw 0.18 (MIT).

use crate::bind::is_strictly_in;
use crate::elbow::{ROOM, Way, offsets};
use crate::math::{Bounds, Point, pt};

/// Around a box, by the side.
#[derive(Clone, Copy, Debug, Default)]
pub struct Offsets {
    pub up: f64,
    pub right: f64,
    pub down: f64,
    pub left: f64,
}

fn grown(around: &Bounds, by: Offsets) -> Bounds {
    Bounds::new(around.x1 - by.left, around.y1 - by.up, around.x2 + by.right, around.y2 + by.down)
}

/// What the search is for.
pub struct Ask {
    start: Point,
    end: Point,
    start_way: Way,
    end_way: Way,
    /// What it goes around at the start and at the end.
    boxes: [Bounds; 2],
    common: Bounds,
    /// It doesn't go back over where it began.
    pub start_closed: bool,
    end_closed: bool,
}

/// An end of the arrow: its place, its way, the box of its shape and how much room its head takes.
type Side = (Point, Way, Option<Bounds>, f64);

impl Ask {
    pub fn new((start, start_way, start_shape, start_head): Side, (end, end_way, end_shape, end_head): Side) -> Self {
        let dot = |p: Point| Bounds::new(p.x - 2.0, p.y - 2.0, p.x + 2.0, p.y + 2.0);
        let around = |shape: &Option<Bounds>, p: Point, by: Offsets| shape.map_or(dot(p), |shape| grown(&shape, by));
        let start_box = around(&start_shape, start, offsets(start_way, start_head, 1.0));
        let end_box = around(&end_shape, end, offsets(end_way, end_head, 1.0));
        let close = is_strictly_in(&around(&end_shape, end, offsets(end_way, ROOM, ROOM)), start)
            || is_strictly_in(&around(&start_shape, start, offsets(start_way, ROOM, ROOM)), end);
        let (a, b) = if close { (dot(start), dot(end)) } else { (start_box, end_box) };
        let common = a.join(b);
        let free = start_shape.is_none() && end_shape.is_none();
        let more = |way: Way, head: f64| match (free, close) {
            (true, true) => offsets(way, 0.0, 0.0),
            (false, true) => offsets(way, ROOM, 0.0),
            (true, false) => offsets(way, 0.0, ROOM),
            (false, false) => offsets(way, ROOM - head, ROOM),
        };
        let shapes = (start_shape.unwrap_or(a), end_shape.unwrap_or(b));
        let boxes = touching(a, b, common, more(start_way, start_head), more(end_way, end_head), !close, shapes);
        Self {
            start,
            end,
            start_way,
            end_way,
            boxes,
            common,
            start_closed: start_shape.is_some(),
            end_closed: end_shape.is_some(),
        }
    }
}

/// Makes the two boxes so large that they touch.
fn touching(
    a: Bounds,
    b: Bounds,
    common: Bounds,
    start: Offsets,
    end: Offsets,
    split: bool,
    shapes: (Bounds, Bounds),
) -> [Bounds; 2] {
    let one = |a: &Bounds, b: &Bounds, own: &Bounds, other: &Bounds, by: Offsets| {
        // Beside each other they meet halfway, across a corner only if there is room.
        let across_x = a.x1 > b.x2 || a.x2 < b.x1;
        let across_y = a.y1 > b.y2 || a.y2 < b.y1;
        let x1 = if a.x1 > b.x2 {
            let half = f64::midpoint(own.x1, other.x2);
            if across_y { half.min(a.x1 - by.left) } else { half }
        } else if a.x1 > b.x1 {
            a.x1 - by.left
        } else {
            common.x1 - by.left
        };
        let y1 = if a.y1 > b.y2 {
            let half = f64::midpoint(own.y1, other.y2);
            if across_x { half.min(a.y1 - by.up) } else { half }
        } else if a.y1 > b.y1 {
            a.y1 - by.up
        } else {
            common.y1 - by.up
        };
        let x2 = if a.x2 < b.x1 {
            let half = f64::midpoint(own.x2, other.x1);
            if across_y { half.max(a.x2 + by.right) } else { half }
        } else if a.x2 < b.x2 {
            a.x2 + by.right
        } else {
            common.x2 + by.right
        };
        let y2 = if a.y2 < b.y1 {
            let half = f64::midpoint(own.y2, other.y1);
            if across_x { half.max(a.y2 + by.down) } else { half }
        } else if a.y2 < b.y2 {
            a.y2 + by.down
        } else {
            common.y2 + by.down
        };
        Bounds::new(x1, y1, x2, y2)
    };
    let first = one(&a, &b, &shapes.0, &shapes.1, start);
    let second = one(&b, &a, &shapes.1, &shapes.0, end);
    let all = first.join(second);
    let overlap =
        first.width() + second.width() > all.width() + 1e-11 && first.height() + second.height() > all.height() + 1e-11;
    if !split || !overlap {
        return [first, second];
    }
    // They lie on each other, so the room between them is divided one way or the other.
    let middle = second.center();
    let turns = |p: Point, q: Point| (p - middle).cross(q - middle) > 0.0;
    let left = first.x2 + (second.x1 - first.x2) / 2.0;
    let right = second.x2 + (first.x1 - second.x2) / 2.0;
    let above = second.y2 + (first.y1 - second.y2) / 2.0;
    let below = first.y2 + (second.y1 - first.y2) / 2.0;
    if b.x1 > a.x2 && a.y1 > b.y2 {
        if turns(pt(a.x2, a.y1), pt(a.x1, a.y2)) {
            [Bounds { x2: left, ..first }, Bounds { x1: left, ..second }]
        } else {
            [Bounds { y1: above, ..first }, Bounds { y2: above, ..second }]
        }
    } else if a.x2 < b.x1 && a.y2 < b.y1 {
        if turns(pt(a.x1, a.y1), pt(a.x2, a.y2)) {
            [Bounds { y2: below, ..first }, Bounds { y1: below, ..second }]
        } else {
            [Bounds { x2: left, ..first }, Bounds { x1: left, ..second }]
        }
    } else if a.x1 > b.x2 && a.y2 < b.y1 {
        if turns(pt(a.x2, a.y1), pt(a.x1, a.y2)) {
            [Bounds { x1: right, ..first }, Bounds { x2: right, ..second }]
        } else {
            [Bounds { y2: below, ..first }, Bounds { y1: below, ..second }]
        }
    } else if a.x1 > b.x2 && a.y1 > b.y2 {
        if turns(pt(a.x1, a.y1), pt(a.x2, a.y2)) {
            [Bounds { x1: right, ..first }, Bounds { x2: right, ..second }]
        } else {
            [Bounds { y1: above, ..first }, Bounds { y2: above, ..second }]
        }
    } else {
        [first, second]
    }
}

/// A crossing of the grid.
#[derive(Clone)]
struct Node {
    at: Point,
    /// The length up to here, and with a guess of what is left.
    before: f64,
    whole: f64,
    closed: bool,
    seen: bool,
    from: Option<usize>,
}

struct Grid {
    columns: usize,
    rows: usize,
    nodes: Vec<Node>,
}

impl Grid {
    fn new(ask: &Ask, start: Point, end: Point) -> Self {
        let (mut xs, mut ys) = (vec![ask.common.x1, ask.common.x2], vec![ask.common.y1, ask.common.y2]);
        for (p, way) in [(start, ask.start_way), (end, ask.end_way)] {
            if way.is_level() { ys.push(p.y) } else { xs.push(p.x) }
        }
        for around in &ask.boxes {
            xs.extend([around.x1, around.x2]);
            ys.extend([around.y1, around.y2]);
        }
        for side in [&mut xs, &mut ys] {
            side.sort_by(f64::total_cmp);
            side.dedup();
        }
        let node =
            |x: f64, y: f64| Node { at: pt(x, y), before: 0.0, whole: 0.0, closed: false, seen: false, from: None };
        let nodes = ys.iter().flat_map(|y| xs.iter().map(move |x| node(*x, *y))).collect();
        Self { columns: xs.len(), rows: ys.len(), nodes }
    }

    fn find(&self, p: Point) -> Option<usize> {
        self.nodes.iter().position(|node| node.at == p)
    }

    fn next(&self, at: usize, way: Way) -> Option<usize> {
        let (row, column) = (at / self.columns, at % self.columns);
        match way {
            Way::Up => (row > 0).then(|| at - self.columns),
            Way::Right => (column + 1 < self.columns).then_some(at + 1),
            Way::Down => (row + 1 < self.rows).then_some(at + self.columns),
            Way::Left => (column > 0).then(|| at - 1),
        }
    }
}

/// The crossings that were found and not left yet, the best one first. Equal ones come in
/// the same order as in the original, because the way depends on it.
#[derive(Default)]
struct Heap(Vec<usize>);

impl Heap {
    fn rise(&mut self, mut at: usize, nodes: &[Node]) {
        while at > 0 {
            let above = (at - 1) / 2;
            if nodes[self.0[at]].whole >= nodes[self.0[above]].whole {
                break;
            }
            self.0.swap(at, above);
            at = above;
        }
    }

    fn sink(&mut self, mut at: usize, nodes: &[Node]) {
        let score = nodes[self.0[at]].whole;
        loop {
            let mut best = (score, None);
            for below in [at * 2 + 1, at * 2 + 2] {
                if let Some(node) = self.0.get(below)
                    && nodes[*node].whole < best.0
                {
                    best = (nodes[*node].whole, Some(below));
                }
            }
            let Some(below) = best.1 else { break };
            self.0.swap(at, below);
            at = below;
        }
    }

    fn push(&mut self, node: usize, nodes: &[Node]) {
        self.0.push(node);
        self.rise(self.0.len() - 1, nodes);
    }

    fn pop(&mut self, nodes: &[Node]) -> Option<usize> {
        if self.0.is_empty() {
            return None;
        }
        let best = self.0.swap_remove(0);
        if !self.0.is_empty() {
            self.sink(0, nodes);
        }
        Some(best)
    }
}

fn steps(a: Point, b: Point) -> f64 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

/// How many corners are left at least.
fn corners_left(at: Point, end: Point, way: Way, end_way: Way) -> f64 {
    // Seen as if the arrow ended to the right.
    let turned = |p: Point| match end_way {
        Way::Right => p,
        Way::Left => pt(-p.x, p.y),
        Way::Down => pt(p.y, p.x),
        Way::Up => pt(-p.y, p.x),
    };
    let (at, end) = (turned(at), turned(end));
    if way == end_way {
        // The original guesses this the other way around for upright ones.
        let beyond = if end_way.is_level() { at.x >= end.x } else { at.x <= end.x };
        return if beyond {
            4.0
        } else if at.y == end.y {
            0.0
        } else {
            2.0
        };
    }
    if way == end_way.back() {
        return if at.y == end.y { 4.0 } else { 2.0 };
    }
    let toward = if matches!(way, Way::Down | Way::Right) { at.y < end.y } else { at.y > end.y };
    if toward && at.x < end.x { 1.0 } else { 3.0 }
}

impl Ask {
    /// The points of the way, or nothing if there is none.
    pub fn find(&self) -> Option<Vec<Point>> {
        // Where the arrow leaves the box around its shape.
        let leave = |around: &Bounds, way: Way, p: Point| match way {
            Way::Up => pt(p.x, around.y1),
            Way::Right => pt(around.x2, p.y),
            Way::Down => pt(p.x, around.y2),
            Way::Left => pt(around.x1, p.y),
        };
        let start = leave(&self.boxes[0], self.start_way, self.start);
        let end = leave(&self.boxes[1], self.end_way, self.end);
        let mut grid = Grid::new(self, start, end);
        let (from, to) = (grid.find(start)?, grid.find(end)?);
        if let Some(node) = grid.find(self.end).filter(|_| self.end_closed) {
            grid.nodes[node].closed = true;
        }
        if let Some(node) = grid.find(self.start).filter(|_| self.start_closed) {
            grid.nodes[node].closed = true;
        }
        let overlap = is_strictly_in(&self.boxes[1], start) || is_strictly_in(&self.boxes[0], end);
        let walls: &[Bounds] = if overlap { &[] } else { &self.boxes };

        // A corner costs so much that a longer way with fewer of them is better.
        let cost = steps(start, end);
        let mut open = Heap::default();
        open.push(from, &grid.nodes);
        while let Some(now) = open.pop(&grid.nodes) {
            if grid.nodes[now].closed {
                continue;
            }
            if now == to {
                let mut way = vec![self.end, grid.nodes[now].at];
                let mut at = now;
                while let Some(before) = grid.nodes[at].from {
                    way.push(grid.nodes[before].at);
                    at = before;
                }
                way.push(self.start);
                way.reverse();
                return Some(way);
            }
            grid.nodes[now].closed = true;
            let here = grid.nodes[now].at;
            let came = grid.nodes[now].from.map_or(self.start_way, |before| Way::of(here - grid.nodes[before].at));
            for way in Way::ALL {
                let Some(next) = grid.next(now, way).filter(|next| !grid.nodes[*next].closed) else { continue };
                let there = grid.nodes[next].at;
                if walls.iter().any(|wall| is_strictly_in(wall, here.middle(there))) {
                    continue;
                }
                let goes_back = came.back() == way
                    || (next == from && way == self.start_way)
                    || (next == to && way == self.end_way);
                if goes_back {
                    continue;
                }
                let corner = if came == way { 0.0 } else { cost.powi(3) };
                let before = grid.nodes[now].before + steps(there, here) + corner;
                let seen = grid.nodes[next].seen;
                if seen && before >= grid.nodes[next].before {
                    continue;
                }
                let left = steps(end, there) + corners_left(there, end, way, self.end_way) * cost.powi(2);
                let node = &mut grid.nodes[next];
                (node.seen, node.from, node.before, node.whole) = (true, Some(now), before, before + left);
                match open.0.iter().position(|open| *open == next).filter(|_| seen) {
                    Some(at) => open.rise(at, &grid.nodes),
                    None => open.push(next, &grid.nodes),
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_has_as_few_corners_as_it_can() {
        let ask = Ask::new((pt(0.0, 0.0), Way::Right, None, 30.0), (pt(200.0, 100.0), Way::Left, None, 30.0));
        let way = ask.find().unwrap();
        assert_eq!((way[0], *way.last().unwrap()), (pt(0.0, 0.0), pt(200.0, 100.0)));
        let turns = way.windows(3).filter(|p| Way::of(p[1] - p[0]) != Way::of(p[2] - p[1])).count();
        assert!(turns <= 2, "{way:?}");
        assert!(way.windows(2).all(|p| p[0].x == p[1].x || p[0].y == p[1].y), "{way:?}");
    }

    #[test]
    fn it_goes_around_a_shape() {
        let shape = Bounds::new(0.0, 0.0, 100.0, 100.0);
        // It leaves to the right and has to arrive at the left.
        let ask = Ask::new(
            (pt(105.0, 50.0), Way::Right, Some(shape), 10.0),
            (pt(-205.0, 50.0), Way::Left, Some(Bounds::new(-200.0, 0.0, -100.0, 100.0)), 30.0),
        );
        let way = ask.find().unwrap();
        let through = |line: &[Point]| is_strictly_in(&shape, line[0].middle(line[1]));
        assert!(!way.windows(2).any(through), "{way:?}");
    }
}
