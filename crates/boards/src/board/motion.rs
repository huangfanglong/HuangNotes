//! Short movements that show where something went. They go by the clock of the window,
//! and all that moves in a part moves in the same frame, so that a drawing made from
//! several of them never mixes two moments.

use huangnotes_base::tasks::{self, ms};
use huangnotes_base::{Id, Window, with};

/// How long a change of place takes, in seconds.
const TIME: f64 = 0.22;

/// A movement under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween(f64);

impl Tween {
    pub fn new(now: f64) -> Self {
        Self(now)
    }

    /// How far it has come, from 0 to 1. It is fast at first.
    pub fn at(self, now: f64) -> f64 {
        1.0 - (1.0 - ((now - self.0) / TIME).clamp(0.0, 1.0)).powi(4)
    }
}

/// A part of the window with something in it that can move.
pub trait Moving: 'static {
    /// Goes on to this moment. Tells whether something still moves.
    fn step(&mut self, now: f64) -> bool;

    /// Whether frames come already.
    fn frames(&mut self) -> &mut bool;
}

/// Lets a part go on from frame to frame until it is at rest.
pub fn run<T: Moving>(id: Id<T>, w: &mut Window) {
    let Some(part) = w.get_mut(id) else { return };
    if std::mem::replace(part.frames(), true) {
        return;
    }
    tasks::spawn(async move {
        loop {
            // Until the next frame. The window knows how soon that can be.
            tasks::sleep(ms(1)).await;
            let step = move |w: &mut Window, now: f64| {
                let part = w.get_mut(id)?;
                let more = part.step(now);
                *part.frames() = more;
                Some(more)
            };
            if with(move |w, tx| step(w, tx.clock())).await != Some(true) {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_movement_is_fast_at_first_and_ends_where_it_should() {
        let tween = Tween::new(5.0);
        assert_eq!((tween.at(4.0), tween.at(5.0)), (0.0, 0.0));
        assert!(tween.at(5.05) > 0.5 && tween.at(5.05) < tween.at(5.1));
        assert_eq!((tween.at(5.0 + TIME), tween.at(9.0)), (1.0, 1.0));
    }
}
