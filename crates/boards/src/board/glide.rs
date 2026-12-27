//! Lets things move to where they belong instead of jumping there.

use std::collections::HashMap;

use super::motion::Tween;
use super::space::Point;

/// Beyond this many a movement would only stutter.
const MOST: usize = 600;

pub type Places = HashMap<String, Point>;

#[derive(Default)]
pub struct Glide {
    /// Where everything is now, and where it belongs.
    at: Places,
    goal: Places,
    /// Those on their way, with the place where each set out.
    from: Places,
    tween: Option<Tween>,
}

impl Glide {
    pub fn at(&self, id: &str) -> Option<Point> {
        self.at.get(id).copied()
    }

    /// `still` puts everything there at once. `origin` tells where something new comes from.
    pub fn to(&mut self, goal: Places, now: f64, still: bool, origin: impl Fn(&str) -> Option<String>) {
        if goal == self.goal && !still {
            return;
        }
        self.from.clear();
        if !still {
            for (id, place) in &goal {
                let start = self.at(id).or_else(|| self.at(&origin(id)?)).unwrap_or(*place);
                if start != *place {
                    self.from.insert(id.clone(), start);
                }
            }
        }
        if self.from.len() > MOST {
            self.from.clear();
        }
        self.at = goal.clone();
        self.at.extend(self.from.iter().map(|(id, start)| (id.clone(), *start)));
        self.goal = goal;
        self.tween = (!self.from.is_empty()).then(|| Tween::new(now));
    }

    /// Puts things somewhere else at once, as when they were dragged there.
    pub fn carry<'a>(&mut self, ids: impl IntoIterator<Item = &'a String>, by: Point) {
        self.tween = None;
        for id in ids {
            if let Some(at) = self.at.get_mut(id) {
                *at = at.plus(by);
            }
        }
        // They are not where they belong, so the next goal counts even if it is this one.
        self.goal.clear();
    }

    /// Whether something is on its way.
    pub fn moves(&self) -> bool {
        self.tween.is_some()
    }

    /// Goes on to this moment.
    pub fn step(&mut self, now: f64) {
        let Some(t) = self.tween.map(|tween| tween.at(now)) else { return };
        if t < 1.0 {
            for (id, start) in &self.from {
                self.at.insert(id.clone(), start.towards(self.goal[id], t));
            }
        } else {
            self.at.clone_from(&self.goal);
            self.tween = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(all: &[(&str, f64)]) -> Places {
        all.iter().map(|(id, x)| ((*id).to_owned(), Point::new(*x, 0.0))).collect()
    }

    fn nowhere(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn things_glide_and_new_ones_come_out_of_others() {
        let mut glide = Glide::default();
        glide.to(places(&[("a", 0.0)]), 0.0, true, nowhere);
        glide.to(places(&[("a", 100.0), ("b", 200.0), ("c", 50.0)]), 0.0, false, |id| (id == "b").then(|| "a".into()));
        let x = |glide: &Glide, id: &str| glide.at(id).unwrap().x;
        assert_eq!((x(&glide, "a"), x(&glide, "b"), x(&glide, "c")), (0.0, 0.0, 50.0));
        glide.step(0.1);
        assert!(glide.moves() && x(&glide, "a") > 50.0 && x(&glide, "b") > x(&glide, "a") && x(&glide, "b") < 200.0);
        glide.step(0.5);
        assert_eq!((x(&glide, "a"), x(&glide, "b"), glide.moves()), (100.0, 200.0, false));
    }

    #[test]
    fn a_movement_goes_on_when_its_goal_stays_and_ends_at_once_when_asked() {
        let mut glide = Glide::default();
        glide.to(places(&[("a", 0.0)]), 0.0, true, nowhere);
        glide.to(places(&[("a", 100.0)]), 0.0, false, nowhere);
        glide.step(0.1);
        let half = glide.at("a");
        glide.to(places(&[("a", 100.0)]), 0.1, false, nowhere);
        assert_eq!(glide.at("a"), half);
        glide.step(0.15);
        assert!(glide.moves() && glide.at("a") != half);
        glide.to(places(&[("a", 100.0)]), 0.15, true, nowhere);
        assert_eq!((glide.at("a"), glide.moves()), (Some(Point::new(100.0, 0.0)), false));
    }

    #[test]
    fn what_was_carried_goes_on_from_there() {
        let mut glide = Glide::default();
        glide.to(places(&[("a", 0.0), ("b", 0.0)]), 0.0, true, nowhere);
        glide.carry([&"a".to_owned()], Point::new(30.0, 0.0));
        assert_eq!((glide.at("a").unwrap().x, glide.at("b").unwrap().x), (30.0, 0.0));
        glide.to(places(&[("a", 0.0), ("b", 0.0)]), 0.0, false, nowhere);
        glide.step(0.05);
        assert!(glide.moves() && glide.at("a").unwrap().x > 0.0);
    }
}
