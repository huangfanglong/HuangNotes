//! Remembers which formulas read which cells, so a change can find them.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::address::{Position, Range};

/// Rows to a tile. Ranges are listed under every tile they touch.
const TILE: i32 = 256;
/// Beyond this many tiles a range goes on the list that is always searched.
const MOST_TILES: i64 = 64;

#[derive(Default)]
pub struct Users {
    cells: HashMap<Position, BTreeSet<Position>>,
    ranges: HashMap<Range, BTreeSet<Position>>,
    tiles: HashMap<Position, HashSet<Range>>,
    large: HashSet<Range>,
}

/// The tiles under a range, or nothing if there are too many.
fn tiles(range: Range) -> Option<impl Iterator<Item = Position>> {
    let (first, last) = (range.top / TILE, range.bottom / TILE);
    let count = i64::from(last - first + 1) * i64::from(range.width());
    let all = move || {
        (first..=last).flat_map(move |tile| (range.left..=range.right).map(move |col| Position::new(tile, col)))
    };
    (count <= MOST_TILES).then(all)
}

impl Users {
    pub fn add(&mut self, user: Position, inputs: &[Range]) {
        for range in inputs {
            if range.is_cell() {
                self.cells.entry(range.start()).or_default().insert(user);
                continue;
            }
            let users = self.ranges.entry(*range).or_default();
            let is_new = users.is_empty();
            users.insert(user);
            match tiles(*range).filter(|_| is_new) {
                Some(tiles) => tiles.for_each(|tile| {
                    self.tiles.entry(tile).or_default().insert(*range);
                }),
                None if is_new => {
                    self.large.insert(*range);
                }
                None => {}
            }
        }
    }

    pub fn remove(&mut self, user: Position, inputs: &[Range]) {
        for range in inputs {
            if range.is_cell() {
                if let Some(users) = self.cells.get_mut(&range.start()) {
                    users.remove(&user);
                    if users.is_empty() {
                        self.cells.remove(&range.start());
                    }
                }
                continue;
            }
            let Some(users) = self.ranges.get_mut(range) else { continue };
            users.remove(&user);
            if !users.is_empty() {
                continue;
            }
            self.ranges.remove(range);
            self.large.remove(range);
            for tile in tiles(*range).into_iter().flatten() {
                if let Some(list) = self.tiles.get_mut(&tile) {
                    list.remove(range);
                    if list.is_empty() {
                        self.tiles.remove(&tile);
                    }
                }
            }
        }
    }

    /// The formulas that read a cell. One that reads it twice is listed twice.
    pub fn of(&self, at: Position) -> Vec<Position> {
        let direct = self.cells.get(&at).into_iter().flatten();
        let near = self.tiles.get(&Position::new(at.row / TILE, at.col)).into_iter().flatten();
        let ranges = near.chain(&self.large).filter(|range| range.contains(at));
        direct.chain(ranges.flat_map(|range| self.ranges.get(range)).flatten()).copied().collect()
    }
}
