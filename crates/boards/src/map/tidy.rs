//! Arranges the cards of a map once, with related ones next to each other.

use std::collections::HashMap;

use crate::board::space::{Point, Rect, Size, round};
use crate::forces::{Body, Force, Simulation};

/// A relation between two cards, by their numbers, with its label.
pub type Relation<'a> = (usize, usize, &'a str);

const GAP: f64 = 44.0;

/// How far cards keep from each other. Between related ones the labels need room.
fn gaps(relations: &[Relation]) -> HashMap<(usize, usize), Size> {
    let mut out: HashMap<(usize, usize), Size> = HashMap::new();
    for &(from, to, label) in relations {
        let gap = out.entry((from.min(to), from.max(to))).or_insert(Size::new(GAP, GAP));
        let letters = label.encode_utf16().count() as f64;
        gap.width = gap.width.max((letters * 7.0 + 60.0).clamp(100.0, 220.0));
        gap.height = if gap.height == GAP { 84.0 } else { gap.height + 28.0 };
    }
    out
}

/// Pushes cards apart that are closer than the gap, by the shorter way.
fn apart(bodies: &mut [Body], sizes: &[Size], gaps: &HashMap<(usize, usize), Size>) {
    for i in 0..bodies.len() {
        for j in i + 1..bodies.len() {
            let (a, b) = (bodies[i], bodies[j]);
            if a.held.is_some() && b.held.is_some() {
                continue;
            }
            let gap = gaps.get(&(i, j)).copied().unwrap_or(Size::new(GAP, GAP));
            let (dx, dy) = (b.x + b.vx - a.x - a.vx, b.y + b.vy - a.y - a.vy);
            let x = (sizes[i].width + sizes[j].width) / 2.0 + gap.width - dx.abs();
            let y = (sizes[i].height + sizes[j].height) / 2.0 + gap.height - dy.abs();
            if x <= 0.0 || y <= 0.0 {
                continue;
            }
            let share = if a.held.is_some() {
                0.0
            } else if b.held.is_some() {
                1.0
            } else {
                0.5
            };
            if x < y {
                let push = if dx < 0.0 { -x } else { x };
                bodies[i].vx -= push * share;
                bodies[j].vx += push * (1.0 - share);
            } else {
                let push = if dy < 0.0 { -y } else { y };
                bodies[i].vy -= push * share;
                bodies[j].vy += push * (1.0 - share);
            }
        }
    }
}

/// Moves cards off the lines between others, which would seem to end at them.
fn clear(bodies: &mut [Body], sizes: &[Size], links: &[(usize, usize)], alpha: f64) {
    for &(from, to) in links {
        let (a, b) = (bodies[from], bodies[to]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let long = if dx == 0.0 && dy == 0.0 { 1.0 } else { dx * dx + dy * dy };
        for card in 0..bodies.len() {
            let own = bodies[card];
            if card == from || card == to || own.held.is_some() {
                continue;
            }
            let along = (((own.x - a.x) * dx + (own.y - a.y) * dy) / long).clamp(0.0, 1.0);
            let (x, y) = (own.x - a.x - dx * along, own.y - a.y - dy * along);
            let away = if x == 0.0 && y == 0.0 { 1.0 } else { x.hypot(y) };
            // Half the card as seen from the line, and some air.
            let half = (x.abs() * sizes[card].width + y.abs() * sizes[card].height) / (2.0 * away) + 26.0;
            if away >= half {
                continue;
            }
            let push = (half - away) / away * 0.7 * alpha.sqrt();
            bodies[card].vx += x * push;
            bodies[card].vy += y * push;
            for end in [from, to] {
                if bodies[end].held.is_none() {
                    bodies[end].vx -= x * push / 3.0;
                    bodies[end].vy -= y * push / 3.0;
                }
            }
        }
    }
}

/// New middles for the cards. They stay where they were as a whole and keep off `fixed`.
pub fn tidy(cards: &[Rect], relations: &[Relation], fixed: &[Rect]) -> Vec<Point> {
    if cards.is_empty() {
        return Vec::new();
    }
    let count = cards.len();
    let mean = |all: &[Point]| {
        let sum = all.iter().fold(Point::default(), |sum, p| sum.plus(*p));
        Point::new(sum.x / count as f64, sum.y / count as f64)
    };
    let middles: Vec<Point> = cards.iter().map(|card| card.middle()).collect();
    let was = mean(&middles);
    let still = fixed.iter().map(|one| Body { held: Some(one.middle()), ..Body::new(one.middle()) });
    let bodies: Vec<Body> = middles.into_iter().map(Body::new).chain(still).collect();
    let sizes: Vec<Size> = cards.iter().chain(fixed).map(|one| one.size()).collect();
    let links: Vec<(usize, usize)> = relations.iter().map(|(from, to, _)| (*from, *to)).collect();
    let strengths = (0..bodies.len()).map(|at| if at < count { -2200.0 } else { 0.0 });
    let forces = vec![
        Force::links(&links, vec![280.0; links.len()], bodies.len()),
        Force::Space { strengths: strengths.collect(), reach: 1200.0 },
        Force::ToX { at: was.x, strength: 0.05 },
        Force::ToY { at: was.y, strength: 0.09 },
    ];
    let mut simulation = Simulation::new(bodies, forces);
    // Cards have to pass each other to unfold, so they get their size only then.
    (0..120).for_each(|_| simulation.tick());
    let (gaps, own) = (gaps(relations), sizes.clone());
    simulation.add(Force::Own(Box::new(move |bodies, alpha| clear(bodies, &own, &links, alpha))));
    simulation.add(Force::Own(Box::new(move |bodies, _| apart(bodies, &sizes, &gaps))));
    simulation.alpha = 0.7;
    (0..260).for_each(|_| simulation.tick());
    let now: Vec<Point> = simulation.bodies[..count].iter().map(Body::at).collect();
    let shift = if fixed.is_empty() { was.minus(mean(&now)) } else { Point::default() };
    now.into_iter().map(|p| Point::new(round(p.x + shift.x), round(p.y + shift.y))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pile() -> Vec<Rect> {
        let card = |i: usize| Rect::new((i % 3) as f64, (i / 3) as f64, 168.0, if i % 2 == 1 { 140.0 } else { 38.0 });
        (0..9).map(card).collect()
    }

    const RELATIONS: [Relation; 6] = [
        (0, 1, "knows"),
        (1, 0, "owes money to"),
        (0, 1, "taught to dive"),
        (0, 2, "knows"),
        (0, 3, "knows"),
        (4, 5, "knows"),
    ];

    fn run(fixed: &[Rect]) -> Vec<Rect> {
        let pile = pile();
        let places = tidy(&pile, &RELATIONS, fixed);
        places.into_iter().zip(pile).map(|(at, card)| Rect::around_middle(at, card.size())).collect()
    }

    #[test]
    fn cards_go_where_earlier_versions_put_them() {
        let places =
            |fixed: &[Rect]| tidy(&pile(), &RELATIONS, fixed).into_iter().map(|at| (at.x, at.y)).collect::<Vec<_>>();
        let wanted = [
            (43.0, 108.0),
            (23.0, -178.0),
            (-225.0, 213.0),
            (-189.0, -65.0),
            (583.0, -77.0),
            (315.0, -163.0),
            (-516.0, 24.0),
            (207.0, 313.0),
            (524.0, 208.0),
        ];
        assert_eq!(places(&[]), wanted);
        let wanted = [
            (61.0, 112.0),
            (40.0, -175.0),
            (-207.0, 217.0),
            (-172.0, -61.0),
            (603.0, -71.0),
            (334.0, -159.0),
            (-499.0, 27.0),
            (224.0, 316.0),
            (539.0, 213.0),
        ];
        assert_eq!(places(&[Rect::new(20.0, 10.0, 160.0, 30.0)]), wanted);
    }

    #[test]
    fn no_card_is_on_another() {
        let placed = run(&[]);
        for (at, a) in placed.iter().enumerate() {
            assert!(placed[at + 1..].iter().all(|b| !a.touches(*b, 20.0)));
        }
    }

    #[test]
    fn there_is_room_for_the_labels_between_related_cards() {
        let placed = run(&[]);
        let (a, b) = (placed[0], placed[1]);
        let across = a.x.max(b.x) - a.right().min(b.right());
        let down = a.y.max(b.y) - a.bottom().min(b.bottom());
        assert!(across > 90.0 || down > 110.0, "{across} {down}");
    }

    #[test]
    fn related_cards_are_closer_than_the_others() {
        let placed = run(&[]);
        let far = |a: usize, b: usize| placed[a].middle().far(placed[b].middle());
        let related = RELATIONS.iter().map(|(from, to, _)| far(*from, *to)).sum::<f64>() / RELATIONS.len() as f64;
        let others = [(1, 5), (2, 4), (3, 6), (7, 1), (8, 4)];
        assert!(related < others.iter().map(|(a, b)| far(*a, *b)).sum::<f64>() / others.len() as f64);
    }

    #[test]
    fn the_map_stays_where_it_was() {
        let mean = |all: &[Rect]| all.iter().map(|one| one.middle().x).sum::<f64>() / all.len() as f64;
        assert!((mean(&run(&[])) - mean(&pile())).abs() < 0.5);
    }

    #[test]
    fn cards_keep_off_free_texts() {
        let text = Rect::new(20.0, 10.0, 160.0, 30.0);
        assert!(run(&[text]).iter().all(|card| !card.touches(text, 10.0)));
    }

    #[test]
    fn nothing_is_done_without_cards() {
        assert!(tidy(&[], &[], &[]).is_empty());
    }
}
