//! Finds room for names and labels, so that they don't cover each other.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

use super::routes::Route;
use super::space::{Point, Rect, Size};

const CELL: f64 = 72.0;

/// Boxes that are taken, sorted into squares so that few have to be compared.
#[derive(Default)]
pub struct Room {
    cells: HashMap<(i64, i64), Vec<(usize, Rect)>>,
    count: usize,
}

fn cells(one: Rect) -> impl Iterator<Item = (i64, i64)> {
    let cell = |n: f64| (n / CELL).floor() as i64;
    let (top, bottom) = (cell(one.y), cell(one.bottom()));
    (cell(one.x)..=cell(one.right())).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
}

impl Room {
    /// Returns a number that stands for the box.
    pub fn take(&mut self, one: Rect) -> usize {
        self.count += 1;
        for cell in cells(one) {
            self.cells.entry(cell).or_default().push((self.count, one));
        }
        self.count
    }

    /// Whether nothing is there, but for the box with the number `own`.
    pub fn free(&self, one: Rect, own: Option<usize>) -> bool {
        let taken = |cell| self.cells.get(&cell).into_iter().flatten();
        !cells(one).flat_map(taken).any(|(number, other)| Some(*number) != own && other.touches(one, 0.0))
    }

    /// The room that lines take up, which names should keep off when they can.
    pub fn of_routes(routes: impl IntoIterator<Item = Route>) -> Self {
        let mut room = Self::default();
        for route in routes {
            let steps = (route.length() / 12.0).ceil() as u32;
            for step in 0..=steps {
                let Point { x, y } = route.at(f64::from(step) / f64::from(steps.max(1)));
                room.take(Rect::new(x - 1.0, y - 1.0, 2.0, 2.0));
            }
        }
        room
    }
}

/// What is on a graph already, by how much it matters to stay off it.
#[derive(Default)]
pub struct Taken {
    pub texts: Room,
    pub dots: Room,
    pub lines: Room,
}

#[derive(Clone, Copy)]
pub struct Name {
    pub size: Size,
    /// The box of the dot it belongs to, and its number in the room of the dots.
    pub dot: Rect,
    pub number: usize,
    /// May cover dots, as the name of a note that many hang on.
    pub bold: bool,
    /// Shown even where there is no room.
    pub must: bool,
}

/// Places names around their dots, the first ones first. Those without room get none.
pub fn place_names(names: &[Name], taken: &mut Taken) -> Vec<Option<Rect>> {
    let place = |name: &Name| {
        let Name { size: Size { width, height }, dot, .. } = *name;
        let middle = dot.middle();
        let all = [
            Point::new(middle.x - width / 2.0, dot.bottom() + 2.0),
            Point::new(middle.x - width / 2.0, dot.y - 2.0 - height),
            Point::new(dot.right() + 5.0, middle.y - height / 2.0),
            Point::new(dot.x - 5.0 - width, middle.y - height / 2.0),
        ]
        .map(|at| Rect::at(at, name.size));
        let legible: Vec<Rect> = all.into_iter().filter(|one| taken.texts.free(*one, None)).collect();
        let free: Vec<Rect> = legible.iter().copied().filter(|one| taken.dots.free(*one, Some(name.number))).collect();
        let spot = free
            .iter()
            .find(|one| taken.lines.free(**one, None))
            .or(free.first())
            .or(if name.bold || name.must { legible.first() } else { None })
            .or(if name.must { all.first() } else { None })
            .copied()?;
        taken.texts.take(spot);
        Some(spot)
    };
    names.iter().map(place).collect()
}

/// The small boxes that a slanted label covers.
fn slanted(at: Slanted, Size { width, height }: Size) -> Vec<Rect> {
    let parts = (width / height).ceil().max(1.0);
    let part = |i: u32| {
        let along = ((f64::from(i) + 0.5) / parts - 0.5) * width;
        let middle = Point::new(at.at.x + along * at.angle.cos(), at.at.y + along * at.angle.sin());
        Rect::around_middle(middle, Size::new(height, height))
    };
    (0..parts as u32).map(part).collect()
}

/// The middle of a label along its line, and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slanted {
    pub at: Point,
    pub angle: f64,
}

/// Where a label goes along its line: in the middle, or near it where that is taken.
pub fn place_on(route: Route, size: Size, taken: &mut Taken, must: bool) -> Option<Slanted> {
    let spot = |t: f64| {
        let angle = route.angle(t);
        // Never upside down.
        let angle = if angle.abs() > FRAC_PI_2 { angle - PI * angle.signum() } else { angle };
        Slanted { at: route.at(t), angle }
    };
    if route.length() > size.width + 8.0 {
        for at in [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74].map(spot) {
            let parts = slanted(at, size);
            if parts.iter().all(|part| taken.texts.free(*part, None) && taken.dots.free(*part, None)) {
                for part in parts {
                    taken.texts.take(part);
                }
                return Some(at);
            }
        }
    }
    must.then(|| spot(0.5))
}

/// A level label whose middle should be at `t` along a line.
#[derive(Clone, Copy)]
pub struct Tag {
    pub route: Route,
    pub t: f64,
    pub size: Size,
}

/// Places level labels on their lines, moved along until they are clear of each other.
pub fn place_tags(tags: &[Tag], taken: impl IntoIterator<Item = Rect>) -> Vec<Point> {
    let mut room = Room::default();
    for one in taken {
        room.take(one);
    }
    let place = |tag: &Tag| {
        // By turns to one side and the other, further away each time.
        let tries = (0..13).map(|i: i32| {
            let away = f64::from((i + 1) / 2) * if i % 2 == 1 { 0.06 } else { -0.06 };
            tag.route.at((tag.t + away).clamp(0.08, 0.92))
        });
        let covers = |at: Point| Rect::around_middle(at, tag.size);
        let best = tries.into_iter().find(|at| room.free(covers(*at), None)).unwrap_or_else(|| tag.route.at(tag.t));
        room.take(covers(best));
        best
    };
    tags.iter().map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn dot(x: f64, y: f64) -> Rect {
        Rect::new(x - 8.0, y - 8.0, 16.0, 16.0)
    }

    /// Places names of 60 by 16 at dots with these middles.
    fn place_with(on: &mut Taken, dots: &[(f64, f64)], more: impl Fn(usize, &mut Name)) -> Vec<Option<Rect>> {
        let mut names = Vec::new();
        for (at, &(x, y)) in dots.iter().enumerate() {
            let (dot, size) = (dot(x, y), Size::new(60.0, 16.0));
            let mut name = Name { size, dot, number: on.dots.take(dot), bold: false, must: false };
            more(at, &mut name);
            names.push(name);
        }
        place_names(&names, on)
    }

    fn place(dots: &[(f64, f64)]) -> Vec<Option<Rect>> {
        place_with(&mut Taken::default(), dots, |_, _| {})
    }

    fn grid(count: usize, across: usize, dx: f64, dy: f64) -> Vec<(f64, f64)> {
        (0..count).map(|i| ((i % across) as f64 * dx, (i / across) as f64 * dy)).collect()
    }

    #[test]
    fn a_name_goes_below_its_dot() {
        assert_eq!(place(&[(0.0, 0.0)]), [Some(Rect::new(-30.0, 10.0, 60.0, 16.0))]);
    }

    #[test]
    fn two_names_never_meet() {
        let placed: Vec<Rect> = place(&grid(80, 9, 40.0, 34.0)).into_iter().flatten().collect();
        assert!(placed.len() > 5 && placed.len() < 80);
        for (at, a) in placed.iter().enumerate() {
            assert!(placed[at + 1..].iter().all(|b| !a.touches(*b, 0.0)));
        }
    }

    #[test]
    fn the_first_ones_are_served_first_and_others_look_for_another_side() {
        let placed = place(&[(0.0, 0.0), (30.0, 0.0)]);
        assert_eq!(placed[0].unwrap().y, 10.0);
        assert!(placed[1].unwrap().y < 0.0);
    }

    #[test]
    fn a_name_that_must_be_seen_shows_even_without_room() {
        let crowd = grid(25, 5, 18.0, 18.0);
        assert_eq!(place(&crowd)[12], None);
        assert!(place_with(&mut Taken::default(), &crowd, |at, name| name.must = at == 12)[12].is_some());
    }

    #[test]
    fn names_keep_clear_of_what_was_there_before() {
        let mut on = Taken::default();
        on.texts.take(Rect::new(-10.0, 14.0, 20.0, 20.0));
        assert!(place_with(&mut on, &[(0.0, 0.0)], |_, _| {})[0].unwrap().y < 0.0);
    }

    #[test]
    fn names_keep_off_lines_when_they_can() {
        let below =
            || Taken { lines: Room::of_routes([Route::curve(p(0.0, 10.0), p(0.0, 90.0), 0.0)]), ..Taken::default() };
        let beside = |dots: &[(f64, f64)]| place_with(&mut below(), dots, |_, _| {})[0].unwrap().y;
        assert!(beside(&[(0.0, 0.0)]) < 0.0);
        // With dots on the other sides it is better on the line than missing.
        assert_eq!(beside(&[(0.0, 0.0), (0.0, -30.0), (40.0, 0.0), (-40.0, 0.0)]), 10.0);
    }

    #[test]
    fn the_name_of_a_hub_may_cover_dots_but_no_other_name() {
        let mut crowd = grid(25, 5, 18.0, 18.0);
        assert_eq!(place(&crowd)[12], None);
        let hub = crowd.remove(12);
        crowd.insert(0, hub);
        let placed = place_with(&mut Taken::default(), &crowd, |at, name| name.bold = at == 0);
        let own = placed[0].unwrap();
        assert!(placed[1..].iter().flatten().all(|other| !other.touches(own, 0.0)));
    }

    #[test]
    fn more_names_show_when_there_is_more_room_between_the_dots() {
        let shown = |k: f64| place(&grid(49, 7, 30.0 * k, 30.0 * k)).iter().flatten().count();
        assert!(shown(2.5) > shown(1.0));
        assert_eq!(shown(2.5), 49);
    }

    #[test]
    fn a_slanted_label_covers_boxes_along_its_line() {
        let parts = slanted(Slanted { at: p(0.0, 0.0), angle: FRAC_PI_2 }, Size::new(60.0, 12.0));
        assert_eq!(parts.len(), 5);
        let all = Rect::around(parts).unwrap();
        assert!((all.y + 30.0).abs() < 0.01 && (all.bottom() - 30.0).abs() < 0.01);
        assert!((all.x + 6.0).abs() < 0.01 && (all.width - 12.0).abs() < 0.01);
    }

    #[test]
    fn a_label_goes_to_the_middle_of_its_line_or_near_it_or_is_left_out() {
        let (line, size) = (Route::curve(p(0.0, 0.0), p(200.0, 0.0), 0.0), Size::new(60.0, 14.0));
        let mut on = Taken::default();
        assert_eq!(place_on(line, size, &mut on, false), Some(Slanted { at: p(100.0, 0.0), angle: 0.0 }));
        on.dots.take(Rect::new(40.0, -10.0, 120.0, 20.0));
        assert_eq!(place_on(line, size, &mut on, false), None);
        assert!(place_on(line, size, &mut on, true).is_some());
        let short = Route::curve(p(0.0, 50.0), p(40.0, 50.0), 0.0);
        assert_eq!(place_on(short, size, &mut on, false), None);
    }

    #[test]
    fn a_label_is_never_upside_down() {
        let line = Route::curve(p(200.0, 0.0), p(0.0, 40.0), 0.0);
        let at = place_on(line, Size::new(60.0, 14.0), &mut Taken::default(), false).unwrap();
        assert!(at.angle.abs() < FRAC_PI_2);
    }

    #[test]
    fn labels_move_along_their_lines_until_none_covers_another() {
        let size = Size::new(90.0, 20.0);
        // Three steep lines next to each other, as between two cards.
        let tags = [-26.0, 0.0, 26.0].map(|aside| Tag {
            route: Route::curve(p(0.0, 0.0), p(20.0, 160.0), aside),
            t: 0.5,
            size,
        });
        let placed: Vec<Rect> = place_tags(&tags, []).into_iter().map(|at| Rect::around_middle(at, size)).collect();
        for (at, a) in placed.iter().enumerate() {
            assert!(placed[at + 1..].iter().all(|b| !a.touches(*b, 0.0)));
        }
    }

    #[test]
    fn labels_keep_off_cards_and_stay_in_the_middle_when_nothing_is_free() {
        let route = Route::curve(p(0.0, 0.0), p(300.0, 0.0), 0.0);
        let tag = Tag { route, t: 0.5, size: Size::new(40.0, 20.0) };
        assert_ne!(place_tags(&[tag], [Rect::new(130.0, -20.0, 40.0, 40.0)])[0].x, 150.0);
        assert_eq!(place_tags(&[tag], [Rect::new(-50.0, -50.0, 400.0, 100.0)]), [p(150.0, 0.0)]);
    }

    #[test]
    fn room_sees_what_crosses_its_squares() {
        let mut room = Room::default();
        let wide = room.take(Rect::new(-200.0, 0.0, 400.0, 10.0));
        assert!(!room.free(Rect::new(150.0, 5.0, 10.0, 10.0), None));
        assert!(room.free(Rect::new(150.0, 12.0, 10.0, 10.0), None));
        assert!(room.free(Rect::new(0.0, 0.0, 5.0, 5.0), Some(wide)));
    }
}
