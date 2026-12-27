//! Bars at the edges of the canvas that show which part of the drawing can be seen, as
//! `scrollbars.ts` of Excalidraw 0.18 (MIT) places them. They can be dragged.

use huangnotes_base::{Id, Window};
use rune::{Drag, El, Phase, Tx, el};

use super::{act, key};
use crate::math::{Point, pt};
use crate::state::Sketch;

const THICK: f32 = 6.0;
const MARGIN: f32 = 4.0;

/// Where a bar begins, how long it is, and how much of the sketch a pixel of it stands for.
struct Bar {
    from: f32,
    length: f32,
    each: f64,
}

/// Nothing if everything can be seen in this direction.
fn bar(seen: (f64, f64), all: (f64, f64), room: f64) -> Option<Bar> {
    let (from, to) = (seen.0.min(all.0), seen.1.max(all.1));
    // A trace is no reason for a bar.
    if seen.0 - from < 0.5 && to - seen.1 < 0.5 {
        return None;
    }
    let each = (to - from) / room;
    let length = ((seen.1 - seen.0) / each) as f32 - MARGIN * 2.0;
    Some(Bar { from: ((seen.0 - from) / each) as f32 + MARGIN, length: length.max(THICK * 2.0), each })
}

pub fn bars(id: Id<Sketch>, sketch: &Sketch, w: &Window) -> Vec<El> {
    let Some((width, height)) = sketch.room else { return Vec::new() };
    let Some(all) = sketch.scene.common_bounds(sketch.scene.live()) else { return Vec::new() };
    let seen = sketch.sight();
    let level = bar((seen.x1, seen.x2), (all.x1, all.x2), width);
    let upright = bar((seen.y1, seen.y2), (all.y1, all.y2), height);
    let drawn = |bar: Bar, across: bool| {
        let (name, each) = (if across { "scroll-x" } else { "scroll-y" }, bar.each);
        let base = el()
            .key(key(id, name))
            .radius(THICK / 2.0)
            .fill(w.theme.ink.alpha(0.24))
            .hover_fill(w.theme.ink.alpha(0.4));
        let base = if across {
            base.absolute(bar.from, height as f32 - THICK - MARGIN).size(bar.length, THICK)
        } else {
            base.absolute(width as f32 - THICK - MARGIN, bar.from).size(THICK, bar.length)
        };
        base.on_drag(move |w: &mut Window, d: &mut Drag, tx: &mut Tx| {
            let by = if across { pt(f64::from(d.dx) * each, 0.0) } else { pt(0.0, f64::from(d.dy) * each) };
            act(id, w, tx, |sketch, _, _| sketch.scroll_bar(d.phase, by));
        })
    };
    [level.map(|bar| drawn(bar, true)), upright.map(|bar| drawn(bar, false))].into_iter().flatten().collect()
}

impl Sketch {
    /// The bar stays under the pointer, however far the view goes.
    fn scroll_bar(&mut self, phase: Phase, by: Point) {
        if phase == Phase::Down {
            self.ui.scrolled = Some(self.eye.scroll);
        }
        if let Some(from) = self.ui.scrolled {
            self.eye.scroll = from - by;
        }
        if phase == Phase::Up {
            self.ui.scrolled = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_shows_which_part_is_seen() {
        assert!(bar((0.0, 1000.0), (100.0, 900.0), 1000.0).is_none());
        // Half of what there is can be seen, the first half.
        let half = bar((0.0, 1000.0), (100.0, 2000.0), 1000.0).unwrap();
        assert_eq!((half.from, half.length, half.each), (4.0, 492.0, 2.0));
        let end = bar((1000.0, 2000.0), (0.0, 1500.0), 1000.0).unwrap();
        assert_eq!((end.from, end.length), (504.0, 492.0));
    }
}
