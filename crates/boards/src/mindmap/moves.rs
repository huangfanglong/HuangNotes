//! Where arrow keys and dragging lead on a laid out mind map.

use std::collections::HashMap;

use super::layout::{Branch, Layout, Placed, branch, outer};
use super::model::{Side, Slot};
use crate::board::space::{Point, Rect};
use crate::board::way::Way;

/// The first of the nearest. Positions are rounded, so a pixel makes no difference.
fn nearest<'a>(topics: impl Iterator<Item = &'a Placed>, distance: impl Fn(&Placed) -> f64) -> Option<&'a Placed> {
    let mut best = None;
    let mut least = f64::INFINITY;
    for one in topics {
        let far = distance(one);
        if far < least - 1.0 {
            (best, least) = (Some(one), far);
        }
    }
    best
}

/// The edge the topics of one parent line up on.
fn column(of: &Placed) -> f64 {
    if of.side == Some(Side::Left) { of.rect.right() } else { of.rect.x }
}

/// The topic an arrow key leads to, by where things are on the map.
pub fn neighbour<'a>(layout: &'a Layout, id: &str, way: Way) -> Option<&'a str> {
    let from = layout.get(id)?;
    let y = |one: &Placed| one.rect.middle().y;
    let towards = match way {
        Way::Left => Some(Side::Left),
        Way::Right => Some(Side::Right),
        Way::Up | Way::Down => None,
    };
    if towards.is_some() {
        if from.side.is_some() && from.side != towards {
            return layout.get(from.parent.as_deref()?).map(Placed::id);
        }
        let inside = layout.topics.iter().filter(|one| one.parent.as_deref() == Some(id) && one.side == towards);
        return nearest(inside, |one| (y(one) - y(from)).abs()).map(Placed::id);
    }
    let down = way == Way::Down;
    let there = |one: &&Placed| {
        (if down { y(one) > y(from) } else { y(one) < y(from) }) && (from.side.is_none() || one.side == from.side)
    };
    // Staying in the same column counts for more than being close.
    let aside = |one: &Placed| match from.side {
        Some(_) => 2.0 * (column(one) - column(from)).abs(),
        None => 0.2 * one.rect.middle().x.abs(),
    };
    let gap = |one: &Placed| {
        if down { one.rect.y - from.rect.bottom() } else { from.rect.y - one.rect.bottom() }
    };
    nearest(layout.topics.iter().filter(there), |one| gap(one) + aside(one)).map(Placed::id)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drop {
    pub slot: Slot,
    /// Dropped on a topic, not between two.
    pub onto: bool,
}

/// How far above the first and below the last topic a drop still joins them.
const MARGIN: f64 = 14.0;
/// How far beyond its outer edge a topic without others inside takes a drop.
const BEYOND: f64 = 60.0;

/// The other topics, also by parent and side, without the branch that is dragged.
struct Others<'a> {
    free: Vec<&'a Placed>,
    rows: HashMap<(&'a str, Side), Vec<&'a Placed>>,
}

impl<'a> Others<'a> {
    fn new(layout: &'a Layout, dragged: &str) -> Self {
        let mut others = Self { free: Vec::new(), rows: HashMap::new() };
        let mut skip = usize::MAX;
        for one in &layout.topics {
            if one.depth > skip {
                continue;
            }
            skip = usize::MAX;
            if one.id() == dragged {
                skip = one.depth;
                continue;
            }
            others.free.push(one);
            if let (Some(parent), Some(side)) = (&one.parent, one.side) {
                others.rows.entry((&parent[..], side)).or_default().push(one);
            }
        }
        others
    }

    fn row(&self, parent: &'a str, side: Side) -> &[&'a Placed] {
        self.rows.get(&(parent, side)).map_or(&[], Vec::as_slice)
    }
}

/// The sides on which a topic can have others.
fn sides(of: &Placed) -> &'static [Side] {
    match of.side {
        None => &[Side::Right, Side::Left],
        Some(Side::Right) => &[Side::Right],
        Some(Side::Left) => &[Side::Left],
    }
}

/// What letting go at `p` would do, or nothing where it would change nothing.
pub fn drop_at(layout: &Layout, p: Point, dragged: &str) -> Option<Drop> {
    let own = layout.get(dragged)?;
    own.parent.as_ref()?;
    let others = Others::new(layout, dragged);
    let place = |parent: &str, side: Option<Side>, before: Option<&str>, onto: bool| {
        let siblings = layout.topics.iter().filter(|one| one.parent == own.parent && one.side == own.side);
        let next = siblings.skip_while(|one| one.id() != dragged).nth(1).map(Placed::id);
        if own.parent.as_deref() == Some(parent) && side.or(own.side) == own.side && before == next {
            return None;
        }
        let side = if parent == layout.root().id() { side } else { None };
        Some(Drop { slot: Slot { parent: parent.into(), before: before.map(Into::into), side }, onto })
    };

    if let Some(over) = others.free.iter().find(|one| one.rect.holds(p, 2.0)) {
        let (Some(parent), Some(side)) = (&over.parent, over.side) else {
            let side = if p.x < over.rect.middle().x { Side::Left } else { Side::Right };
            return place(over.id(), Some(side), None, true);
        };
        let part = (p.y - over.rect.y) / over.rect.height;
        if part > 0.28 && part < 0.72 {
            return place(over.id(), over.side, None, true);
        }
        let mut beside = others.row(parent, side).iter().skip_while(|one| one.id() != over.id());
        let before = if part < 0.5 { beside.next() } else { beside.nth(1) };
        return place(parent, over.side, before.map(|one| one.id()), false);
    }

    let mut best = None;
    let mut least = f64::INFINITY;
    for parent in &others.free {
        for &side in sides(parent) {
            let row = others.row(parent.id(), side);
            let Some(all) = Rect::around(row.iter().map(|one| one.rect)) else { continue };
            let area = all.width * all.height;
            let reach = Rect::new(all.x, all.y - MARGIN, all.width, all.height + 2.0 * MARGIN);
            if reach.holds(p, 0.0) && area < least {
                (best, least) = (Some((parent, side, row)), area);
            }
        }
    }
    if let Some((parent, side, row)) = best {
        let before = row.iter().find(|one| one.rect.middle().y > p.y);
        return place(parent.id(), Some(side), before.map(|one| one.id()), false);
    }

    for one in &others.free {
        for &side in sides(one) {
            let x = if side == Side::Right { one.rect.right() } else { one.rect.x - BEYOND };
            let beyond = Rect::new(x, one.rect.y, BEYOND, one.rect.height);
            if others.row(one.id(), side).is_empty() && beyond.holds(p, 4.0) {
                return place(one.id(), Some(side), None, true);
            }
        }
    }
    None
}

pub struct Hint {
    /// Where the topic is that it will be inside of.
    pub parent: Rect,
    /// The middle of the left end of a short line where it will be, and how long that is.
    pub bar: Point,
    pub width: f64,
    pub curve: Branch,
}

pub fn hint_for(layout: &Layout, drop: &Drop, dragged: &str) -> Option<Hint> {
    let slot = &drop.slot;
    let parent = layout.get(&slot.parent)?;
    let side = parent.side.or(slot.side).unwrap_or(Side::Right);
    let others = Others::new(layout, dragged);
    let row = others.row(parent.id(), side);
    let before = slot.before.as_ref();
    let at = before.map_or(Some(row.len()), |before| row.iter().position(|one| one.id() == before))?;
    let (above, below) = (at.checked_sub(1).and_then(|above| row.get(above)), row.get(at));
    let near = above.or(below);
    let from = outer(parent.rect, side);
    let width = near.map_or(56.0, |near| near.rect.width).clamp(36.0, 120.0);
    let y = match (above, below) {
        (Some(above), Some(below)) => (above.rect.bottom() + below.rect.y) / 2.0,
        (Some(above), None) => above.rect.bottom() + 6.0,
        (None, Some(below)) => below.rect.y - 6.0,
        (None, None) => from.y,
    };
    let away = if side == Side::Right { 36.0 } else { -36.0 };
    let edge = near.map_or(from.x + away, |near| column(near));
    Some(Hint {
        parent: parent.rect,
        bar: Point::new(if side == Side::Right { edge } else { edge - width }, y),
        width,
        curve: branch(from, Point::new(edge, y), parent.depth),
    })
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::{arranged, at, book};
    use super::super::model::tests::{RIGHT, tree};
    use super::*;

    fn go(id: &str, ways: &[Way]) -> Option<String> {
        let layout = book();
        ways.iter().try_fold(id.to_owned(), |from, way| neighbour(&layout, &from, *way).map(str::to_owned))
    }

    #[test]
    fn arrows_lead_outwards_to_the_nearest_topic_and_inwards_to_the_parent() {
        assert_eq!(go("a", &[Way::Right]).unwrap(), "a1");
        assert_eq!(go("a2", &[Way::Right]).unwrap(), "y");
        assert_eq!(go("y", &[Way::Left]).unwrap(), "a2");
        assert_eq!(go("c", &[Way::Left]).unwrap(), "c1");
        assert_eq!(go("c1", &[Way::Right, Way::Right]).unwrap(), "r");
        assert_eq!(go("b", &[Way::Right]), None);
    }

    #[test]
    fn arrows_leave_the_root_on_both_sides() {
        assert!(["a", "b"].contains(&&go("r", &[Way::Right]).unwrap()[..]));
        assert!(["c", "d"].contains(&&go("r", &[Way::Left]).unwrap()[..]));
    }

    #[test]
    fn arrows_stay_in_the_column_going_up_and_down_across_branches() {
        let wide = arranged(&tree("r(a(a1 a2) b(b1 b2))", &[("a", RIGHT), ("b", RIGHT)]), &[]);
        let down = |id| neighbour(&wide, id, Way::Down);
        assert_eq!(["a", "a1", "a2", "b1", "b2"].map(down), [Some("b"), Some("a2"), Some("b1"), Some("b2"), None]);
        assert_eq!(neighbour(&wide, "b1", Way::Up), Some("a2"));
    }

    fn over(layout: &Layout, id: &str, part: f64) -> Point {
        let rect = at(layout, id);
        Point::new(rect.x + 30.0, rect.y + rect.height * part)
    }

    fn slot(parent: &str, before: Option<&str>, side: Option<Side>) -> Option<Slot> {
        Some(Slot { parent: parent.into(), before: before.map(Into::into), side })
    }

    fn dropped(p: Point, dragged: &str) -> Option<Slot> {
        drop_at(&book(), p, dragged).map(|drop| drop.slot)
    }

    #[test]
    fn a_topic_goes_into_the_one_it_is_dropped_on() {
        let layout = book();
        let drop = drop_at(&layout, over(&layout, "b", 0.5), "x").unwrap();
        assert_eq!((Some(drop.slot), drop.onto), (slot("b", None, None), true));
    }

    #[test]
    fn a_topic_goes_above_or_below_near_the_edges() {
        let layout = book();
        assert_eq!(dropped(over(&layout, "b", 0.1), "x"), slot("r", Some("b"), Some(Side::Right)));
        assert_eq!(dropped(over(&layout, "b", 0.9), "x"), slot("r", None, Some(Side::Right)));
        assert_eq!(dropped(over(&layout, "x", 0.9), "b"), slot("a2", Some("y"), None));
    }

    #[test]
    fn a_drop_in_the_gap_between_two_topics_is_taken() {
        let layout = book();
        let (c, d) = (at(&layout, "c"), at(&layout, "d"));
        let gap = Point::new(c.x + 20.0, (c.middle().y + d.middle().y) / 2.0);
        let drop = drop_at(&layout, gap, "x").unwrap();
        assert_eq!((Some(drop.slot), drop.onto), (slot("r", Some("d"), Some(Side::Left)), false));
    }

    #[test]
    fn the_side_of_the_root_can_be_chosen() {
        let root = at(&book(), "r");
        assert_eq!(dropped(Point::new(root.x + 5.0, 0.0), "x"), slot("r", None, Some(Side::Left)));
        assert_eq!(dropped(Point::new(root.x + 75.0, 0.0), "x"), slot("r", None, Some(Side::Right)));
    }

    #[test]
    fn a_drop_just_beyond_a_topic_without_others_inside_is_taken() {
        let b = at(&book(), "b");
        assert_eq!(dropped(Point::new(b.right() + 30.0, b.middle().y), "x"), slot("b", None, None));
    }

    #[test]
    fn a_drop_on_itself_inside_itself_where_it_is_or_far_away_does_nothing() {
        let layout = book();
        let over = |id, part| over(&layout, id, part);
        for (p, dragged) in [
            (over("a2", 0.5), "a2"),
            (over("y", 0.5), "a2"),
            (over("x", 0.9), "y"),
            (over("y", 0.1), "x"),
            (Point::new(5000.0, 0.0), "x"),
            (over("a", 0.5), "r"),
        ] {
            assert_eq!(dropped(p, dragged), None, "{p:?} {dragged}");
        }
    }

    #[test]
    fn a_line_shows_between_the_two_topics() {
        let layout = book();
        let drop = drop_at(&layout, over(&layout, "x", 0.9), "b").unwrap();
        let hint = hint_for(&layout, &drop, "b").unwrap();
        assert_eq!((hint.parent, hint.bar.x), (at(&layout, "a2"), at(&layout, "x").x));
        assert!(hint.bar.y > at(&layout, "x").bottom() && hint.bar.y < at(&layout, "y").y);
    }
}
