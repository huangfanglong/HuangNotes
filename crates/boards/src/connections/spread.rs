//! Places notes so that connected ones are near each other, with one held in the middle.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use huangnotes_base::types::{EdgeKind, Graph, GraphEdge, GraphNode};

use crate::board::names::note_icon;
use crate::board::routes::fan;
use crate::board::space::Point;
use crate::forces::{Body, Force, Simulation};

#[derive(Clone, Debug)]
pub struct Dot {
    pub note: GraphNode,
    pub radius: f64,
    pub at: Point,
}

#[derive(Clone, Debug)]
pub struct Line {
    /// Numbers of the dots at its ends.
    pub source: usize,
    pub target: usize,
    pub edge: GraphEdge,
    /// How far it keeps from the straight way, so that lines side by side don't meet.
    pub step: f64,
}

const RING: f64 = 120.0;
/// Room one note takes up on its ring, name included.
const AREA: f64 = 3400.0;

/// Grows with the length of the text, but a book of a million words still fits.
pub fn radius_of(note: &GraphNode) -> f64 {
    let sign = note.locked || note_icon(note.kind, note.icon.as_deref()).is_some();
    let least = if sign { 11.0 } else { 6.5 };
    let own: f64 = least + 2.1 * (1.0 + f64::from(note.words) / 250.0).ln();
    own.clamp(least, 22.0) + if note.depth == 0 { 3.0 } else { 0.0 }
}

/// Distances from the middle by steps, further apart where there are many notes.
fn rings(depths: impl IntoIterator<Item = u32>) -> Vec<f64> {
    let mut counts: Vec<f64> = vec![0.0];
    for depth in depths {
        let depth = depth as usize;
        counts.resize(counts.len().max(depth + 1), 0.0);
        counts[depth] += 1.0;
    }
    let mut out: Vec<f64> = vec![0.0];
    for count in &counts[1..] {
        let inner = out[out.len() - 1];
        out.push((inner + RING).max((inner * inner + count * AREA / PI).sqrt()));
    }
    out
}

/// The note one step nearer to the middle that each note hangs on.
fn holders<'a>(nodes: &'a [GraphNode], edges: &'a [GraphEdge]) -> HashMap<&'a str, &'a str> {
    let depth: HashMap<&str, u32> = nodes.iter().map(|node| (&node.id[..], node.depth)).collect();
    let mut out = HashMap::new();
    for GraphEdge { from, to, .. } in edges {
        for (one, other) in [(&from[..], &to[..]), (&to[..], &from[..])] {
            if let (Some(own), Some(above)) = (depth.get(one), depth.get(other))
                && *own == above + 1
            {
                out.entry(one).or_insert(other);
            }
        }
    }
    out
}

fn middle_of(nodes: &[GraphNode]) -> &str {
    nodes.iter().find(|node| node.depth == 0).map_or("", |node| &node.id)
}

/// Places to start from: every branch gets a slice of the circle by its size.
fn seed(nodes: &[GraphNode], edges: &[GraphEdge]) -> HashMap<String, Point> {
    struct Slice {
        start: f64,
        size: f64,
        used: f64,
    }
    let holder = holders(nodes, edges);
    let middle = middle_of(nodes);
    let above = |id: &str| holder.get(id).copied().unwrap_or(middle);
    let mut weight: HashMap<&str, f64> = HashMap::new();
    // Notes come nearest first, so backwards every branch is complete when it counts.
    for GraphNode { id, .. } in nodes.iter().rev() {
        let own = *weight.entry(id).or_insert(1.0);
        if id != middle {
            *weight.entry(above(id)).or_insert(0.0) += own;
        }
    }
    let radii = rings(nodes.iter().map(|node| node.depth));
    let mut slices = HashMap::from([(middle, Slice { start: 0.0, size: TAU, used: 0.0 })]);
    let mut out = HashMap::from([(middle.to_owned(), Point::default())]);
    for GraphNode { id, depth, .. } in nodes.iter().filter(|node| node.id != middle) {
        let parent = if slices.contains_key(above(id)) { above(id) } else { middle };
        let share = weight[&id[..]] / weight[above(id)];
        let Some(from) = slices.get_mut(parent) else { continue };
        let (start, size) = (from.start + from.used, from.size * share);
        from.used += size;
        slices.insert(id, Slice { start, size, used: 0.0 });
        let (angle, far) = (start + size / 2.0, radii[*depth as usize]);
        out.insert(id.clone(), Point::new(far * angle.cos(), far * angle.sin()));
    }
    out
}

pub struct Field {
    pub notes: Vec<GraphNode>,
    pub radii: Vec<f64>,
    pub lines: Vec<Line>,
    /// Where a movement to the new places starts.
    pub start: Vec<Point>,
    /// How far everything was shifted to put another note into the middle.
    pub shift: Point,
    pub simulation: Simulation,
}

/// From edge to edge. The label of a relation has to fit on its line.
fn length_of(edge: &GraphEdge) -> f64 {
    let own = match edge.kind {
        EdgeKind::Relation => 84.0,
        EdgeKind::Link => 62.0,
        EdgeKind::Inside => 46.0,
    };
    own + 6.0 * edge.label.encode_utf16().count().min(22) as f64
}

fn simulate(notes: &[GraphNode], radii: &[f64], bodies: Vec<Body>, lines: &[Line]) -> Simulation {
    let distances = rings(notes.iter().map(|note| note.depth));
    let ends: Vec<(usize, usize)> = lines.iter().map(|line| (line.source, line.target)).collect();
    let lengths = lines.iter().map(|line| length_of(&line.edge) + radii[line.source] + radii[line.target]);
    let rings = |note: &GraphNode| distances[note.depth as usize];
    let forces = vec![
        Force::links(&ends, lengths.collect(), notes.len()),
        Force::Space { strengths: radii.iter().map(|radius| -160.0 - 14.0 * radius).collect(), reach: 600.0 },
        Force::Room { radii: radii.iter().map(|radius| radius + 16.0).collect(), rounds: 2 },
        Force::Rings {
            radii: notes.iter().map(rings).collect(),
            strengths: notes.iter().map(|note| if note.depth == 0 { 0.0 } else { 0.07 }).collect(),
        },
    ];
    let mut simulation = Simulation::new(bodies, forces);
    (simulation.alpha_decay, simulation.alpha_min) = (0.045, 0.004);
    simulation
}

/// Places a graph. Notes that had a place before keep it when `keep` is set, as after a
/// change somewhere in the library; otherwise they start from it.
pub fn spread(graph: &Graph, before: &HashMap<String, Point>, keep: bool) -> Field {
    let Graph { nodes, edges, .. } = graph;
    let middle = middle_of(nodes);
    let own = before.get(middle).copied();
    let shift = own.map_or(Point::default(), |own| Point::new(-own.x, -own.y));
    let mut start = if own.is_some() { HashMap::new() } else { seed(nodes, edges) };
    if own.is_some() {
        let holder = holders(nodes, edges);
        for (i, GraphNode { id, .. }) in nodes.iter().enumerate() {
            let near = start.get(holder.get(&id[..]).copied().unwrap_or(middle)).copied().unwrap_or_default();
            // New notes begin just outside of the one they hang on.
            let turn = if near == Point::default() { i as f64 * 2.4 } else { (i % 5) as f64 * 0.4 - 0.8 };
            let angle = near.y.atan2(near.x) + turn;
            let fresh = || Point::new(near.x + 50.0 * angle.cos(), near.y + 50.0 * angle.sin());
            start.insert(id.clone(), before.get(id).map_or_else(fresh, |place| place.plus(shift)));
        }
    }
    let start: Vec<Point> = nodes.iter().map(|node| start.get(&node.id).copied().unwrap_or_default()).collect();

    let numbers: HashMap<&str, usize> = nodes.iter().enumerate().map(|(at, node)| (&node.id[..], at)).collect();
    let ends = |edge: &GraphEdge| Some((*numbers.get(&edge.from[..])?, *numbers.get(&edge.to[..])?));
    let there: Vec<&GraphEdge> = edges.iter().filter(|edge| ends(edge).is_some()).collect();
    let steps = fan(&there.iter().map(|edge| (&edge.from[..], &edge.to[..])).collect::<Vec<_>>());
    let line = |(edge, step): (&&GraphEdge, f64)| {
        let (source, target) = ends(edge)?;
        Some(Line { source, target, edge: (*edge).clone(), step })
    };
    let lines: Vec<Line> = there.iter().zip(steps).filter_map(line).collect();

    let radii: Vec<f64> = nodes.iter().map(radius_of).collect();
    let pinned = |node: &GraphNode| node.depth == 0 || (keep && own.is_some() && before.contains_key(&node.id));
    let mut bodies: Vec<Body> = start.iter().copied().map(Body::new).collect();
    for (body, _) in bodies.iter_mut().zip(nodes).filter(|(_, node)| pinned(node)) {
        body.hold(body.at());
    }
    let mut simulation = simulate(nodes, &radii, bodies, &lines);
    if !nodes.iter().all(pinned) {
        simulation.settle(if own.is_some() { 0.6 } else { 1.0 });
    }
    for (body, _) in simulation.bodies.iter_mut().zip(nodes).filter(|(_, node)| node.depth > 0) {
        body.held = None;
    }
    Field { notes: nodes.clone(), radii, lines, start, shift, simulation }
}

impl Field {
    pub fn at(&self, dot: usize) -> Point {
        self.simulation.bodies[dot].at()
    }

    /// The dots as they stand now.
    pub fn dots(&self) -> Vec<Dot> {
        let dot = |at: usize| Dot { note: self.notes[at].clone(), radius: self.radii[at], at: self.at(at) };
        (0..self.notes.len()).map(dot).collect()
    }

    /// The places of all notes, by their ids.
    pub fn places(&self) -> HashMap<String, Point> {
        self.notes.iter().enumerate().map(|(at, note)| (note.id.clone(), self.at(at))).collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use huangnotes_base::types::Kind;

    pub fn node(id: &str, depth: u32) -> GraphNode {
        GraphNode { id: id.into(), title: id.into(), kind: Kind::Text, words: 500, depth, ..GraphNode::default() }
    }

    pub fn link(from: &str, to: &str) -> GraphEdge {
        GraphEdge { from: from.into(), to: to.into(), ..GraphEdge::default() }
    }

    /// A middle with `n` neighbours, each with two of its own.
    pub fn flower(n: usize) -> Graph {
        let (mut nodes, mut edges) = (vec![node("m", 0)], Vec::new());
        for i in 0..n {
            nodes.push(node(&format!("a{i}"), 1));
            edges.push(link("m", &format!("a{i}")));
        }
        for i in 0..n {
            for j in [0, 1] {
                nodes.push(node(&format!("b{i}{j}"), 2));
                edges.push(link(&format!("b{i}{j}"), &format!("a{i}")));
            }
        }
        Graph { nodes, edges, more: false }
    }

    fn fresh(graph: &Graph) -> Field {
        spread(graph, &HashMap::new(), false)
    }

    fn place(field: &Field, id: &str) -> Point {
        field.places()[id]
    }

    #[test]
    fn a_dot_grows_with_the_words_but_not_without_end() {
        let size = |words| radius_of(&GraphNode { words, ..node("a", 1) });
        assert!(size(0) < size(2000));
        assert!(size(2000) - size(0) < size(100_000) - size(0));
        assert_eq!(size(1_000_000_000), 22.0);
        assert!(radius_of(&GraphNode { words: 0, icon: Some("user".into()), ..node("a", 1) }) > size(0));
    }

    #[test]
    fn rings_are_further_apart_when_they_hold_many() {
        assert_eq!(rings([0, 1, 1, 2]), [0.0, 120.0, 240.0]);
        assert!(rings([0].into_iter().chain([1; 300]))[1] > 500.0);
    }

    #[test]
    fn it_is_known_what_each_note_hangs_on() {
        let Graph { nodes, edges, .. } = flower(2);
        let holders = holders(&nodes, &edges);
        assert_eq!((holders.get("b11"), holders.get("m")), (Some(&"a1"), None));
    }

    #[test]
    fn every_branch_starts_in_its_own_direction() {
        let Graph { nodes, edges, .. } = flower(4);
        let at = seed(&nodes, &edges);
        assert_eq!(at["m"], Point::default());
        let angle = |id: &str| at[id].y.atan2(at[id].x);
        assert!((angle("b00") - angle("a0")).abs() < 0.8);
        let places: std::collections::HashSet<String> = at.values().map(|p| format!("{:.3} {:.3}", p.x, p.y)).collect();
        assert_eq!(places.len(), nodes.len());
    }

    #[test]
    fn it_comes_to_rest_with_the_middle_in_place_and_nothing_on_top_of_another() {
        let field = fresh(&flower(12));
        assert_eq!(place(&field, "m"), Point::default());
        assert!(field.simulation.at_rest());
        let dots = field.dots();
        for (at, a) in dots.iter().enumerate() {
            assert!(dots[at + 1..].iter().all(|b| a.at.far(b.at) > a.radius + b.radius));
        }
    }

    #[test]
    fn it_is_the_same_every_time_and_as_in_earlier_versions() {
        assert_eq!(fresh(&flower(5)).places(), fresh(&flower(5)).places());
        let field = fresh(&flower(12));
        for (dot, x, y) in [
            (1, 164.454, 38.546),
            (5, -112.032, 125.736),
            (13, 274.198, 36.931),
            (20, -83.536, 266.058),
            (36, 271.331, -57.138),
        ] {
            assert!(field.at(dot).far(Point::new(x, y)) < 0.01, "{dot} is at {:?}", field.at(dot));
        }
    }

    #[test]
    fn notes_keep_their_places_when_the_library_changes() {
        let before = fresh(&flower(4)).places();
        let mut graph = flower(4);
        graph.nodes.push(node("new", 2));
        graph.edges.push(link("new", "a1"));
        let field = spread(&graph, &before, true);
        assert!(before.iter().all(|(id, at)| place(&field, id) == *at));
        assert!(place(&field, "a1").far(place(&field, "new")) < 220.0);
        let held: Vec<&str> = field
            .simulation
            .bodies
            .iter()
            .zip(&field.notes)
            .filter(|(body, _)| body.held.is_some())
            .map(|(_, note)| &note.id[..])
            .collect();
        assert_eq!(held, ["m"]);
    }

    #[test]
    fn everything_shifts_when_another_note_comes_into_the_middle() {
        let before = fresh(&flower(3)).places();
        let was = before["a1"];
        let nodes = vec![node("a1", 0), node("m", 1), node("b10", 1)];
        let graph = Graph { nodes, edges: vec![link("m", "a1"), link("b10", "a1")], more: false };
        let field = spread(&graph, &before, false);
        let back = Point::new(-was.x, -was.y);
        assert_eq!((field.shift, field.start[1]), (back, back));
        assert_eq!(place(&field, "a1"), Point::default());
    }

    #[test]
    fn lines_to_notes_that_are_not_there_are_left_out() {
        let graph = Graph { nodes: vec![node("m", 0)], edges: vec![link("m", "gone")], more: false };
        assert!(fresh(&graph).lines.is_empty());
        assert!(fresh(&Graph::default()).notes.is_empty());
    }
}
