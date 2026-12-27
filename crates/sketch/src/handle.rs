//! The places by which selected elements are made larger or turned, from
//! `transformHandles.ts` and `resizeTest.ts` of Excalidraw 0.18 (MIT).

use std::f64::consts::FRAC_PI_4;
use std::rc::Rc;

use rune::Cursor;

use crate::element::Element;
use crate::math::{Bounds, Line, Point, pt, round, sign};
use crate::scene::Scene;

/// How large a handle is on screen, and how far from it one can still take it.
pub const SIZE: f64 = 8.0;
/// Between what is selected and the line around it.
pub const ROOM: f64 = 4.0;
/// From that line to the handle for turning.
const TURN: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    N,
    E,
    S,
    W,
    Nw,
    Ne,
    Sw,
    Se,
    Turn,
}

impl Handle {
    pub const CORNERS: [Self; 4] = [Self::Nw, Self::Ne, Self::Sw, Self::Se];

    pub fn is_up(self) -> bool {
        matches!(self, Self::N | Self::Nw | Self::Ne)
    }

    pub fn is_down(self) -> bool {
        matches!(self, Self::S | Self::Sw | Self::Se)
    }

    pub fn is_left(self) -> bool {
        matches!(self, Self::W | Self::Nw | Self::Sw)
    }

    pub fn is_right(self) -> bool {
        matches!(self, Self::E | Self::Ne | Self::Se)
    }

    pub fn is_corner(self) -> bool {
        Self::CORNERS.contains(&self)
    }

    /// The pointer over it, for something that is turned and may be mirrored.
    pub fn cursor(self, element: Option<&Element>) -> Cursor {
        let swapped = element.is_some_and(|one| sign(one.width) * sign(one.height) == -1.0);
        let way = match self {
            Self::Turn => return Cursor::Grab,
            Self::N | Self::S => 0,
            Self::E | Self::W => 2,
            Self::Ne | Self::Sw => {
                if swapped {
                    3
                } else {
                    1
                }
            }
            Self::Nw | Self::Se => {
                if swapped {
                    1
                } else {
                    3
                }
            }
        };
        let turns = element.map_or(0.0, |one| round(one.angle / FRAC_PI_4));
        match (way + turns as i64).rem_euclid(4) {
            0 => Cursor::ResizeNs,
            1 => Cursor::ResizeNesw,
            2 => Cursor::ResizeEw,
            _ => Cursor::ResizeNwse,
        }
    }
}

/// Something that can be made larger or turned: its box, the way it is turned, and how
/// far from it the handles are on screen.
#[derive(Clone, Debug)]
pub struct Held {
    pub around: Bounds,
    pub angle: f64,
    pub room: f64,
    corners: Vec<Handle>,
    turns: bool,
    sides: bool,
}

impl Held {
    /// Several elements at once.
    pub fn many(around: Bounds, turns: bool) -> Self {
        Self { around, angle: 0.0, room: ROOM + 2.0, corners: Handle::CORNERS.to_vec(), turns, sides: true }
    }

    /// One element, unless it can't be changed.
    pub fn one(scene: &Scene, element: &Rc<Element>) -> Option<Self> {
        if element.locked || element.is_elbow() {
            return None;
        }
        let points = element.points().map(|points| &points[..]);
        let mut corners = Handle::CORNERS.to_vec();
        if let Some([_, end]) = points
            && end.x * end.y < 0.0
        {
            corners.retain(|corner| matches!(corner, Handle::Ne | Handle::Sw));
        }
        let room = if element.is_linear() {
            ROOM + 8.0
        } else if element.is_image() {
            0.0
        } else {
            ROOM
        };
        // A straight line only has its two ends.
        let straight = element.is_linear() && points.is_some_and(|points| points.len() < 3);
        (!straight).then(|| Self {
            around: scene.coords_with_label(element),
            angle: element.angle,
            room,
            corners,
            turns: !element.is_frame(),
            sides: true,
        })
    }

    /// Where the handles that can be seen have their middle.
    pub fn handles(&self, zoom: f64) -> Vec<(Handle, Point)> {
        let Bounds { x1, y1, x2, y2 } = self.around.grown(self.room / zoom);
        let center = self.around.center();
        let place = |handle: Handle| match handle {
            Handle::Nw => pt(x1, y1),
            Handle::Ne => pt(x2, y1),
            Handle::Sw => pt(x1, y2),
            Handle::Se => pt(x2, y2),
            _ => pt(center.x, y1 - TURN / zoom),
        };
        let turn = self.turns.then_some(Handle::Turn);
        turn.into_iter()
            .chain(self.corners.iter().copied())
            .map(|handle| (handle, place(handle).turned(center, self.angle)))
            .collect()
    }

    /// The handle at a place. The sides can be dragged as well.
    pub fn at(&self, p: Point, zoom: f64, size: f64) -> Option<Handle> {
        let reach = size / 2.0 / zoom;
        let on = |at: Point| (at.x - p.x).abs() <= reach && (at.y - p.y).abs() <= reach;
        if let Some((handle, _)) = self.handles(zoom).into_iter().find(|(_, at)| on(*at)) {
            return Some(handle);
        }
        if !self.sides {
            return None;
        }
        let room = if self.room == 0.0 { 0.0 } else { ROOM } / zoom;
        let center = self.around.center();
        let [a, b, c, d] = self.around.grown(room).corners().map(|corner| corner.turned(center, self.angle));
        let sides = [(Handle::N, a, b), (Handle::E, b, c), (Handle::S, c, d), (Handle::W, d, a)];
        sides.into_iter().find(|(_, from, to)| Line(*from, *to).distance(p) < ROOM / zoom).map(|(side, ..)| side)
    }
}

/// How far a place is from the handle that was taken there.
pub fn missed(scene: &Scene, elements: &[Rc<Element>], handle: Handle, p: Point) -> Point {
    let (around, angle) = match elements {
        [one] => (scene.coords(one), one.angle),
        _ => (scene.common_bounds(elements).unwrap_or(Bounds::NONE), 0.0),
    };
    let center = around.center();
    let flat = p.turned(center, -angle);
    let x = if handle.is_left() {
        around.x1
    } else if handle.is_right() {
        around.x2
    } else {
        center.x
    };
    let y = if handle.is_up() {
        around.y1
    } else if handle.is_down() {
        around.y2
    } else {
        center.y
    };
    if handle == Handle::Turn { pt(0.0, 0.0) } else { (flat - pt(x, y)).turned(pt(0.0, 0.0), angle) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::Kind;

    #[test]
    fn handles_are_around_what_they_belong_to() {
        let held = Held::many(Bounds::new(0.0, 0.0, 100.0, 50.0), true);
        assert_eq!(held.at(pt(107.0, 57.0), 1.0, SIZE), Some(Handle::Se));
        assert_eq!(held.at(pt(50.0, -22.0), 1.0, SIZE), Some(Handle::Turn));
        assert_eq!(held.at(pt(50.0, -4.0), 1.0, SIZE), Some(Handle::N));
        assert_eq!(held.at(pt(50.0, 25.0), 1.0, SIZE), None);
        // They are as large at every zoom.
        assert_eq!(held.at(pt(101.5, 51.5), 4.0, SIZE), Some(Handle::Se));
        assert_eq!(held.at(pt(107.0, 57.0), 4.0, SIZE), None);
    }

    #[test]
    fn the_pointer_turns_with_an_element() {
        let mut one = Element::new(Kind::Rectangle, pt(0.0, 0.0));
        assert_eq!(Handle::N.cursor(Some(&one)), Cursor::ResizeNs);
        one.angle = std::f64::consts::FRAC_PI_2;
        assert_eq!(Handle::N.cursor(Some(&one)), Cursor::ResizeEw);
        assert_eq!(Handle::Se.cursor(Some(&one)), Cursor::ResizeNesw);
    }
}
