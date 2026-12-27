//! What stands on a map: cards and texts with their places, and the relations between them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use huangnotes_base::types::{EdgeKind, GraphEdge, GraphNode};

use super::cards::{Setting, Typesetter, label};
use super::editing::Editing;
use super::plan::Text;
use crate::board::known::Known;
use crate::board::labels::{Tag, place_tags};
use crate::board::links::{Connection, connections};
use crate::board::names::{board_icon, name};
use crate::board::routes::{Route, fan, in_box};
use crate::board::space::{Point, Rect};

/// Room between lines that connect the same two cards, enough for a label.
const SPACING: f64 = 28.0;
/// Half the width in which a line can be hit. As thin as it is drawn, that would be hard.
const REACH: f64 = 8.0;

pub struct Card {
    pub id: String,
    /// Missing until the library has answered, and for good when it was deleted.
    pub note: Option<GraphNode>,
    pub gone: bool,
    pub name: String,
    pub icon: Option<String>,
    pub cover: Option<String>,
    pub set: Rc<Setting>,
    /// Its name and relations, for those who can't see the lines.
    pub label: String,
    pub rect: Rect,
}

pub struct Words {
    pub id: String,
    pub text: String,
    pub set: Rc<Setting>,
    pub rect: Rect,
    /// Somebody is writing it.
    pub open: bool,
}

/// All of it, from the lowest to the uppermost.
pub struct Items {
    pub cards: Vec<Card>,
    pub texts: Vec<Words>,
    /// Those between two cards of the map.
    pub relations: Vec<GraphEdge>,
}

/// A relation as it is drawn.
pub struct Line<'a> {
    pub edge: &'a GraphEdge,
    pub route: Route,
    pub label: Rect,
}

/// The way from one card to another.
pub fn between(from: Rect, to: Rect, aside: f64) -> Option<Route> {
    Route::curve(from.middle(), to.middle(), aside).trimmed(in_box(from, 2.0), in_box(to, 5.0))
}

/// The way to a point where there is no card yet.
pub fn towards(from: Rect, to: Point) -> Option<Route> {
    Route::curve(from.middle(), to, 0.0).trimmed(in_box(from, 2.0), |_| false)
}

impl Items {
    pub fn new(map: &Editing, known: &Known, typesetter: &Typesetter) -> Self {
        let shown = |edge: &&GraphEdge| {
            edge.kind == EdgeKind::Relation && edge.id.as_ref().is_some_and(|id| !map.is_replaced(id))
        };
        let relations: Vec<GraphEdge> = known.edges.iter().filter(shown).cloned().collect();
        let related = connections(known.notes.values(), &relations);
        let card = |id: &str, at: Point| {
            let note = known.notes.get(id);
            let gone = known.ready && note.is_none();
            let name = note.map_or(if gone { "Deleted note" } else { "" }, name).to_owned();
            let icon = note.and_then(board_icon).map(str::to_owned);
            let cover = note.and_then(|note| note.cover.clone());
            let set = typesetter.card(&name, icon.is_some(), cover.is_some());
            let said = related.get(id).into_iter().flatten().map(Connection::sentence);
            let label = [name.clone()].into_iter().chain(said).collect::<Vec<_>>().join(". ");
            let rect = Rect::around_middle(at, set.size);
            Card { id: id.to_owned(), note: note.cloned(), gone, name, icon, cover, set, label, rect }
        };
        let writing = map.writing.as_ref();
        let texts = map.plan.texts.iter().map(|text| writing.filter(|open| open.id == text.id).unwrap_or(text));
        // One that is new isn't in the plan yet.
        let fresh = writing.filter(|open| !map.plan.texts.iter().any(|text| text.id == open.id));
        let text = |text: &Text| {
            let open = writing.is_some_and(|writing| writing.id == text.id);
            let set = if open { typesetter.open_text(&text.text) } else { typesetter.text(&text.text) };
            Words { id: text.id.clone(), text: text.text.clone(), rect: Rect::at(text.at, set.size), set, open }
        };
        Self {
            cards: map.plan.places.iter().map(|place| card(&place.note, place.at)).collect(),
            texts: texts.chain(fresh).map(text).collect(),
            relations,
        }
    }

    /// Everything that has a place.
    pub fn all(&self) -> impl DoubleEndedIterator<Item = (&str, Rect)> {
        let cards = self.cards.iter().map(|card| (&card.id[..], card.rect));
        cards.chain(self.texts.iter().map(|text| (&text.id[..], text.rect)))
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.texts.is_empty()
    }

    /// The box around those with these ids.
    pub fn around(&self, ids: &HashSet<String>) -> Option<Rect> {
        Rect::around(self.all().filter(|(id, _)| ids.contains(*id)).map(|(_, rect)| rect))
    }

    pub fn bounds(&self) -> Option<Rect> {
        Rect::around(self.all().map(|(_, rect)| rect))
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.id == id)
    }

    pub fn name(&self, id: &str) -> &str {
        self.card(id).map_or("", |card| &card.name)
    }

    pub fn relation(&self, id: &str) -> Option<&GraphEdge> {
        self.relations.iter().find(|edge| edge.id.as_deref() == Some(id))
    }

    /// The relations, with the cards where `now` tells that they are.
    pub fn lines(&self, now: impl Fn(&str, Rect) -> Rect) -> Vec<Line<'_>> {
        let boxes: HashMap<&str, Rect> =
            self.cards.iter().map(|card| (&card.id[..], now(&card.id, card.rect))).collect();
        let there = |edge: &&GraphEdge| boxes.contains_key(&edge.from[..]) && boxes.contains_key(&edge.to[..]);
        let edges: Vec<&GraphEdge> = self.relations.iter().filter(there).collect();
        let ends: Vec<(&str, &str)> = edges.iter().map(|edge| (&edge.from[..], &edge.to[..])).collect();
        let (mut drawn, mut tags) = (Vec::new(), Vec::new());
        for (edge, step) in edges.into_iter().zip(fan(&ends)) {
            if let Some(route) = between(boxes[&edge.from[..]], boxes[&edge.to[..]], step * SPACING) {
                tags.push(Tag { route, t: route.label_at(step, SPACING, 24.0), size: label(&edge.label) });
                drawn.push((edge, route));
            }
        }
        let labels = place_tags(&tags, self.cards.iter().map(|card| boxes[&card.id[..]]));
        let line = |(((edge, route), tag), at): (((_, _), &Tag), _)| Line {
            edge,
            route,
            label: Rect::around_middle(at, tag.size),
        };
        drawn.into_iter().zip(&tags).zip(labels).map(line).collect()
    }
}

impl Line<'_> {
    pub fn id(&self) -> &str {
        self.edge.id.as_deref().unwrap_or_default()
    }

    /// Whether a point is on the line or its words.
    pub fn holds(&self, p: Point) -> bool {
        self.label.holds(p, 0.0) || self.route.far(p) <= REACH
    }
}
