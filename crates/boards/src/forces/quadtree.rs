//! Points sorted into squares within squares, so that those far away count as one.

use crate::board::space::Point;

#[derive(Clone, Debug)]
pub enum Quad {
    /// Its four squares, as numbers of others: above left, above right, below left, below right.
    Inner([Option<usize>; 4]),
    /// The numbers of points in one and the same place, the last one first.
    Leaf(Vec<usize>),
}

#[derive(Clone, Copy, Debug)]
pub struct Square {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Square {
    /// The quarter in which a point is, by its number.
    fn quarter_of(self, p: Point) -> usize {
        let middle = self.middle();
        usize::from(p.y >= middle.y) << 1 | usize::from(p.x >= middle.x)
    }

    fn middle(self) -> Point {
        Point::new((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }

    fn quarter(self, number: usize) -> Self {
        let Point { x, y } = self.middle();
        let (x0, x1) = if number & 1 == 1 { (x, self.x1) } else { (self.x0, x) };
        let (y0, y1) = if number & 2 == 2 { (y, self.y1) } else { (self.y0, y) };
        Self { x0, y0, x1, y1 }
    }
}

/// Beyond this many squares within each other, points count as being in the same place.
const DEEPEST: usize = 512;

pub struct Tree {
    quads: Vec<Quad>,
    root: Option<usize>,
    square: Square,
    points: Vec<Point>,
}

impl Tree {
    pub fn new(points: impl Iterator<Item = Point>) -> Self {
        let points: Vec<Point> = points.collect();
        let usable = |p: &&Point| p.x.is_finite() && p.y.is_finite();
        let fold = |start: f64, pick: fn(&Point) -> f64, join: fn(f64, f64) -> f64| {
            points.iter().filter(usable).map(pick).fold(start, join)
        };
        let (x0, y0) = (fold(f64::INFINITY, |p| p.x, f64::min), fold(f64::INFINITY, |p| p.y, f64::min));
        let (x1, y1) = (fold(f64::NEG_INFINITY, |p| p.x, f64::max), fold(f64::NEG_INFINITY, |p| p.y, f64::max));
        let mut tree = Self { quads: Vec::new(), root: None, square: Square { x0, y0, x1, y1 }, points };
        if x0 <= x1 {
            tree.square = covering(tree.square);
            for number in 0..tree.points.len() {
                if tree.points[number].x.is_finite() && tree.points[number].y.is_finite() {
                    tree.add(number);
                }
            }
        }
        tree
    }

    fn new_quad(&mut self, quad: Quad) -> usize {
        self.quads.push(quad);
        self.quads.len() - 1
    }

    /// Puts something into the tree where `parent` has its quarter, or at the top.
    fn set(&mut self, parent: Option<(usize, usize)>, to: usize) {
        match parent {
            None => self.root = Some(to),
            Some((parent, quarter)) => {
                if let Quad::Inner(inside) = &mut self.quads[parent] {
                    inside[quarter] = Some(to);
                }
            }
        }
    }

    fn add(&mut self, number: usize) {
        let point = self.points[number];
        let (mut square, mut parent, mut depth) = (self.square, None, 0);
        // Find the leaf where the point belongs, or an empty quarter.
        let mut at = self.root;
        while let Some(Quad::Inner(inside)) = at.map(|at| &self.quads[at]) {
            let quarter = square.quarter_of(point);
            parent = at.map(|at| (at, quarter));
            at = inside[quarter];
            square = square.quarter(quarter);
            depth += 1;
        }
        let Some(old) = at else {
            let leaf = self.new_quad(Quad::Leaf(vec![number]));
            return self.set(parent, leaf);
        };
        let Quad::Leaf(same) = &mut self.quads[old] else { return };
        let other = self.points[same[0]];
        if other == point || depth > DEEPEST {
            return same.insert(0, number);
        }
        // Split the leaf until the old and the new point are apart.
        let (own, theirs) = loop {
            let inner = self.new_quad(Quad::Inner([None; 4]));
            self.set(parent, inner);
            let (own, theirs) = (square.quarter_of(point), square.quarter_of(other));
            depth += 1;
            if own != theirs || depth > DEEPEST {
                break ((inner, own), (inner, theirs));
            }
            parent = Some((inner, own));
            square = square.quarter(own);
        };
        if own == theirs {
            if let Quad::Leaf(same) = &mut self.quads[old] {
                same.insert(0, number);
            }
        } else {
            let leaf = self.new_quad(Quad::Leaf(vec![number]));
            self.set(Some(own), leaf);
        }
        self.set(Some(theirs), old);
    }

    /// Shows every square from the top down, as long as `look` wants to see what is in it.
    pub fn visit(&self, mut look: impl FnMut(usize, &Quad, Square) -> bool) {
        let mut open: Vec<(usize, Square)> = self.root.map(|root| (root, self.square)).into_iter().collect();
        while let Some((at, square)) = open.pop() {
            let quad = &self.quads[at];
            if look(at, quad, square)
                && let Quad::Inner(inside) = quad
            {
                for quarter in (0..4).rev() {
                    open.extend(inside[quarter].map(|child| (child, square.quarter(quarter))));
                }
            }
        }
    }

    /// Works something out for every square, from the bottom up.
    pub fn gather<T: Clone + Default>(&self, one: impl Fn(&Quad, &[T]) -> T) -> Vec<T> {
        let mut order: Vec<usize> = self.root.into_iter().collect();
        let mut next = 0;
        while let Some(at) = order.get(next) {
            if let Quad::Inner(inside) = &self.quads[*at] {
                order.extend(inside.iter().flatten());
            }
            next += 1;
        }
        let mut out = vec![T::default(); self.quads.len()];
        for at in order.into_iter().rev() {
            out[at] = one(&self.quads[at], &out);
        }
        out
    }
}

/// A square of whole numbers that has all of this in it.
fn covering(all: Square) -> Square {
    let (mut x0, mut y0) = (all.x0.floor(), all.y0.floor());
    let mut size = 1.0;
    // It grows from its first corner, which has to be kept or shifted by its whole size.
    while x0 + size <= all.x1 || y0 + size <= all.y1 {
        size *= 2.0;
    }
    if !size.is_finite() {
        (x0, y0, size) = (all.x0, all.y0, f64::MAX);
    }
    Square { x0, y0, x1: x0 + size, y1: y0 + size }
}
