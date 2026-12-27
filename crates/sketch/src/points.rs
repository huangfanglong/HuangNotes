//! Changes of the points of lines, as `linearElementEditor.ts` of Excalidraw 0.18 (MIT)
//! makes them: the first point stays at 0, 0 and nothing jumps, also in a turned line.

use crate::elbow::ElbowChange;
use crate::element::Binding;
use crate::math::{Point, pt};
use crate::scene::Scene;

impl Scene {
    /// Gives a line other points. `by` is how far its first one was moved.
    fn put_points(
        &mut self,
        id: &str,
        points: Vec<Point>,
        by: Point,
        start: Option<Option<Binding>>,
        end: Option<Option<Binding>>,
    ) {
        let Some(line) = self.get(id).cloned() else { return };
        let mut next = (*line).clone();
        next.set_points(points.into());
        // Its middle is another one now, around which it is turned.
        let moved = self.coords(&line).center() - self.coords(&next).center();
        let by = by.turned(moved, line.angle);
        (next.x, next.y) = (line.x + by.x, line.y + by.y);
        if let Some(linear) = next.linear_mut() {
            linear.start = start.unwrap_or_else(|| linear.start.take());
            linear.end = end.unwrap_or_else(|| linear.end.take());
        }
        self.change(id, |line| *line = next);
    }

    pub fn move_points(&mut self, id: &str, moved: &[(usize, Point)], dragging: bool) {
        self.move_points_bound(id, moved, None, None, dragging);
    }

    /// Moves some points of a line and changes what its ends hold on to.
    pub fn move_points_bound(
        &mut self,
        id: &str,
        moved: &[(usize, Point)],
        start: Option<Option<Binding>>,
        end: Option<Option<Binding>>,
        dragging: bool,
    ) {
        let Some(line) = self.get(id).cloned() else { return };
        let Some(points) = line.points().filter(|points| !points.is_empty()) else { return };
        let place = |at: usize| moved.iter().find(|(index, _)| *index == at).map_or(points[at], |(_, p)| *p);
        if line.is_elbow() {
            let ends = vec![place(0), place(points.len() - 1)];
            self.change_elbow(id, ElbowChange { points: Some(ends), start, end, ..ElbowChange::default() }, dragging);
            return;
        }
        let by = moved.iter().find(|(index, _)| *index == 0).map_or(pt(0.0, 0.0), |(_, p)| *p) - points[0];
        let next = (0..points.len()).map(|at| place(at) - by).collect();
        self.put_points(id, next, by, start, end);
    }

    pub fn delete_points(&mut self, id: &str, gone: &[usize]) {
        let Some(line) = self.get(id).cloned() else { return };
        let Some(points) = line.points() else { return };
        let left: Vec<Point> =
            points.iter().enumerate().filter(|(at, _)| !gone.contains(at)).map(|(_, p)| *p).collect();
        let by = left.first().copied().unwrap_or(pt(0.0, 0.0));
        self.put_points(id, left.into_iter().map(|p| p - by).collect(), by, None, None);
    }

    pub fn add_point(&mut self, id: &str, at: usize, p: Point) {
        let Some(line) = self.get(id).cloned() else { return };
        let Some(points) = line.points() else { return };
        let mut next = points.to_vec();
        next.insert(at.min(next.len()), p);
        if at >= points.len() {
            self.put_points(id, next, pt(0.0, 0.0), None, None);
        } else {
            self.change(id, |line| line.set_points(next.into()));
        }
    }

    /// Doubles points, the new ones halfway to the next. Returns which those are.
    pub fn double_points(&mut self, id: &str, chosen: &[usize]) -> Vec<usize> {
        let Some(line) = self.get(id).cloned() else { return Vec::new() };
        let Some(points) = line.points() else { return Vec::new() };
        let (mut next, mut new) = (Vec::new(), Vec::new());
        for (at, p) in points.iter().enumerate() {
            next.push(*p);
            if chosen.contains(&at) {
                new.push(next.len());
                next.push(points.get(at + 1).map_or(*p, |after| p.middle(*after)));
            }
        }
        let last = next.len() - 1;
        let at_end = new.last() == Some(&last);
        let end = next[last];
        self.change(id, |line| line.set_points(next.into()));
        if at_end {
            self.move_points(id, &[(last, end + pt(30.0, 30.0))], false);
        }
        new
    }
}
