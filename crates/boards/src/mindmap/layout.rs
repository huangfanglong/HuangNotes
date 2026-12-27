//! Places the topics of a mind map on both sides of the root. Every branch gets a strip
//! of its own, so what stands in one line belongs together.

use std::collections::HashMap;
use std::rc::Rc;

use rune::shape::{DiagramPathSpec, PathBudget, PathCommand};
use rune::{Color, Shape};

use super::model::{Side, Topic};
use crate::board::space::{Point, Rect, Size, round};

#[derive(Clone, Debug)]
pub struct Placed {
    pub topic: Rc<Topic>,
    pub parent: Option<String>,
    /// None for the root.
    pub side: Option<Side>,
    pub depth: usize,
    pub rect: Rect,
    /// Topics inside that can't be seen because it is folded.
    pub hidden: usize,
}

impl Placed {
    pub fn id(&self) -> &str {
        &self.topic.id
    }
}

pub struct Layout {
    /// From the root down, each branch in one piece.
    pub topics: Vec<Placed>,
    by_id: HashMap<String, usize>,
    pub bounds: Rect,
}

impl Layout {
    pub fn get(&self, id: &str) -> Option<&Placed> {
        self.by_id.get(id).map(|at| &self.topics[*at])
    }

    pub fn root(&self) -> &Placed {
        &self.topics[0]
    }
}

/// Room for the curve between a topic and those inside it, by its depth.
const ACROSS: [f64; 3] = [64.0, 46.0, 36.0];
/// Room between neighbours, by their depth.
const BETWEEN: [f64; 4] = [0.0, 22.0, 9.0, 4.0];

fn step(sizes: &[f64], depth: usize) -> f64 {
    sizes[depth.min(sizes.len() - 1)]
}

struct Strip<'a> {
    topic: &'a Rc<Topic>,
    size: Size,
    depth: usize,
    inner: Vec<Strip<'a>>,
    height: f64,
    /// The middle of the topic, from the top of the strip.
    middle: f64,
    /// The top of the first strip inside, from the top of this one.
    start: f64,
}

/// Puts strips below each other. Returns their height, and what is halfway between the
/// first and the last topic.
fn stack(strips: &[Strip]) -> (f64, f64) {
    let (Some(first), Some(last)) = (strips.first(), strips.last()) else { return (0.0, 0.0) };
    let between = step(&BETWEEN, first.depth) * (strips.len() - 1) as f64;
    let height = strips.iter().map(|strip| strip.height).sum::<f64>() + between;
    (height, (first.middle + height - last.height + last.middle) / 2.0)
}

type Measure<'a> = &'a dyn Fn(&Topic, usize) -> Size;

fn strip<'a>(topic: &'a Rc<Topic>, depth: usize, measure: Measure) -> Strip<'a> {
    let size = measure(topic, depth);
    let inside: &[_] = if topic.folded { &[] } else { &topic.children };
    let inner: Vec<Strip> = inside.iter().map(|child| strip(child, depth + 1, measure)).collect();
    let (height, half) = stack(&inner);
    let middle = half.max(size.height / 2.0);
    let below = (height - half).max(size.height / 2.0);
    Strip { topic, size, depth, inner, height: middle + below, middle, start: middle - half }
}

/// `edge` is where the topics begin, seen from the root.
fn place(strips: &[Strip], parent: &str, side: Side, edge: f64, top: f64, out: &mut Vec<Placed>) {
    let mut y = top;
    for Strip { topic, size, depth, inner, height, middle, start } in strips {
        let x = if side == Side::Right { edge } else { edge - size.width };
        out.push(Placed {
            topic: Rc::clone(topic),
            parent: Some(parent.into()),
            side: Some(side),
            depth: *depth,
            rect: Rect::at(Point::new(x, round(y + middle - size.height / 2.0)), *size),
            hidden: if topic.folded { topic.count() } else { 0 },
        });
        let room = step(&ACROSS, *depth);
        let edge = if side == Side::Right { edge + size.width + room } else { x - room };
        place(inner, &topic.id, side, edge, y + start, out);
        y += height + step(&BETWEEN, *depth);
    }
}

pub fn arrange(root: &Rc<Topic>, measure: Measure) -> Layout {
    let size = measure(root, 0);
    let rect = Rect::at(Point::new(-round(size.width / 2.0), -round(size.height / 2.0)), size);
    let own = Placed { topic: root.clone(), parent: None, side: None, depth: 0, rect, hidden: 0 };
    let mut topics = vec![own];
    for side in [Side::Right, Side::Left] {
        let strips: Vec<Strip> = root.on_side(Some(side)).into_iter().map(|child| strip(child, 1, measure)).collect();
        let edge = if side == Side::Right { rect.right() + ACROSS[0] } else { rect.x - ACROSS[0] };
        place(&strips, &root.id, side, edge, -stack(&strips).1, &mut topics);
    }
    let by_id = topics.iter().enumerate().map(|(at, one)| (one.id().to_owned(), at)).collect();
    let bounds = Rect::around(topics.iter().map(|one| one.rect)).unwrap_or(rect);
    Layout { topics, by_id, bounds }
}

/// Where a branch leaves a topic for that side.
pub fn outer(of: Rect, side: Side) -> Point {
    Point::new(if side == Side::Right { of.right() } else { of.x }, of.y + of.height / 2.0)
}

/// Where a branch arrives at a topic.
pub fn inner(of: Rect, side: Side) -> Point {
    outer(of, if side == Side::Right { Side::Left } else { Side::Right })
}

/// How thick a branch is where it leaves a topic of this depth.
fn thickness(depth: usize) -> f64 {
    (5.2 * 0.6_f64.powi(depth as i32)).max(1.3)
}

/// The outline of a curve that gets thinner on its way: there along one side and back
/// along the other. Each side has its two ends and the two points that pull it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch(pub [Point; 8]);

pub fn branch(from: Point, to: Point, depth: usize) -> Branch {
    let (thick, thin) = (thickness(depth) / 2.0, thickness(depth + 1) / 2.0);
    let bend = (to.x - from.x) / 2.0;
    let x = from.x + bend;
    // On a steep curve moving the edges up and down makes no width. The same amount to
    // the side, by how much it leans, keeps the middle as thick.
    let lean = (2.0 * (to.y - from.y)).atan2((2.0 * bend).abs());
    let turn = if bend == 0.0 { 0.0 } else { bend.signum() };
    let aside = (thick + thin) / 1.5 * (lean / 2.0).tan() * turn;
    let p = Point::new;
    Branch([
        p(from.x, from.y - thick),
        p(x + aside, from.y - thick),
        p(x + aside, to.y - thin),
        p(to.x, to.y - thin),
        p(to.x, to.y + thin),
        p(x - aside, to.y + thin),
        p(x - aside, from.y + thick),
        p(from.x, from.y + thick),
    ])
}

impl Branch {
    pub fn shifted(self, by: Point) -> Self {
        Self(self.0.map(|p| p.plus(by)))
    }

    /// As a path in an SVG.
    pub fn svg(self) -> String {
        let [a, b, c, d, e, f, g, h] = self.0.map(|p| format!("{} {}", hundredths(p.x), hundredths(p.y)));
        format!("M{a}C{b} {c} {d}L{e}C{f} {g} {h}Z")
    }

    /// Adds it to a drawing.
    pub fn fill(self, shape: Shape, color: Color) -> Shape {
        /// Rune draws only those curves smoothly of which it knows that they don't cross
        /// themselves. It looks at each piece of them coarsely, so there have to be some.
        const PIECES: u8 = 6;
        let [a, b, c, d, e, f, g, h] = self.0;
        let side = |curve: [Point; 4]| {
            (0..PIECES).map(move |piece| {
                let at = |piece: u8| f64::from(piece) / f64::from(PIECES);
                let (pull, end) = piece_of(curve, at(piece), at(piece + 1));
                PathCommand::QuadTo(pull.f32(), end.f32())
            })
        };
        let mut path = vec![PathCommand::MoveTo(a.f32())];
        path.extend(side([a, b, c, d]));
        path.push(PathCommand::LineTo(e.f32()));
        path.extend(side([e, f, g, h]));
        path.push(PathCommand::Close);
        let budget = PathBudget::DEFAULT.with_max_projected_area_px(4096.0 * 4096.0);
        shape.fill_diagram_path_with_budget(DiagramPathSpec::new(path), color, budget)
    }
}

/// The part of a curve between two places as a curve with one point that pulls it. Returns
/// that point and the end.
fn piece_of([a, b, c, d]: [Point; 4], start: f64, end: f64) -> (Point, Point) {
    let at = |s: f64, t: f64, u: f64| {
        let (ab, bc, cd) = (a.towards(b, s), b.towards(c, s), c.towards(d, s));
        ab.towards(bc, t).towards(bc.towards(cd, t), u)
    };
    let [p, q, r, s] = [at(start, start, start), at(start, start, end), at(start, end, end), at(end, end, end)];
    let pull = |p: f64, q: f64, r: f64, s: f64| (3.0 * (q + r) - p - s) / 4.0;
    (Point::new(pull(p.x, q.x, r.x, s.x), pull(p.y, q.y, r.y, s.y)), s)
}

fn hundredths(n: f64) -> f64 {
    // Adding nothing turns a zero below zero into a plain one.
    round(n * 100.0) / 100.0 + 0.0
}

#[cfg(test)]
pub mod tests {
    use super::super::model::tests::{LEFT, RIGHT, tree};
    use super::*;

    type Sizes<'a> = &'a [(&'a str, f64, f64)];

    /// Every topic is 80 wide and 20 high, or as given.
    pub fn arranged(root: &Rc<Topic>, sizes: Sizes) -> Layout {
        arrange(root, &|topic, _| {
            let own = sizes.iter().find(|(id, ..)| *id == topic.id);
            own.map_or(Size::new(80.0, 20.0), |(_, width, height)| Size::new(*width, *height))
        })
    }

    pub fn book() -> Layout {
        let root = tree("r(a(a1 a2(x y z)) b c(c1 c2) d)", &[("a", RIGHT), ("b", RIGHT), ("c", LEFT), ("d", LEFT)]);
        arranged(&root, &[])
    }

    pub fn at(layout: &Layout, id: &str) -> Rect {
        layout.get(id).unwrap().rect
    }

    fn y(layout: &Layout, id: &str) -> f64 {
        at(layout, id).middle().y
    }

    #[test]
    fn every_topic_is_clear_of_the_others() {
        let layout = book();
        for (n, one) in layout.topics.iter().enumerate() {
            for other in &layout.topics[n + 1..] {
                assert!(!one.rect.touches(other.rect, 0.0), "{} {}", one.id(), other.id());
            }
        }
    }

    #[test]
    fn topics_are_on_their_side_further_out_with_every_step() {
        let layout = book();
        let x = |id| at(&layout, id).x;
        assert_eq!(at(&layout, "r").middle(), Point::default());
        assert!(x("a") > x("r") + 80.0 && x("a1") > x("a") + 80.0);
        assert!(x("c") + 80.0 < x("r") && x("c1") + 80.0 < x("c"));
    }

    #[test]
    fn the_order_goes_from_top_to_bottom_and_parents_are_in_the_middle() {
        let layout = book();
        let y = |id| y(&layout, id);
        assert!(y("a1") < y("a2") && y("x") < y("y"));
        assert_eq!(y("a2"), y("y"));
        // Places are whole pixels, so a middle can be half of one off.
        assert!((y("c") - (y("c1") + y("c2")) / 2.0).abs() < 1.0);
        assert!((y("a") + y("b")).abs() / 2.0 < 1.0);
    }

    #[test]
    fn topics_of_different_widths_line_up_on_the_side_of_their_parent() {
        let root = tree("r(a(p q) b(s t))", &[("a", RIGHT), ("b", LEFT)]);
        let wide = arranged(&root, &[("p", 200.0, 20.0), ("s", 200.0, 20.0)]);
        assert_eq!(at(&wide, "p").x, at(&wide, "q").x);
        assert_eq!(at(&wide, "s").right(), at(&wide, "t").right());
    }

    #[test]
    fn a_tall_topic_gets_the_room_it_needs() {
        let root = tree("r(a(p) b)", &[("a", RIGHT), ("b", RIGHT)]);
        let tall = arranged(&root, &[("a", 80.0, 120.0)]);
        assert_eq!(y(&tall, "p"), y(&tall, "a"));
        assert!(at(&tall, "b").y >= at(&tall, "a").bottom());
    }

    #[test]
    fn what_is_folded_is_left_out_and_counted() {
        let folded = |topic: &mut Topic| (topic.side, topic.folded) = (Some(Side::Right), true);
        let layout = arranged(&tree("r(a(a1 a2(x)))", &[("a", folded)]), &[]);
        assert_eq!(layout.topics.iter().map(Placed::id).collect::<Vec<_>>(), ["r", "a"]);
        assert_eq!(layout.get("a").unwrap().hidden, 3);
    }

    #[test]
    fn a_layout_is_as_large_as_what_it_holds() {
        let layout = arranged(&tree("r(a)", &[("a", RIGHT)]), &[]);
        assert_eq!(layout.bounds, Rect::new(-40.0, -10.0, 80.0 + 64.0 + 80.0, 20.0));
    }

    #[test]
    fn a_branch_starts_and_ends_where_it_should_and_gets_thinner() {
        let Branch([start, _, _, end, ..]) = branch(Point::default(), Point::new(60.0, 40.0), 0);
        assert_eq!((start, end), (Point::new(0.0, -thickness(0) / 2.0), Point::new(60.0, 40.0 - thickness(1) / 2.0)));
        assert!(thickness(1) < thickness(0) && thickness(9) > 1.0);
        let level = branch(Point::default(), Point::new(60.0, 0.0), 0).svg();
        assert_eq!(level, "M0 -2.6C30 -2.6 30 -1.56 60 -1.56L60 1.56C30 1.56 30 2.6 0 2.6Z");
    }

    #[test]
    fn a_branch_goes_from_the_outer_edge_of_one_topic_to_the_inner_edge_of_the_next() {
        let one = Rect::new(10.0, 10.0, 80.0, 20.0);
        assert_eq!((outer(one, Side::Left), inner(one, Side::Left)), (Point::new(10.0, 20.0), Point::new(90.0, 20.0)));
    }
}
