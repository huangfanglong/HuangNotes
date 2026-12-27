//! What is written on a graph and where, and the ways its lines take.

use std::collections::HashSet;

use super::spread::{Dot, Line};
use crate::board::labels::{Name, Room, Slanted, Taken, place_names, place_on};
use crate::board::names::name;
use crate::board::routes::{Route, in_circle};
use crate::board::space::{Point, Rect, Size};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Name,
    /// For the note in the middle.
    Middle,
    Label,
}

/// Cuts a text to at most this many pixels, and tells how wide it is then.
pub type Fit<'a> = &'a dyn Fn(Font, &str, f64) -> (String, f64);

pub struct Request<'a> {
    pub dots: &'a [Dot],
    pub lines: &'a [Line],
    /// Scale of the view.
    pub k: f64,
    /// The note under the pointer, and it with its neighbours.
    pub over: Option<&'a str>,
    pub near: &'a HashSet<String>,
    pub selected: Option<&'a str>,
    pub fit: Fit<'a>,
}

/// A text with its middle.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    /// The number of the dot or the line it belongs to.
    pub of: usize,
    pub text: String,
    pub width: f64,
    pub at: Slanted,
}

/// All of it for a view that begins at zero, so it stays right while the view only moves.
#[derive(Default)]
pub struct Lettering {
    /// Lines by their numbers. Those too short to be seen are left out.
    pub ways: Vec<(usize, Route)>,
    pub names: Vec<Written>,
    pub labels: Vec<Written>,
}

/// Sizes of the type in pixels.
pub const TEXT: f64 = 13.0;
pub const SMALL: f64 = 12.0;
/// Room between lines that connect the same two notes.
const SPACING: f64 = 22.0;
/// Names are cut after this many pixels, and after fewer where there is no room.
const LONGEST: f64 = 150.0;
const SHORT: f64 = 76.0;
/// With this many connections a note explains the ones around it, so it needs its name.
const HUB: usize = 6;

/// Dots grow less than the space between them, which leaves room for names.
pub fn dot_scale(k: f64) -> f64 {
    k.sqrt()
}

fn way_of(line: &Line, dots: &[Dot], k: f64) -> Option<Route> {
    let (source, target) = (&dots[line.source], &dots[line.target]);
    let end = |dot: &Dot| Point::new(dot.at.x * k, dot.at.y * k);
    let (from, to, scale) = (end(source), end(target), dot_scale(k));
    let gap = if line.edge.kind == huangnotes_base::types::EdgeKind::Relation { 5.0 } else { 3.0 };
    Route::curve(from, to, line.step * SPACING)
        .trimmed(in_circle(from, source.radius * scale + 3.0), in_circle(to, target.radius * scale + gap))
}

/// Names what is near the pointer or the middle first, then as much as there is room for.
pub fn letter(request: &Request) -> Lettering {
    let Request { dots, lines, k, over, near, selected, fit } = *request;
    let scale = dot_scale(k);
    // From far away there is only room for the names near the middle.
    let reach = if k < 0.4 {
        0
    } else if k < 0.65 {
        1
    } else {
        u32::MAX
    };
    let rank = |dot: usize| {
        let note = &dots[dot].note;
        if over == Some(&note.id) {
            0
        } else if selected == Some(&note.id) {
            1
        } else if over.is_some() && near.contains(&note.id) {
            2
        } else {
            3 + note.depth
        }
    };

    let way = |(at, line)| Some((at, way_of(line, dots, k)?));
    let ways: Vec<(usize, Route)> = lines.iter().enumerate().filter_map(way).collect();
    let mut taken = Taken { lines: Room::of_routes(ways.iter().map(|(_, route)| *route)), ..Taken::default() };
    let mut held = vec![0; dots.len()];
    for end in lines.iter().flat_map(|line| [line.source, line.target]) {
        held[end] += 1;
    }
    let boxes: Vec<(Rect, usize)> = dots
        .iter()
        .map(|dot| {
            let side = 2.0 * dot.radius * scale;
            let own = Rect::around_middle(Point::new(dot.at.x * k, dot.at.y * k), Size::new(side, side));
            (own, taken.dots.take(own))
        })
        .collect();

    let mut names = Vec::new();
    // Places the names of a group and returns the dots that got none.
    let mut place = |group: &[usize], most: f64, taken: &mut Taken| -> Vec<usize> {
        let fitted: Vec<(String, f64)> = group
            .iter()
            .map(|dot| {
                let note = &dots[*dot].note;
                fit(if note.depth == 0 { Font::Middle } else { Font::Name }, name(note), most)
            })
            .collect();
        let wanted: Vec<Name> = group
            .iter()
            .zip(&fitted)
            .map(|(dot, (_, width))| Name {
                size: Size::new(width + 4.0, TEXT * 1.25),
                dot: boxes[*dot].0,
                number: boxes[*dot].1,
                bold: held[*dot] >= HUB,
                must: rank(*dot) < 2,
            })
            .collect();
        let places = place_names(&wanted, taken);
        let mut left = Vec::new();
        for ((dot, (text, width)), place) in group.iter().zip(fitted).zip(places) {
            match place {
                Some(own) => {
                    names.push(Written { of: *dot, text, width, at: Slanted { at: own.middle(), angle: 0.0 } })
                }
                None => left.push(*dot),
            }
        }
        left
    };

    let mut order: Vec<usize> = (0..dots.len()).collect();
    order.sort_by(|a, b| rank(*a).cmp(&rank(*b)).then(dots[*b].radius.total_cmp(&dots[*a].radius)));
    let of = |wanted: &dyn Fn(usize) -> bool| order.iter().copied().filter(|dot| wanted(*dot)).collect::<Vec<_>>();
    place(&of(&|dot| rank(dot) < 2 || dots[dot].note.depth == 0), LONGEST, &mut taken);

    // A name can go to any side of its dot, but a label only has its line.
    let nearest = |line: usize| rank(lines[line].source).min(rank(lines[line].target));
    let mut labelled: Vec<&(usize, Route)> =
        ways.iter().filter(|(line, _)| !lines[*line].edge.label.is_empty()).collect();
    labelled.sort_by_key(|(line, _)| nearest(*line));
    let labels = labelled
        .into_iter()
        .filter_map(|(line, route)| {
            let (text, width) = fit(Font::Label, &lines[*line].edge.label, LONGEST);
            let at = place_on(*route, Size::new(width + 8.0, SMALL * 1.3), &mut taken, nearest(*line) == 0)?;
            Some(Written { of: *line, text, width, at })
        })
        .collect();

    let rest = of(&|dot| {
        let depth = dots[dot].note.depth;
        rank(dot) >= 2 && depth > 0 && (rank(dot) == 2 || depth <= reach)
    });
    let rest = place(&rest, LONGEST, &mut taken);
    // The beginning of a name is better than none.
    place(&rest, SHORT, &mut taken);
    Lettering { ways, names, labels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use huangnotes_base::types::{EdgeKind, GraphEdge, GraphNode};
    use std::f64::consts::FRAC_PI_2;

    fn dot(id: &str, x: f64, y: f64, depth: u32, title: &str) -> Dot {
        let note = GraphNode { id: id.into(), title: title.into(), depth, ..GraphNode::default() };
        Dot { note, radius: 8.0, at: Point::new(x, y) }
    }

    fn line(source: usize, target: usize, kind: EdgeKind, label: &str) -> Line {
        Line { source, target, step: 0.0, edge: GraphEdge { kind, label: label.into(), ..GraphEdge::default() } }
    }

    fn cut(_: Font, text: &str, most: f64) -> (String, f64) {
        let (width, fits) = (text.chars().count() as f64 * 7.0, (most / 7.0 - 1.0) as usize);
        if width <= most { (text.into(), width) } else { (text.chars().take(fits).collect::<String>() + "…", most) }
    }

    fn people() -> Vec<Dot> {
        vec![
            dot("Mai", 0.0, 0.0, 0, "Mai"),
            dot("Jo", 180.0, 0.0, 1, "Jo"),
            dot("Han", 90.0, 34.0, 1, "Old Han"),
            dot("Tuấn", 180.0, 160.0, 2, "Tuấn"),
        ]
    }

    fn lettered(k: f64, over: Option<&str>, near: &[&str], selected: Option<&str>) -> Lettering {
        let lines = [
            line(0, 1, EdgeKind::Relation, "sister of"),
            line(1, 3, EdgeKind::Relation, "travels with"),
            line(0, 2, EdgeKind::Link, ""),
        ];
        let near = near.iter().map(|id| (*id).to_owned()).collect();
        letter(&Request { dots: &people(), lines: &lines, k, over, near: &near, selected, fit: &cut })
    }

    fn named(lettering: &Lettering) -> Vec<String> {
        lettering.names.iter().map(|name| people()[name.of].note.id.clone()).collect()
    }

    #[test]
    fn the_middle_is_named_first_and_relations_are_labelled_along_their_lines() {
        let found = lettered(1.0, None, &[], None);
        assert_eq!(named(&found)[0], "Mai");
        assert_eq!(found.labels.iter().map(|label| &label.text[..]).collect::<Vec<_>>(), ["sister of", "travels with"]);
        assert!(found.labels[0].at.angle.abs() < 0.005);
        assert!((found.labels[1].at.angle.abs() - FRAC_PI_2).abs() < 0.005);
        assert_eq!(found.ways.len(), 3);
    }

    #[test]
    fn a_label_gets_the_place_that_a_name_could_also_want() {
        // Below Han there is room, above runs the line from Mai to Jo with its label.
        let found = lettered(1.0, None, &[], None);
        assert!(found.names.iter().find(|name| name.of == 2).unwrap().at.at.y > 34.0);
    }

    #[test]
    fn a_name_is_cut_short_rather_than_left_out() {
        // Others stand above, below and on the left, and on the right not far away.
        let dots = [
            dot("Mai", 0.0, 0.0, 0, "Mai"),
            dot("long", 0.0, 300.0, 1, "The missing page of the log"),
            dot("a", 0.0, 280.0, 1, ""),
            dot("b", 0.0, 320.0, 1, ""),
            dot("c", -22.0, 300.0, 1, ""),
            dot("d", 110.0, 300.0, 1, ""),
        ];
        let request =
            Request { dots: &dots, lines: &[], k: 1.0, over: None, near: &HashSet::new(), selected: None, fit: &cut };
        let found = letter(&request);
        let name = &found.names.iter().find(|name| name.of == 1).unwrap().text;
        assert!(name.starts_with("The ") && name.ends_with('…'), "{name}");
    }

    #[test]
    fn only_what_is_near_is_named_while_everything_is_small_and_always_what_is_asked_for() {
        assert!(!named(&lettered(0.6, None, &[], None)).contains(&"Tuấn".into()));
        assert_eq!(named(&lettered(0.3, None, &[], None)), ["Mai"]);
        assert!(named(&lettered(0.3, None, &[], Some("Tuấn"))).contains(&"Tuấn".into()));
        let over = named(&lettered(0.3, Some("Jo"), &["Jo", "Mai", "Tuấn"], None));
        assert!(over.contains(&"Jo".into()) && over.contains(&"Mai".into()));
    }
}
