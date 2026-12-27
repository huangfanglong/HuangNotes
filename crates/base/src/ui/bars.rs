//! Scroll bars: slim, and without arrows. Rune draws none. They follow what they scroll
//! through live values, so that scrolling needs no new view.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use rune::{Color, Drag, El, Live, Phase, ScrollPos, ScrollSpec, Tx, col, el};

use crate::theme::Theme;

/// The room a bar takes.
pub const BAR: f32 = 12.0;
/// Between the thumb and the edges of its bar.
const GAP: f32 = 3.0;
/// In something long the thumb still has to be easy to grab.
const LEAST: f32 = 24.0;
/// The part of the window that a press beside the thumb scrolls by.
const PAGE: f32 = 0.875;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Across,
    Down,
}

struct Thumb {
    /// Where it can be grabbed, and where in there it is seen.
    hold: Live<[f32; 4]>,
    seen: Live<[f32; 4]>,
    ink: Live<Color>,
    /// The height of a bar that is only there when it is needed.
    room: Live<f32>,
    /// The place of the bar at the edge of what it scrolls, while there is something to scroll.
    track: Live<[f32; 4]>,
    is_under: Cell<bool>,
    is_held: Cell<bool>,
}

thread_local! {
    /// The bars of everything that was on screen, by the key of what they scroll.
    static KNOWN: RefCell<HashMap<String, Bars>> = RefCell::default();
}
const MOST: usize = 500;

/// The two bars of something that is scrolled.
#[derive(Clone)]
pub struct Bars(Rc<(Cell<Option<ScrollPos>>, [Thumb; 2])>);

impl Default for Bars {
    fn default() -> Self {
        let thumb = || Thumb {
            hold: Live::new([0.0; 4]),
            seen: Live::new([0.0; 4]),
            ink: Live::new(Color::TRANSPARENT),
            room: Live::new(0.0),
            track: Live::new([0.0; 4]),
            is_under: Cell::new(false),
            is_held: Cell::new(false),
        };
        Self(Rc::new((Cell::new(None), [thumb(), thumb()])))
    }
}

/// Where the thumb begins, and how long it is.
fn thumb(track: f32, offset: f32, most: f32) -> (f32, f32) {
    let long = (track * track / (track + most.max(0.0)).max(1.0)).max(LEAST).min(track);
    let start = if most > 0.0 { (track - long) * (offset / most).clamp(0.0, 1.0) } else { 0.0 };
    (start, long)
}

impl Bars {
    /// For `.on_scroll_offset` of what they belong to.
    pub fn follow(&self, at: ScrollPos) {
        let (last, thumbs) = &*self.0;
        last.set(Some(at));
        for (i, own) in thumbs.iter().enumerate() {
            let (start, long) = thumb(at.viewport[i], at.offset[i], at.max[i]);
            let (seen, slim) = ((long - 2.0 * GAP).max(0.0), BAR - 2.0 * GAP);
            let is_across = i == Way::Across as usize;
            if at.max[i] <= 0.5 {
                // All of it is in view.
                own.hold.set([0.0; 4]);
                own.seen.set([0.0; 4]);
                own.room.set(0.0);
                own.track.set([0.0; 4]);
                continue;
            }
            own.hold.set(if is_across { [start, 0.0, long, BAR] } else { [0.0, start, BAR, long] });
            own.seen.set(if is_across { [GAP, GAP, seen, slim] } else { [GAP, GAP, slim, seen] });
            own.room.set(BAR);
            let [wide, high] = at.viewport;
            own.track.set(if is_across { [0.0, high - BAR, wide, BAR] } else { [wide - BAR, 0.0, BAR, high] });
        }
    }

    /// A bar for what has this key. It lacks its place.
    pub fn bar(&self, t: &Theme, scrolled: &str, way: Way) -> El {
        let axis = way as usize;
        let paint = {
            let (all, rest, busy) = (self.clone(), t.line, t.line_strong);
            move || {
                let own = &all.0.1[axis];
                own.ink.set(if own.is_under.get() || own.is_held.get() { busy } else { rest });
            }
        };
        paint();
        let go = {
            let scrolled = scrolled.to_owned();
            move |tx: &mut Tx, to: f32| match way {
                Way::Across => tx.scroll_to_x(scrolled.clone(), to),
                Way::Down => tx.scroll_to_y(scrolled.clone(), to),
            }
        };
        let along = move |d: &Drag| if way == Way::Across { (d.x, d.dx) } else { (d.y, d.dy) };

        let own = &self.0.1[axis];
        let (all, over, scroll) = (self.clone(), self.clone(), go.clone());
        let (hovers, holds) = (paint.clone(), paint);
        let hold = el()
            .key("thumb")
            .absolute(0.0, 0.0)
            .live_rect(&own.hold)
            .preserve_focus_on_press(true)
            .touch_drags_at_once()
            .on_hover_change_any(move |is_under, tx| {
                tx.live_only();
                over.0.1[axis].is_under.set(is_under);
                hovers();
            })
            .on_drag_any(move |d, tx| {
                tx.live_only();
                let (last, thumbs) = &*all.0;
                thumbs[axis].is_held.set(d.phase != Phase::Up);
                holds();
                let Some(at) = last.get() else { return };
                let (track, most) = (at.viewport[axis], at.max[axis]);
                match d.phase {
                    Phase::Down => d.data = at.offset[axis],
                    Phase::Move => {
                        let room = track - thumb(track, 0.0, most).1;
                        scroll(tx, (d.data + along(d).1 * most / room.max(1.0)).clamp(0.0, most));
                    }
                    Phase::Up => {}
                }
            })
            .child(el().absolute(0.0, 0.0).live_rect(&own.seen).radius(GAP).live_fill(&own.ink));

        let all = self.clone();
        el().a11y_hidden()
            .wheel_scrolls(scrolled)
            .preserve_focus_on_press(true)
            .touch_drags_at_once()
            .on_drag_any(move |d, tx| {
                tx.live_only();
                let again = tx.drag_repeat();
                let Some(at) = all.0.0.get().filter(|_| again || d.phase == Phase::Down) else { return };
                let (track, now, most) = (at.viewport[axis], at.offset[axis], at.max[axis]);
                let (start, long) = thumb(track, now, most);
                let place = along(d).0;
                let page = match place {
                    _ if place < start => -track * PAGE,
                    _ if place > start + long => track * PAGE,
                    _ => return,
                };
                go(tx, (now + page).clamp(0.0, most));
                tx.drag_repeat_after(Duration::from_millis(if again { 50 } else { 250 }));
            })
            .child(hold)
    }

    /// The height a bar needs that comes and goes.
    pub fn room(&self, way: Way) -> &Live<f32> {
        &self.0.1[way as usize].room
    }
}

/// A place in which the content is scrolled up and down, as high as what is left in the
/// column around it.
pub fn scrolled(t: &Theme, key: impl Into<String>, content: El) -> El {
    let key = key.into();
    let inside = col().key(key.clone()).w_full().h_full().scroll(ScrollSpec::default()).child(content);
    beside(t, &key, col().w_full().grow(1.0).min_h(0.0), inside)
}

/// The same, but only as high as the content if that is less.
pub fn fitted(t: &Theme, key: impl Into<String>, content: El) -> El {
    within(t, &key.into(), col().w_full().shrink().min_h(0.0), content)
}

/// Scrolls the content in a column that is as high as the content or as it may be.
pub fn within(t: &Theme, key: &str, place: El, content: El) -> El {
    let inside = col().key(key.to_owned()).w_full().shrink().min_h(0.0).scroll(ScrollSpec::default()).child(content);
    beside(t, key, place, inside)
}

/// Puts what scrolls into its place and a bar at its right edge. `key` is that of what
/// scrolls.
pub fn beside(t: &Theme, key: &str, place: El, scroller: El) -> El {
    // What scrolls only tells when something about it is different, so its bars have to
    // stay the same.
    let bars = KNOWN.with_borrow_mut(|known| {
        if known.len() > MOST {
            known.clear();
        }
        known.entry(key.to_owned()).or_default().clone()
    });
    let own = bars.clone();
    let bar = bars.bar(t, key, Way::Down).key(format!("{key}-bar"));
    let bar = bar.absolute(0.0, 0.0).live_rect(&bars.0.1[Way::Down as usize].track);
    place.child(scroller.on_scroll_offset(move |at| own.follow(at))).child(bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumb_is_as_long_as_the_part_in_view() {
        assert_eq!(thumb(500.0, 0.0, 500.0), (0.0, 250.0));
        assert_eq!(thumb(500.0, 250.0, 500.0), (125.0, 250.0));
        assert_eq!(thumb(500.0, 500.0, 500.0), (250.0, 250.0));
        assert_eq!(thumb(500.0, 0.0, 0.0), (0.0, 500.0));
        // Not too short to grab, and never beyond the end.
        assert_eq!(thumb(500.0, 2e6, 2e6), (500.0 - LEAST, LEAST));
    }
}
