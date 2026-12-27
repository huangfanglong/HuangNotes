//! A knob on a line, for a number between two others.

use std::rc::Rc;

use rune::{Color, Cursor, Drag, El, Key, KeyEvent, Phase, Tx, el, row};

use crate::Window;
use crate::theme::Theme;

#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

impl Range {
    fn at(self, share: f32) -> f32 {
        let steps = (share * (self.max - self.min) / self.step).round();
        // Counted from the smallest value, so that nothing adds up to 1.3500001.
        ((self.min + steps * self.step) * 1000.0).round().clamp(self.min * 1000.0, self.max * 1000.0) / 1000.0
    }
}

/// `change` hears every value on the way, and `true` with the one that is meant.
pub fn slider(
    t: &Theme,
    key: impl Into<String>,
    label: &str,
    range: Range,
    now: f32,
    words: &str,
    change: impl Fn(&mut Window, f32, bool, &mut Tx) + 'static,
) -> El {
    const KNOB: f32 = 16.0;
    let share = ((now - range.min) / (range.max - range.min).max(f32::EPSILON)).clamp(0.0, 1.0);
    let change = Rc::new(change);
    let by_key = change.clone();
    let track = |color: Color| el().h(4.0).radius(2.0).fill(color);
    row()
        .key(key.into())
        .role("slider")
        .label(label.to_owned())
        .a11y_value(words.to_owned())
        .range_value(f64::from(now), f64::from(range.min), f64::from(range.max))
        .focusable(true)
        .w_full()
        .shrink()
        .h(20.0)
        .items_center()
        .cursor(Cursor::Pointer)
        .child(track(t.accent).grow(share.max(0.0001)))
        .child(el().size(KNOB, KNOB).radius(KNOB / 2.0).fill(t.accent).hover_brightness(1.1))
        .child(track(t.line_strong).grow((1.0 - share).max(0.0001)))
        .on_drag(move |w: &mut Window, drag: &mut Drag, tx: &mut Tx| {
            let value = range.at((drag.x - KNOB / 2.0) / (drag.w - KNOB).max(1.0));
            change(w, value, drag.phase == Phase::Up, tx);
        })
        .on_key(move |w: &mut Window, event: &KeyEvent, tx: &mut Tx| {
            let far = ((range.max - range.min) / 10.0).max(range.step);
            let to = match event.key {
                Key::Left | Key::Down => now - range.step,
                Key::Right | Key::Up => now + range.step,
                Key::PageDown => now - far,
                Key::PageUp => now + far,
                Key::Home => range.min,
                Key::End => range.max,
                _ => return false,
            };
            by_key(w, range.at((to - range.min) / (range.max - range.min)), true, tx);
            true
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_moves_in_steps() {
        let range = Range { min: 1.3, max: 2.2, step: 0.05 };
        assert_eq!([range.at(0.0), range.at(0.057), range.at(0.5), range.at(1.0)], [1.3, 1.35, 1.75, 2.2]);
        assert_eq!(range.at(7.0), 2.2);
    }
}
