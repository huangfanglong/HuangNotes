//! The connections of each note in a graph, in words.

use std::collections::HashMap;

use huangnotes_base::types::{EdgeKind, GraphEdge, GraphNode};

use super::names::name;

#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub key: String,
    pub kind: EdgeKind,
    pub label: String,
    /// It starts at this note. For the tree: this note holds the other.
    pub outgoing: bool,
    pub other: GraphNode,
}

/// What every note is connected to, by its id, relations first.
pub fn connections<'a>(
    nodes: impl IntoIterator<Item = &'a GraphNode>,
    edges: &[GraphEdge],
) -> HashMap<String, Vec<Connection>> {
    let nodes: HashMap<&str, &GraphNode> = nodes.into_iter().map(|node| (&node.id[..], node)).collect();
    let mut out: HashMap<String, Vec<Connection>> = nodes.keys().map(|id| ((*id).to_owned(), Vec::new())).collect();
    let mut sorted: Vec<&GraphEdge> = edges.iter().collect();
    sorted.sort_by_key(|edge| match edge.kind {
        EdgeKind::Relation => 0,
        EdgeKind::Link => 1,
        EdgeKind::Inside => 2,
    });
    for edge in sorted {
        let (Some(start), Some(end)) = (nodes.get(&edge.from[..]), nodes.get(&edge.to[..])) else { continue };
        let key = edge.id.clone().unwrap_or_else(|| format!("{:?} {} {}", edge.kind, edge.from, edge.to));
        let mut add = |at: &str, other: &GraphNode, outgoing: bool| {
            let one = Connection {
                key: key.clone(),
                kind: edge.kind,
                label: edge.label.clone(),
                outgoing,
                other: other.clone(),
            };
            out.entry(at.to_owned()).or_default().push(one);
        };
        add(&edge.from, end, true);
        add(&edge.to, start, false);
    }
    out
}

impl Connection {
    /// The words before and after the other note's name, as in the links panel:
    /// `travels with Tuấn`, `Tuấn owes money to`.
    pub fn wording(&self) -> (Option<&str>, Option<&str>) {
        let or = |label: &'static str| if self.label.is_empty() { label } else { &self.label };
        match (self.kind, self.outgoing) {
            (EdgeKind::Link, true) => (Some("links to"), None),
            (EdgeKind::Link, false) => (Some("linked from"), None),
            (EdgeKind::Inside, true) => (Some("holds"), None),
            (EdgeKind::Inside, false) => (Some("inside"), None),
            (EdgeKind::Relation, true) => (Some(or("related to")), None),
            (EdgeKind::Relation, false) => (None, Some(or("is related to this"))),
        }
    }

    pub fn sentence(&self) -> String {
        let (before, after) = self.wording();
        [before, Some(name(&self.other)), after].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::types::Kind;
    use std::collections::HashSet;

    fn node(id: &str) -> GraphNode {
        GraphNode { id: id.into(), title: id.into(), ..GraphNode::default() }
    }

    fn edge(kind: EdgeKind, from: &str, to: &str, label: &str) -> GraphEdge {
        let id = (kind == EdgeKind::Relation).then(|| format!("{from}{to}{label}"));
        GraphEdge { id, from: from.into(), to: to.into(), kind, label: label.into() }
    }

    fn seen() -> HashMap<String, Vec<Connection>> {
        let book = GraphNode { kind: Kind::Book, ..node("Book") };
        let locked = GraphNode { title: String::new(), locked: true, ..node("x") };
        let edges = [
            edge(EdgeKind::Inside, "Book", "Mai", ""),
            edge(EdgeKind::Link, "Jo", "Mai", ""),
            edge(EdgeKind::Relation, "Mai", "Jo", "sister of"),
            edge(EdgeKind::Relation, "Mai", "x", ""),
            edge(EdgeKind::Link, "Mai", "gone", ""),
        ];
        connections(&[node("Mai"), node("Jo"), book, locked], &edges)
    }

    #[test]
    fn connections_are_read_from_both_ends_relations_first() {
        let seen = seen();
        let said = |id: &str| seen[id].iter().map(Connection::sentence).collect::<Vec<_>>();
        assert_eq!(said("Mai"), ["sister of Jo", "related to Protected note", "linked from Jo", "inside Book"]);
        assert_eq!(said("Jo"), ["Mai sister of", "links to Mai"]);
        assert_eq!(said("Book"), ["holds Mai"]);
    }

    #[test]
    fn every_connection_of_a_note_has_its_own_key() {
        for list in seen().values() {
            assert_eq!(list.iter().map(|one| &one.key).collect::<HashSet<_>>().len(), list.len());
        }
    }
}
