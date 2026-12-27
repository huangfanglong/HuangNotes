//! Where positions go when a document changes.

/// What one step did to positions: from where on, how much was there, and how much is there now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepMap {
    ranges: Vec<(usize, usize, usize)>,
    inverted: bool,
}

/// A position after a change, and what became of the place around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub pos: usize,
    /// What was right before it is gone.
    pub gone_before: bool,
    pub gone_after: bool,
    /// Lay inside of what is gone.
    pub gone_across: bool,
    /// What was on the side that it was to stay with is gone.
    pub gone: bool,
    /// Where it was in a range that is gone, to find it again if that comes back.
    recover: Option<(usize, usize)>,
}

impl StepMap {
    pub fn new(ranges: Vec<(usize, usize, usize)>) -> Self {
        Self { ranges, inverted: false }
    }

    pub fn invert(&self) -> Self {
        Self { ranges: self.ranges.clone(), inverted: !self.inverted }
    }

    fn sizes(&self, (_, old, new): (usize, usize, usize)) -> (usize, usize) {
        if self.inverted { (new, old) } else { (old, new) }
    }

    fn recover(&self, (index, offset): (usize, usize)) -> usize {
        let shift = |(_, old, new): &(usize, usize, usize)| *new as isize - *old as isize;
        let diff: isize = if self.inverted { 0 } else { self.ranges[..index].iter().map(shift).sum() };
        (self.ranges[index].0 as isize + diff) as usize + offset
    }

    pub fn result(&self, pos: usize, forward: bool) -> Moved {
        let mut diff: isize = 0;
        for (index, &range) in self.ranges.iter().enumerate() {
            let start = (range.0 as isize - if self.inverted { diff } else { 0 }) as usize;
            if start > pos {
                break;
            }
            let (old, new) = self.sizes(range);
            let end = start + old;
            if pos <= end {
                let after = if old == 0 {
                    forward
                } else if pos == start {
                    false
                } else if pos == end {
                    true
                } else {
                    forward
                };
                let result = (start as isize + diff) as usize + if after { new } else { 0 };
                let recover = if pos == if forward { end } else { start } { None } else { Some((index, pos - start)) };
                let gone_across = pos != start && pos != end;
                return Moved {
                    pos: result,
                    gone_before: gone_across || pos == end,
                    gone_after: gone_across || pos == start,
                    gone_across,
                    gone: pos != if forward { end } else { start },
                    recover,
                };
            }
            diff += new as isize - old as isize;
        }
        Moved { pos: (pos as isize + diff) as usize, ..Moved::default() }
    }

    pub fn map(&self, pos: usize, forward: bool) -> usize {
        self.result(pos, forward).pos
    }

    /// Calls `visit` with what each range covered before and covers now.
    pub fn for_each(&self, visit: &mut dyn FnMut((usize, usize), (usize, usize))) {
        let mut diff: isize = 0;
        for &range in &self.ranges {
            let (old, new) = self.sizes(range);
            let start = range.0 as isize;
            let (before, after) = if self.inverted { (start - diff, start) } else { (start, start + diff) };
            visit((before as usize, before as usize + old), (after as usize, after as usize + new));
            diff += new as isize - old as isize;
        }
    }

    /// Moves everything by some places.
    pub fn offset(by: isize) -> Self {
        match by {
            0 => Self::default(),
            ..0 => Self::new(vec![(0, by.unsigned_abs(), 0)]),
            _ => Self::new(vec![(0, 0, by as usize)]),
        }
    }
}

/// Several of them, one after the other. Two can be mirrors: a step and what takes it back.
#[derive(Clone, Debug, Default)]
pub struct Mapping {
    maps: Vec<StepMap>,
    mirrors: Vec<(usize, usize)>,
    from: usize,
    to: usize,
}

impl Mapping {
    pub fn push(&mut self, map: StepMap, mirrors: Option<usize>) {
        self.maps.push(map);
        self.to = self.maps.len();
        if let Some(other) = mirrors {
            self.mirrors.push((self.maps.len() - 1, other));
        }
    }

    pub fn len(&self) -> usize {
        self.maps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.maps.is_empty()
    }

    pub fn maps(&self) -> &[StepMap] {
        &self.maps
    }

    /// Only those from one on.
    pub fn from(&self, from: usize) -> Self {
        Self { from, ..self.clone() }
    }

    pub fn between(&self, from: usize, to: usize) -> Self {
        Self { from, to, ..self.clone() }
    }

    pub fn mirror(&self, at: usize) -> Option<usize> {
        self.mirrors.iter().find_map(|&(a, b)| {
            if a == at {
                Some(b)
            } else if b == at {
                Some(a)
            } else {
                None
            }
        })
    }

    pub fn append(&mut self, other: &Self) {
        let start = self.maps.len();
        for (i, map) in other.maps.iter().enumerate() {
            let mirror = other.mirror(i).filter(|m| *m < i).map(|m| start + m);
            self.push(map.clone(), mirror);
        }
    }

    pub fn map(&self, pos: usize, forward: bool) -> usize {
        self.result(pos, forward).pos
    }

    pub fn result(&self, pos: usize, forward: bool) -> Moved {
        let mut all = Moved { pos, ..Moved::default() };
        let mut i = self.from;
        while i < self.to {
            let one = self.maps[i].result(all.pos, forward);
            if let Some(recover) = one.recover
                && let Some(back) = self.mirror(i).filter(|back| *back > i && *back < self.to)
            {
                i = back + 1;
                all.pos = self.maps[back].recover(recover);
                continue;
            }
            all.gone_before |= one.gone_before;
            all.gone_after |= one.gone_after;
            all.gone_across |= one.gone_across;
            all.gone |= one.gone;
            all.pos = one.pos;
            i += 1;
        }
        all
    }
}
