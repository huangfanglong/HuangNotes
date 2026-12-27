//! Steps back and forth. What a step is, whoever takes it knows: this keeps them in order.

const MOST: usize = 300;

struct Entry<T> {
    number: u64,
    step: T,
}

pub struct Undo<T> {
    past: Vec<Entry<T>>,
    future: Vec<Entry<T>>,
    next: u64,
    /// The step that `undo` or `redo` gave last.
    given: Option<u64>,
    /// The library is still at work on it. Others would overtake it.
    under_way: bool,
}

impl<T> Default for Undo<T> {
    fn default() -> Self {
        Self { past: Vec::new(), future: Vec::new(), next: 0, given: None, under_way: false }
    }
}

impl<T: Clone> Undo<T> {
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Remembers something that was just done.
    pub fn push(&mut self, step: T) {
        if self.past.len() == MOST {
            self.past.remove(0);
        }
        self.next += 1;
        self.past.push(Entry { number: self.next, step });
        self.future.clear();
    }

    /// The last step went on, so undoing both is one step.
    pub fn extend(&mut self, change: impl FnOnce(&mut T)) {
        if let Some(last) = self.past.last_mut() {
            change(&mut last.step);
            self.future.clear();
        }
    }

    /// Takes the last step back as if it had never been.
    pub fn drop_last(&mut self) -> Option<T> {
        self.past.pop().map(|entry| entry.step)
    }

    /// What is to be taken back now.
    pub fn undo(&mut self) -> Option<T> {
        if self.under_way {
            return None;
        }
        let entry = self.past.pop()?;
        let step = entry.step.clone();
        self.given = Some(entry.number);
        self.future.push(entry);
        Some(step)
    }

    /// What is to be done once more now.
    pub fn redo(&mut self) -> Option<T> {
        if self.under_way {
            return None;
        }
        let entry = self.future.pop()?;
        let step = entry.step.clone();
        self.given = Some(entry.number);
        self.past.push(entry);
        Some(step)
    }

    /// The step that was given takes a moment. `finish` ends it.
    pub fn begin(&mut self) {
        self.under_way = true;
    }

    /// A step that failed is forgotten, because it would fail again.
    pub fn finish(&mut self, worked: bool) {
        self.under_way = false;
        if !worked {
            self.past.retain(|entry| Some(entry.number) != self.given);
            self.future.retain(|entry| Some(entry.number) != self.given);
        }
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number that remembers how it got there.
    #[derive(Default)]
    struct Counter {
        undo: Undo<(i32, i32)>,
        n: i32,
    }

    impl Counter {
        fn set(&mut self, n: i32) {
            self.undo.push((self.n, n));
            self.n = n;
        }
        fn back(&mut self) {
            if let Some((before, _)) = self.undo.undo() {
                self.n = before;
            }
        }
        fn forth(&mut self) {
            if let Some((_, after)) = self.undo.redo() {
                self.n = after;
            }
        }
        fn state(&self) -> (i32, bool, bool) {
            (self.n, self.undo.can_undo(), self.undo.can_redo())
        }
    }

    #[test]
    fn steps_go_back_and_forth() {
        let mut count = Counter::default();
        count.set(1);
        count.set(2);
        count.back();
        assert_eq!(count.n, 1);
        count.back();
        assert_eq!(count.state(), (0, false, true));
        count.forth();
        count.forth();
        assert_eq!(count.state(), (2, true, false));
    }

    #[test]
    fn what_was_undone_is_forgotten_once_something_else_is_done() {
        let mut count = Counter::default();
        count.set(1);
        count.back();
        count.set(5);
        assert!(!count.undo.can_redo());
        count.back();
        assert_eq!(count.n, 0);
    }

    #[test]
    fn a_step_can_join_the_one_before() {
        let mut count = Counter::default();
        count.set(1);
        count.n = 9;
        count.undo.extend(|step| step.1 = 9);
        count.back();
        assert_eq!(count.state(), (0, false, true));
        count.forth();
        assert_eq!(count.n, 9);
    }

    #[test]
    fn a_step_can_be_dropped_for_good() {
        let mut count = Counter::default();
        count.set(1);
        count.set(2);
        count.n = count.undo.drop_last().unwrap().0;
        assert_eq!(count.state(), (1, true, false));
    }

    #[test]
    fn others_wait_for_a_slow_step() {
        let mut undo = Undo::default();
        undo.push("first");
        undo.push("second");
        assert_eq!(undo.undo(), Some("second"));
        undo.begin();
        assert_eq!((undo.undo(), undo.redo()), (None, None));
        undo.finish(true);
        assert_eq!(undo.undo(), Some("first"));
    }

    #[test]
    fn a_step_that_fails_is_dropped() {
        let mut undo = Undo::default();
        undo.push("gone");
        undo.undo();
        undo.begin();
        undo.finish(false);
        assert_eq!((undo.can_undo(), undo.can_redo()), (false, false));
    }

    #[test]
    fn only_so_many_steps_are_kept() {
        let mut count = Counter::default();
        (1..=400).for_each(|n| count.set(n));
        (0..400).for_each(|_| count.back());
        assert_eq!(count.n, 100);
    }
}
