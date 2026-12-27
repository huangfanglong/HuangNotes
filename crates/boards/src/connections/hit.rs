//! Finds what is under the pointer and where an arrow key leads.

use crate::board::space::Point;
use crate::board::way::Way;

/// The dot at `p`, or the nearest of those that are almost there. Dots have a middle and
/// a radius, and are drawn `scale` times as large.
pub fn dot_at(dots: impl IntoIterator<Item = (Point, f64)>, p: Point, slack: f64, scale: f64) -> Option<usize> {
    let mut best = None;
    let mut least = slack;
    for (number, (at, radius)) in dots.into_iter().enumerate() {
        let beyond = at.far(p) - radius * scale;
        if beyond <= least {
            (best, least) = (Some(number), beyond);
        }
    }
    best
}

/// The next thing in a direction. Straight ahead counts for more than near.
pub fn towards(all: impl IntoIterator<Item = Point>, from: Point, way: Way) -> Option<usize> {
    let (x, y) = match way {
        Way::Left => (-1.0, 0.0),
        Way::Right => (1.0, 0.0),
        Way::Up => (0.0, -1.0),
        Way::Down => (0.0, 1.0),
    };
    let mut best = None;
    let mut least = f64::INFINITY;
    for (number, one) in all.into_iter().enumerate() {
        let by = one.minus(from);
        let ahead = by.x * x + by.y * y;
        let aside = (by.x * y).abs() + (by.y * x).abs();
        if ahead <= 0.0 || aside > 2.0 * ahead {
            continue;
        }
        let far = ahead + 2.0 * aside;
        if far < least {
            (best, least) = (Some(number), far);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn the_dot_under_the_pointer_comes_first_then_the_nearest_within_reach() {
        let at = |p| dot_at([(Point::new(0.0, 0.0), 10.0), (Point::new(24.0, 0.0), 10.0)], p, 4.0, 1.0);
        assert_eq!([at(p(3.0, 4.0)), at(p(13.0, 0.0)), at(p(0.0, 13.0))], [Some(0), Some(1), Some(0)]);
        assert_eq!(at(p(0.0, 15.0)), None);
    }

    #[test]
    fn arrows_go_ahead_rather_than_aside() {
        let all = [p(0.0, 0.0), p(100.0, 10.0), p(40.0, 60.0), p(-10.0, -80.0)];
        let go = |way| towards(all, all[0], way);
        assert_eq!([go(Way::Right), go(Way::Down), go(Way::Up)], [Some(1), Some(2), Some(3)]);
        assert_eq!(go(Way::Left), None);
    }
}
