//! Follows a press with a mouse, pen or finger until it is let go.

use rune::{Drag, Phase};

/// Less than this far is still a click.
const REACH: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Down,
    /// The pointer has moved far enough to mean it. This is the first of its moves.
    Start,
    Move,
    /// It was let go where it was pressed.
    Click,
    Drop,
    /// Given up, by Escape, a second finger or a lost window.
    Cancel,
    Nothing,
}

/// Whether the pointer that is held down has moved.
#[derive(Clone, Copy, Debug, Default)]
pub struct Press {
    moving: bool,
}

impl Press {
    pub fn moving(self) -> bool {
        self.moving
    }

    pub fn step(&mut self, d: &Drag) -> Step {
        match d.phase {
            Phase::Down => {
                self.moving = false;
                Step::Down
            }
            Phase::Move if self.moving => Step::Move,
            Phase::Move if d.dx.hypot(d.dy) < REACH => Step::Nothing,
            Phase::Move => {
                self.moving = true;
                Step::Start
            }
            Phase::Up => match (std::mem::take(&mut self.moving), d.cancelled()) {
                (true, true) => Step::Cancel,
                (true, false) => Step::Drop,
                (false, true) => Step::Nothing,
                (false, false) => Step::Click,
            },
        }
    }
}
