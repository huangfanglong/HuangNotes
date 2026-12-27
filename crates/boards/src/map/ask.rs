//! The lists a relation map opens: notes to add, a card to relate another to, words for a
//! relation. One is open at a time.

use huangnotes_base::types::GraphEdge;
use huangnotes_base::{Window, api, attempt};
use rune::Tx;
use serde_json::json;

use super::editing::Ends;
use super::{RelationMap, relations};
use crate::board::picker::{self, Anchor, Choice, Finding, Picker, Picks, find_notes};
use crate::board::space::{Point, Rect};

#[derive(Default)]
pub enum Asking {
    #[default]
    Nothing,
    /// Notes to put here, or in the middle of the view.
    Notes(Option<Point>),
    /// A card to relate this one to.
    Card(String),
    /// Words for a relation that is new, or that is there already.
    Words(Ends, Option<GraphEdge>),
}

/// What was typed comes first, then the words used before.
async fn words(text: String) -> api::Result<Vec<Choice>> {
    let used: Vec<String> = api::call("relation.labels", json!({})).await.unwrap_or_default();
    let query = text.to_lowercase();
    let fits = used.into_iter().filter(|label| *label != text && label.to_lowercase().contains(&query));
    let choice = |label: String| Choice {
        id: label.clone(),
        icon: if label == text { "pencil-simple" } else { "tag" }.into(),
        title: if label.is_empty() { "No words".into() } else { label },
        ..Choice::default()
    };
    Ok([text.clone()].into_iter().chain(fits).map(choice).collect())
}

impl RelationMap {
    fn ask(&mut self, asking: Asking, picker: Picker, tx: &mut Tx) {
        if let Some(id) = self.own {
            self.asking = asking;
            picker::open(self, id, picker, tx);
        }
    }

    pub(super) fn ask_notes(&mut self, at: Anchor, to: Option<Point>, tx: &mut Tx) {
        let picker = Picker::new(at, "Add notes to the map", "No note has that title.").stays();
        self.ask(Asking::Notes(to), picker, tx);
    }

    /// Asks for a card at a point of the app's window.
    pub(super) fn ask_card(&mut self, from: String, at: Point, tx: &mut Tx) {
        let picker = Picker::new(Anchor::Below(at, None), "Relate it to", "No card has that title.");
        self.ask(Asking::Card(from), picker, tx);
    }

    /// Asks for the words of a new relation, or of one that is there.
    pub(super) fn ask_words(&mut self, ends: Ends, edge: Option<GraphEdge>, tx: &mut Tx) {
        let items = self.items();
        let lines = items.lines(|id, rect| self.now(id, rect));
        let line = lines.iter().find(|line| edge.as_ref() == Some(line.edge)).map(|line| line.label);
        let cards = [&ends.from, &ends.to].into_iter().filter_map(|id| Some(items.card(id)?.rect));
        let middle = line.or_else(|| Rect::around(cards)).map(Rect::middle);
        let at = self.base.port.outside(middle.unwrap_or(self.base.port.centre()));
        let anchor = Anchor::Below(Point::new(at.x - 165.0, at.y + 14.0), Some(at.y - 14.0));
        let (from, to) = (items.name(&ends.from), items.name(&ends.to));
        let picker = Picker::new(anchor, "For example: sister of, in love with", "")
            .heading(format!("How is {from} related to {to}?"))
            .value(edge.as_ref().map_or("", |edge| &edge.label));
        self.ask(Asking::Words(ends, edge), picker, tx);
    }

    fn relate(&self, label: &str) {
        let (Asking::Words(ends, edge), Some(id)) = (&self.asking, self.own) else { return };
        match edge.clone() {
            Some(edge) => attempt(relations::rename(id, edge, label.to_owned())),
            None => attempt(relations::relate(id, Ends { label: label.to_owned(), ..ends.clone() })),
        }
    }
}

impl Picks for RelationMap {
    fn picker(&mut self) -> &mut Option<Picker> {
        &mut self.picker
    }

    fn find(&self, query: String) -> Finding {
        match &self.asking {
            Asking::Words(..) => Box::pin(words(query)),
            Asking::Card(from) => {
                let (items, query) = (self.items(), query.to_lowercase());
                let fits = items.cards.iter().filter(|card| {
                    card.note.is_some() && card.id != *from && card.name.to_lowercase().contains(&query)
                });
                let choice = |card: &super::items::Card| Choice {
                    id: card.id.clone(),
                    title: card.name.clone(),
                    icon: card.icon.clone().unwrap_or_else(|| "file-text".into()),
                    ..Choice::default()
                };
                let found = fits.map(choice).collect();
                Box::pin(async move { Ok(found) })
            }
            Asking::Notes(_) | Asking::Nothing => {
                let plan = self.map.plan.clone();
                Box::pin(async move {
                    let mut found = find_notes(query).await?;
                    found.iter_mut().for_each(|note| note.taken = plan.has(&note.id));
                    Ok(found)
                })
            }
        }
    }

    fn pick(&mut self, choice: &Choice, _: &mut Window, tx: &mut Tx) {
        match &self.asking {
            Asking::Notes(to) => {
                let at = to.unwrap_or(self.base.port.centre());
                self.add_notes(std::slice::from_ref(&choice.id), at, tx.clock());
            }
            Asking::Card(from) => {
                let ends = Ends { from: from.clone(), to: choice.id.clone(), label: String::new() };
                self.ask_words(ends, None, tx);
            }
            Asking::Words(..) => self.relate(&choice.id),
            Asking::Nothing => {}
        }
    }

    /// Words that were typed count when somebody goes on elsewhere.
    fn leave(&mut self, text: &str, _: &mut Window, _: &mut Tx) {
        if !text.is_empty() {
            self.relate(text);
        }
    }
}
