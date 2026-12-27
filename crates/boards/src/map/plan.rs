//! A relation map as it is stored: where notes and free texts stand.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::board::space::{Point, Rect, Size, round};

type Fields = Map<String, Value>;

/// A note on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub note: String,
    /// The middle of its card, which may grow.
    pub at: Point,
    /// Fields that this version doesn't know.
    more: Fields,
}

/// Free text.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub id: String,
    pub text: String,
    /// Its upper left corner.
    pub at: Point,
    more: Fields,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub places: Vec<Place>,
    pub texts: Vec<Text>,
}

fn without_fields(from: &Fields, names: &[&str]) -> Fields {
    let mut more = from.clone();
    names.iter().for_each(|name| drop(more.remove(*name)));
    more
}

/// Whole numbers without a dot, as they always were.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }
}

fn with_place(more: &Fields, at: Point) -> Fields {
    let mut out = more.clone();
    out.insert("x".into(), number(at.x));
    out.insert("y".into(), number(at.y));
    out
}

impl Place {
    pub fn new(note: String, at: Point) -> Self {
        Self { note, at, more: Fields::new() }
    }
}

impl Text {
    pub fn new(id: String, at: Point) -> Self {
        Self { id, text: String::new(), at, more: Fields::new() }
    }
}

impl Plan {
    /// Reads stored content. What this version doesn't know stays with its item.
    pub fn read(content: &Value) -> Self {
        // Relations belong to notes, so a note can only be here once.
        fn items<T>(content: &Value, list: &str, key: &str, read: impl Fn(String, Point, &Fields) -> T) -> Vec<T> {
            let mut seen = HashSet::new();
            let all = content.get(list).and_then(Value::as_array).into_iter().flatten();
            all.filter_map(|one| {
                let fields = one.as_object()?;
                let key = fields.get(key)?.as_str().filter(|key| !key.is_empty())?;
                let number = |name: &str| fields.get(name).and_then(Value::as_f64).unwrap_or_default();
                let at = Point::new(number("x"), number("y"));
                seen.insert(key.to_owned()).then(|| read(key.to_owned(), at, fields))
            })
            .collect()
        }
        Self {
            places: items(content, "places", "note", |note, at, fields| Place {
                note,
                at,
                more: without_fields(fields, &["note", "x", "y"]),
            }),
            texts: items(content, "texts", "id", |id, at, fields| Text {
                id,
                text: fields.get("text").and_then(Value::as_str).unwrap_or_default().into(),
                at,
                more: without_fields(fields, &["id", "x", "y", "text"]),
            }),
        }
    }

    /// `before` is what was stored, for whatever else is in there.
    pub fn write(&self, before: &Value) -> Value {
        let place = |one: &Place| {
            let mut out = with_place(&one.more, one.at);
            out.insert("note".into(), json!(one.note));
            Value::Object(out)
        };
        let text = |one: &Text| {
            let mut out = with_place(&one.more, one.at);
            out.insert("id".into(), json!(one.id));
            out.insert("text".into(), json!(one.text));
            Value::Object(out)
        };
        let mut out = before.as_object().cloned().unwrap_or_default();
        out.insert("type".into(), json!("map"));
        out.insert("places".into(), self.places.iter().map(place).collect());
        out.insert("texts".into(), self.texts.iter().map(text).collect());
        out.insert("notes".into(), self.places.iter().map(|one| json!(one.note)).collect());
        Value::Object(out)
    }

    /// Moves the items with these ids, to whole numbers.
    pub fn shifted(&self, ids: &HashSet<String>, by: Point) -> Self {
        let mut next = self.clone();
        let to = |at: Point| Point::new(round(at.x + by.x), round(at.y + by.y));
        next.places.iter_mut().filter(|one| ids.contains(&one.note)).for_each(|one| one.at = to(one.at));
        next.texts.iter_mut().filter(|one| ids.contains(&one.id)).for_each(|one| one.at = to(one.at));
        next
    }

    pub fn without(&self, ids: &HashSet<String>) -> Self {
        let mut next = self.clone();
        next.places.retain(|one| !ids.contains(&one.note));
        next.texts.retain(|one| !ids.contains(&one.id));
        next
    }

    pub fn has(&self, note: &str) -> bool {
        self.places.iter().any(|place| place.note == note)
    }
}

/// Free places for new cards, the nearest to `at` first.
pub fn free_spots(count: usize, at: Point, size: Size, taken: &[Rect]) -> Vec<Point> {
    let mut out = Vec::new();
    let (across, down) = (size.width + 32.0, size.height + 40.0);
    let mut ring = 0_i32;
    while out.len() < count {
        let around = (-ring..=ring).flat_map(|x| (-ring..=ring).map(move |y| (x, y)));
        let mut cells: Vec<Point> = around
            .filter(|(x, y)| x.abs().max(y.abs()) == ring)
            .map(|(x, y)| Point::new(f64::from(x) * across, f64::from(y) * down))
            .collect();
        let far = |by: &Point| by.x.hypot(by.y);
        cells.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)));
        for p in cells.into_iter().map(|by| at.plus(by)) {
            let own = Rect::around_middle(p, size);
            if out.len() < count && !taken.iter().any(|other| other.touches(own, 12.0)) {
                out.push(Point::new(round(p.x), round(p.y)));
            }
        }
        ring += 1;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// A line at this x runs down, one at this y runs across.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub axis: Axis,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

/// Its beginning, its middle and its end.
fn edges(one: Rect, axis: Axis) -> [f64; 3] {
    let (start, length) = if axis == Axis::X { (one.x, one.width) } else { (one.y, one.height) };
    [start, start + length / 2.0, start + length]
}

/// Lines a moved box up with others when it almost is: edges with the same edges,
/// middles with middles. Returns how far it has to go for that.
pub fn snap(own: Rect, others: &[Rect], reach: f64) -> (Point, Vec<Guide>) {
    let mut found = Vec::new();
    let mut nearest = |axis: Axis| {
        let (mut least, mut by) = (reach, 0.0);
        for other in others {
            for (edge, own) in edges(*other, axis).into_iter().zip(edges(own, axis)) {
                let gap = edge - own;
                if gap.abs() < least {
                    (least, by) = (gap.abs(), gap);
                }
            }
        }
        if least < reach {
            found.extend([0, 1, 2].map(|edge| (axis, edge)));
        }
        by
    };
    let by = Point::new(nearest(Axis::X), nearest(Axis::Y));
    let moved = own.shifted(by);
    let guide = |(axis, edge): (Axis, usize)| {
        let at = edges(moved, axis)[edge];
        let mut level = others.iter().copied().filter(|other| (edges(*other, axis)[edge] - at).abs() < 0.5).peekable();
        level.peek()?;
        let span = Rect::around(level.chain([moved]))?;
        let (from, to) = if axis == Axis::X { (span.y, span.bottom()) } else { (span.x, span.right()) };
        Some(Guide { axis, at, from, to })
    };
    (by, found.into_iter().filter_map(guide).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(all: &[&str]) -> HashSet<String> {
        all.iter().map(|id| (*id).to_owned()).collect()
    }

    fn plan() -> Plan {
        Plan::read(&json!({
            "places": [{ "note": "a", "x": 0, "y": 0 }, { "note": "b", "x": 10, "y": 10 }],
            "texts": [{ "id": "t", "x": 5, "y": 5, "text": "x" }],
        }))
    }

    #[test]
    fn a_new_map_is_empty() {
        assert_eq!(Plan::read(&json!({})), Plan::default());
        let empty = json!({ "type": "map", "places": [], "texts": [], "notes": [] });
        assert_eq!(Plan::default().write(&json!({})), empty);
    }

    #[test]
    fn damaged_content_is_survived() {
        let plan = Plan::read(&json!({
            "places": [null, { "note": "a", "x": "far", "y": 2 }, { "note": "a", "x": 9, "y": 9 }, { "x": 1 }],
            "texts": [{ "id": "t", "x": 1, "y": 2, "text": 5 }, "x"],
        }));
        let text = Text::new("t".into(), Point::new(1.0, 2.0));
        assert_eq!(plan, Plan { places: vec![Place::new("a".into(), Point::new(0.0, 2.0))], texts: vec![text] });
        assert!(Plan::read(&json!({ "places": "none" })).places.is_empty());
    }

    #[test]
    fn what_is_not_known_is_kept_and_the_notes_are_listed() {
        let content = json!({ "type": "map", "later": true,
            "places": [{ "note": "a", "x": 1, "y": 2.5, "pinned": true }],
            "texts": [{ "id": "t", "x": 3, "y": 4, "text": "Harbour" }], "notes": [] });
        let mut wanted = content.clone();
        wanted["notes"] = json!(["a"]);
        assert_eq!(Plan::read(&content).write(&content), wanted);
    }

    #[test]
    fn what_is_selected_moves_to_whole_numbers() {
        let plan = plan().shifted(&ids(&["a", "t"]), Point::new(2.4, -1.2));
        assert_eq!(
            plan.places.iter().map(|one| one.at).collect::<Vec<_>>(),
            [Point::new(2.0, -1.0), Point::new(10.0, 10.0)]
        );
        assert_eq!(plan.texts[0].at, Point::new(7.0, 4.0));
    }

    #[test]
    fn items_are_taken_off() {
        let plan = plan().without(&ids(&["a", "t"]));
        assert_eq!((plan.places.len(), &plan.places[0].note[..], plan.texts.len()), (1, "b", 0));
    }

    const SIZE: Size = Size::new(100.0, 40.0);

    #[test]
    fn the_first_free_spot_is_where_it_was_asked_for() {
        assert_eq!(free_spots(1, Point::new(7.0, 8.0), SIZE, &[]), [Point::new(7.0, 8.0)]);
    }

    #[test]
    fn there_is_room_around_what_is_there() {
        let mut all = vec![Rect::new(-50.0, -20.0, 100.0, 40.0)];
        let spots = free_spots(12, Point::default(), SIZE, &all);
        assert_eq!(spots.len(), 12);
        all.extend(spots.into_iter().map(|at| Rect::around_middle(at, SIZE)));
        for (at, one) in all.iter().enumerate() {
            assert!(all[at + 1..].iter().all(|other| !one.touches(*other, 0.0)));
        }
    }

    const OTHER: Rect = Rect::new(200.0, 100.0, 100.0, 40.0);

    #[test]
    fn middles_line_up_and_show_where() {
        let (by, guides) = snap(Rect::new(203.0, 300.0, 100.0, 40.0), &[OTHER], 6.0);
        assert_eq!(by, Point::new(-3.0, 0.0));
        assert!(guides.contains(&Guide { axis: Axis::X, at: 250.0, from: 100.0, to: 340.0 }));
        assert!(guides.iter().all(|guide| guide.axis == Axis::X));
    }

    #[test]
    fn edges_of_boxes_of_different_size_line_up() {
        let (by, guides) = snap(Rect::new(196.0, 0.0, 60.0, 20.0), &[OTHER], 6.0);
        assert_eq!((by, guides.len(), guides[0].axis, guides[0].at), (Point::new(4.0, 0.0), 1, Axis::X, 200.0));
        let (by, guides) = snap(Rect::new(0.0, 118.0, 60.0, 20.0), &[OTHER], 6.0);
        assert_eq!(
            (by, guides),
            (Point::new(0.0, 2.0), vec![Guide { axis: Axis::Y, at: 140.0, from: 0.0, to: 300.0 }])
        );
    }

    #[test]
    fn the_nearest_counts_and_what_is_far_away_does_not() {
        let near = Rect::new(205.0, 400.0, 100.0, 40.0);
        assert_eq!(snap(Rect::new(204.0, 0.0, 100.0, 40.0), &[OTHER, near], 6.0).0.x, 1.0);
        assert_eq!(snap(Rect::new(230.0, 0.0, 100.0, 40.0), &[OTHER, near], 6.0), (Point::default(), vec![]));
    }
}
