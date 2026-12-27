//! Moves things by forces between them until they are at rest.
//!
//! The simulation and its forces are those of d3-force 3 and d3-quadtree 3, step for
//! step, so that a graph comes out the same as it always has:
//!
//! Copyright 2010-2026 Mike Bostock
//!
//! Permission to use, copy, modify, and/or distribute this software for any purpose
//! with or without fee is hereby granted, provided that the above copyright notice
//! and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
//! REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
//! FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
//! INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS
//! OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER
//! TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
//! THIS SOFTWARE.

mod quadtree;

use quadtree::{Quad, Tree};

use crate::board::space::Point;

/// Something that forces move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    /// It is held here, whatever pulls at it.
    pub held: Option<Point>,
}

impl Body {
    pub fn new(at: Point) -> Self {
        Self { x: at.x, y: at.y, ..Self::default() }
    }

    pub fn at(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// Holds it at a place, and puts it there.
    pub fn hold(&mut self, at: Point) {
        (self.x, self.y, self.held) = (at.x, at.y, Some(at));
    }
}

/// Always the same row of numbers, so that a graph looks the same every time.
struct Chance(f64);

impl Chance {
    fn next(&mut self) -> f64 {
        const WHOLE: f64 = 4_294_967_296.0;
        self.0 = (1_664_525.0 * self.0 + 1_013_904_223.0) % WHOLE;
        self.0 / WHOLE
    }

    /// Next to nothing, to part what lies on top of each other.
    fn jiggle(&mut self) -> f64 {
        (self.next() - 0.5) * 1e-6
    }

    /// The same number unless it is zero.
    fn unless_zero(&mut self, n: f64) -> f64 {
        if n == 0.0 || n.is_nan() { self.jiggle() } else { n }
    }
}

/// Changes how fast things move. Those given for each body or line are in their order.
pub enum Force {
    /// Lines that want to have a certain length.
    Links {
        lines: Vec<Link>,
        lengths: Vec<f64>,
    },
    /// Things push each other away, or pull where the strength is above zero.
    Space {
        strengths: Vec<f64>,
        reach: f64,
    },
    /// Things keep off each other as circles.
    Room {
        radii: Vec<f64>,
        rounds: usize,
    },
    /// Everything has a ring around the middle where it wants to be.
    Rings {
        radii: Vec<f64>,
        strengths: Vec<f64>,
    },
    /// Everything is drawn towards a line down, or across.
    ToX {
        at: f64,
        strength: f64,
    },
    ToY {
        at: f64,
        strength: f64,
    },
    /// Any other, which gets how much is still in motion.
    Own(Box<Own>),
}

type Own = dyn Fn(&mut [Body], f64);

/// A line between two bodies, by their numbers.
#[derive(Clone, Copy, Debug)]
pub struct Link {
    source: usize,
    target: usize,
    strength: f64,
    /// How much of the way the target takes.
    bias: f64,
}

impl Force {
    /// `lines` are pairs of numbers of bodies, each with the length it wants to have.
    pub fn links(lines: &[(usize, usize)], lengths: Vec<f64>, bodies: usize) -> Self {
        let mut count = vec![0.0; bodies];
        for &(source, target) in lines {
            count[source] += 1.0;
            count[target] += 1.0;
        }
        let link = |&(source, target): &(usize, usize)| {
            let (s, t): (f64, f64) = (count[source], count[target]);
            Link { source, target, strength: 1.0 / s.min(t), bias: s / (s + t) }
        };
        Self::Links { lines: lines.iter().map(link).collect(), lengths }
    }

    fn apply(&self, bodies: &mut [Body], alpha: f64, chance: &mut Chance) {
        match self {
            Self::Links { lines, lengths } => {
                for (line, length) in lines.iter().zip(lengths) {
                    let (s, t) = (bodies[line.source], bodies[line.target]);
                    let x = chance.unless_zero(t.x + t.vx - s.x - s.vx);
                    let y = chance.unless_zero(t.y + t.vy - s.y - s.vy);
                    let now = (x * x + y * y).sqrt();
                    let by = (now - length) / now * alpha * line.strength;
                    let (x, y) = (x * by, y * by);
                    let target = &mut bodies[line.target];
                    target.vx -= x * line.bias;
                    target.vy -= y * line.bias;
                    let source = &mut bodies[line.source];
                    source.vx += x * (1.0 - line.bias);
                    source.vy += y * (1.0 - line.bias);
                }
            }
            Self::Space { strengths, reach } => push(bodies, strengths, *reach, alpha, chance),
            Self::Room { radii, rounds } => (0..*rounds).for_each(|_| part(bodies, radii, chance)),
            Self::Rings { radii, strengths } => {
                for ((body, radius), strength) in bodies.iter_mut().zip(radii).zip(strengths) {
                    let off = |n: f64| if n == 0.0 { 1e-6 } else { n };
                    let (dx, dy) = (off(body.x), off(body.y));
                    let r = (dx * dx + dy * dy).sqrt();
                    let k = (radius - r) * strength * alpha / r;
                    body.vx += dx * k;
                    body.vy += dy * k;
                }
            }
            Self::ToX { at, strength } => bodies.iter_mut().for_each(|b| b.vx += (at - b.x) * strength * alpha),
            Self::ToY { at, strength } => bodies.iter_mut().for_each(|b| b.vy += (at - b.y) * strength * alpha),
            Self::Own(force) => force(bodies, alpha),
        }
    }
}

/// What a square of the tree does to things that are far away from it.
#[derive(Clone, Copy, Default)]
struct Pull {
    x: f64,
    y: f64,
    value: f64,
}

fn push(bodies: &mut [Body], strengths: &[f64], reach: f64, alpha: f64, chance: &mut Chance) {
    /// A square this much smaller than its distance counts as one thing.
    const SMALL: f64 = 0.81;
    const NEAREST: f64 = 1.0;
    let most = reach * reach;
    let tree = Tree::new(bodies.iter().map(Body::at));
    let pulls: Vec<Pull> = tree.gather(|quad, pulls: &[Pull]| match quad {
        Quad::Inner(inside) => {
            let (mut all, mut weight) = (Pull::default(), 0.0);
            for pull in inside.iter().flatten().map(|at| pulls[*at]).filter(|pull| pull.value != 0.0) {
                let own = pull.value.abs();
                all.value += pull.value;
                weight += own;
                all.x += own * pull.x;
                all.y += own * pull.y;
            }
            Pull { x: all.x / weight, y: all.y / weight, value: all.value }
        }
        Quad::Leaf(same) => {
            let at = bodies[same[0]];
            Pull { x: at.x, y: at.y, value: same.iter().map(|at| strengths[*at]).sum() }
        }
    });
    for (own, body) in bodies.iter_mut().enumerate() {
        tree.visit(|at, quad, square| {
            let pull = pulls[at];
            if pull.value == 0.0 {
                return false;
            }
            let (mut x, mut y) = (pull.x - body.x, pull.y - body.y);
            let width = square.x1 - square.x0;
            let mut l = x * x + y * y;
            // Things very close push only so much, and those in the same place somewhere.
            let mut soften = |x: &mut f64, y: &mut f64, l: &mut f64| {
                if *x == 0.0 {
                    *x = chance.jiggle();
                    *l += *x * *x;
                }
                if *y == 0.0 {
                    *y = chance.jiggle();
                    *l += *y * *y;
                }
                if *l < NEAREST {
                    *l = (NEAREST * *l).sqrt();
                }
            };
            if width * width / SMALL < l {
                if l < most {
                    soften(&mut x, &mut y, &mut l);
                    body.vx += x * pull.value * alpha / l;
                    body.vy += y * pull.value * alpha / l;
                }
                return false;
            }
            let Quad::Leaf(same) = quad else { return true };
            if l < most {
                if same[0] != own || same.len() > 1 {
                    soften(&mut x, &mut y, &mut l);
                }
                for other in same.iter().filter(|other| **other != own) {
                    let by = strengths[*other] * alpha / l;
                    body.vx += x * by;
                    body.vy += y * by;
                }
            }
            false
        });
    }
}

/// Moves circles off each other, the larger ones less.
fn part(bodies: &mut [Body], radii: &[f64], chance: &mut Chance) {
    let ahead = |b: &Body| Point::new(b.x + b.vx, b.y + b.vy);
    let tree = Tree::new(bodies.iter().map(ahead));
    let largest: Vec<f64> = tree.gather(|quad, largest: &[f64]| match quad {
        Quad::Inner(inside) => inside.iter().flatten().map(|at| largest[*at]).fold(0.0, f64::max),
        Quad::Leaf(same) => radii[same[0]],
    });
    for own in 0..bodies.len() {
        let (radius, at) = (radii[own], ahead(&bodies[own]));
        tree.visit(|quad_at, quad, square| {
            let r = radius + largest[quad_at];
            let Quad::Leaf(same) = quad else {
                return square.x0 <= at.x + r
                    && square.x1 >= at.x - r
                    && square.y0 <= at.y + r
                    && square.y1 >= at.y - r;
            };
            let other = same[0];
            if other > own {
                let to = ahead(&bodies[other]);
                let (mut x, mut y) = (at.x - to.x, at.y - to.y);
                let mut l = x * x + y * y;
                if l < r * r {
                    if x == 0.0 {
                        x = chance.jiggle();
                        l += x * x;
                    }
                    if y == 0.0 {
                        y = chance.jiggle();
                        l += y * y;
                    }
                    let l = l.sqrt();
                    let by = (r - l) / l;
                    let (x, y) = (x * by, y * by);
                    let theirs = largest[quad_at] * largest[quad_at];
                    let share = theirs / (radius * radius + theirs);
                    bodies[own].vx += x * share;
                    bodies[own].vy += y * share;
                    bodies[other].vx -= x * (1.0 - share);
                    bodies[other].vy -= y * (1.0 - share);
                }
            }
            false
        });
    }
}

pub struct Simulation {
    pub bodies: Vec<Body>,
    /// How much is still in motion, and what that tends to.
    pub alpha: f64,
    pub alpha_target: f64,
    /// Which part of the way there it goes in a tick.
    pub alpha_decay: f64,
    /// Below this everything is at rest.
    pub alpha_min: f64,
    forces: Vec<Force>,
    chance: Chance,
}

/// What is left of the speed after a tick.
const SLOWER: f64 = 0.6;

impl Simulation {
    pub fn new(mut bodies: Vec<Body>, forces: Vec<Force>) -> Self {
        for body in &mut bodies {
            if let Some(at) = body.held {
                body.hold(at);
            }
        }
        Self { bodies, alpha: 1.0, alpha_target: 0.0, alpha_decay: 0.02, alpha_min: 0.001, forces, chance: Chance(1.0) }
    }

    pub fn add(&mut self, force: Force) {
        self.forces.push(force);
    }

    pub fn tick(&mut self) {
        self.alpha += (self.alpha_target - self.alpha) * self.alpha_decay;
        for force in &self.forces {
            force.apply(&mut self.bodies, self.alpha, &mut self.chance);
        }
        for body in &mut self.bodies {
            if let Some(at) = body.held {
                body.hold(at);
                (body.vx, body.vy) = (0.0, 0.0);
            } else {
                body.vx *= SLOWER;
                body.vy *= SLOWER;
                body.x += body.vx;
                body.y += body.vy;
            }
        }
    }

    pub fn at_rest(&self) -> bool {
        self.alpha <= self.alpha_min
    }

    /// Runs until it has come to rest.
    pub fn settle(&mut self, alpha: f64) {
        self.alpha = alpha;
        while !self.at_rest() {
            self.tick();
        }
    }
}
