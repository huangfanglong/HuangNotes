//! Titles, icons and relations of the notes a map refers to, kept up to date.

use std::collections::HashMap;

use huangnotes_base::types::{Changes, Graph, GraphEdge, GraphNode};
use huangnotes_base::{Id, Window, api, tasks, with};
use serde_json::json;

use super::part::{Board, settle};

#[derive(Default)]
pub struct Known {
    pub notes: HashMap<String, GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// The first answer is in, so a note that is missing really is.
    pub ready: bool,
    /// Rises with every answer.
    pub version: u64,
    /// The notes to follow, and whether nobody has asked for them yet.
    ids: Vec<String>,
    unasked: bool,
    turn: u64,
}

impl Known {
    /// Follows these notes from now on.
    pub fn follow(&mut self, ids: Vec<String>) {
        if ids != self.ids {
            self.ids = ids;
            self.unasked = true;
        }
    }

    /// Asks once more with the next change, as when the board comes back on screen.
    pub fn again(&mut self) {
        self.unasked = true;
    }

    /// Whether these changes may have to do with what is known.
    pub fn concerns(&self, changes: &Changes) -> bool {
        changes.everything || changes.notes.iter().any(|id| self.ids.contains(id))
    }
}

/// Asks the library about the notes of a board once more.
pub async fn refresh<T: Board>(id: Id<T>) {
    let begin = move |w: &mut Window| {
        let known = &mut w.get_mut(id)?.base().known;
        known.turn += 1;
        known.unasked = false;
        Some((known.turn, known.ids.clone()))
    };
    let Some((turn, ids)) = with(move |w, _| begin(w)).await else { return };
    let answer = match ids.is_empty() {
        true => Ok(Graph::default()),
        false => api::call::<Graph>("graph.of", json!({ "notes": ids })).await,
    };
    with(move |w, tx| {
        // Only the last question counts. When it fails, what is shown stays.
        let (Some(part), Ok(graph)) = (w.get_mut(id), answer) else { return };
        let known = &mut part.base().known;
        if known.turn == turn {
            known.notes = graph.nodes.into_iter().map(|note| (note.id.clone(), note)).collect();
            known.edges = graph.edges;
            known.ready = true;
            known.version += 1;
            settle(id, w, tx.clock());
        }
    })
    .await;
}

/// Asks about notes that have joined the board since.
pub fn ask<T: Board>(id: Id<T>, w: &mut Window) {
    if w.get_mut(id).is_some_and(|part| std::mem::take(&mut part.base().known.unasked)) {
        tasks::spawn(refresh(id));
    }
}
