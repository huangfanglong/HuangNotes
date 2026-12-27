//! One family of greys with a trace of the accent in it, and one accent. Nothing
//! is pure white or black, and no area larger than a button is coloured. DESIGN.md
//! says what each of them is for; the test below checks every pair of text and ground.

use rune::{Color, Shadow, oklch, oklcha};
use serde::{Deserialize, Serialize};

/// The one colour of the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Pine,
    Slate,
    Ink,
    Mulberry,
    Graphite,
}

impl Accent {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Pine, "Pine"),
        (Self::Slate, "Slate"),
        (Self::Ink, "Ink blue"),
        (Self::Mulberry, "Mulberry"),
        (Self::Graphite, "Graphite"),
    ];

    #[allow(clippy::approx_constant)] // 0.318 is a lightness.
    /// Hue of the greys, then accent, tint, the main button, the same under the pointer, and its text.
    fn values(self, dark: bool) -> (f32, [[f32; 3]; 5]) {
        match (self, dark) {
            (Self::Pine, false) => (
                168.0,
                [
                    [0.42, 0.058, 170.0],
                    [0.91, 0.0145, 168.0],
                    [0.415, 0.052, 170.0],
                    [0.37, 0.05, 170.0],
                    [0.975, 0.006, 168.0],
                ],
            ),
            (Self::Ink, false) => (
                262.0,
                [
                    [0.41, 0.068, 264.0],
                    [0.91, 0.014, 262.0],
                    [0.4, 0.06, 264.0],
                    [0.355, 0.058, 264.0],
                    [0.975, 0.005, 262.0],
                ],
            ),
            (Self::Mulberry, false) => (
                345.0,
                [
                    [0.42, 0.082, 350.0],
                    [0.912, 0.014, 348.0],
                    [0.41, 0.072, 350.0],
                    [0.365, 0.07, 350.0],
                    [0.975, 0.005, 345.0],
                ],
            ),
            (Self::Slate, false) => (
                222.0,
                [
                    [0.425, 0.046, 225.0],
                    [0.91, 0.0125, 222.0],
                    [0.415, 0.042, 225.0],
                    [0.37, 0.04, 225.0],
                    [0.975, 0.005, 222.0],
                ],
            ),
            (Self::Graphite, false) => (
                260.0,
                [
                    [0.36, 0.014, 260.0],
                    [0.905, 0.007, 260.0],
                    [0.36, 0.014, 260.0],
                    [0.31, 0.014, 260.0],
                    [0.975, 0.003, 260.0],
                ],
            ),
            (Self::Pine, true) => (
                168.0,
                [
                    [0.79, 0.052, 170.0],
                    [0.318, 0.018, 170.0],
                    [0.445, 0.048, 170.0],
                    [0.49, 0.05, 170.0],
                    [0.965, 0.008, 168.0],
                ],
            ),
            (Self::Ink, true) => (
                262.0,
                [
                    [0.78, 0.056, 264.0],
                    [0.32, 0.022, 264.0],
                    [0.445, 0.058, 264.0],
                    [0.49, 0.06, 264.0],
                    [0.965, 0.007, 262.0],
                ],
            ),
            (Self::Mulberry, true) => (
                345.0,
                [
                    [0.79, 0.064, 350.0],
                    [0.32, 0.022, 350.0],
                    [0.445, 0.066, 350.0],
                    [0.49, 0.068, 350.0],
                    [0.965, 0.007, 345.0],
                ],
            ),
            (Self::Slate, true) => (
                222.0,
                [
                    [0.785, 0.04, 225.0],
                    [0.32, 0.02, 225.0],
                    [0.445, 0.038, 225.0],
                    [0.49, 0.04, 225.0],
                    [0.965, 0.006, 222.0],
                ],
            ),
            (Self::Graphite, true) => (
                260.0,
                [
                    [0.82, 0.008, 260.0],
                    [0.33, 0.01, 260.0],
                    [0.45, 0.012, 260.0],
                    [0.495, 0.012, 260.0],
                    [0.965, 0.003, 260.0],
                ],
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub accent_name: Accent,
    /// The frame: tools, tree and tabs, and what is under the pointer there.
    pub side: Color,
    pub side_over: Color,
    pub side_line: Color,
    /// The open note in the tree.
    pub label: Color,
    /// What is written on, and dialogs.
    pub page: Color,
    /// Side panel, and what is under the pointer on the page.
    pub panel: Color,
    /// Pressed, tracks, quiet fills.
    pub well: Color,
    pub line: Color,
    pub line_strong: Color,
    pub ink: Color,
    pub ink_2: Color,
    pub ink_3: Color,
    pub veil: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub good_tint: Color,
    pub bad_tint: Color,
    /// The button that closes the window, under the pointer.
    pub leave: Color,
    pub leave_ink: Color,
    /// Highlighters, in the order in which notes store them, from 1.
    pub marks: [Color; 4],
    /// Links, focus, carets and marks on the page.
    pub accent: Color,
    /// Selections and quiet fills.
    pub tint: Color,
    /// The main button and its text.
    pub solid: Color,
    pub solid_over: Color,
    pub solid_ink: Color,
}

impl Theme {
    pub fn new(dark: bool, name: Accent) -> Self {
        let (h, own) = name.values(dark);
        let [accent, tint, solid, solid_over, solid_ink] = own.map(|[l, c, h]| oklch(l, c, h));
        let grey = |l: f32, c: f32| oklch(l, c, h);
        let marks = |l: f32, all: [[f32; 2]; 4]| all.map(|[c, h]| oklch(l, c, h));
        if dark {
            Self {
                dark,
                accent_name: name,
                side: grey(0.196, 0.004),
                side_over: grey(0.242, 0.0055),
                side_line: grey(0.272, 0.006),
                label: grey(0.292, 0.007),
                page: grey(0.226, 0.004),
                panel: grey(0.252, 0.005),
                well: grey(0.284, 0.006),
                line: grey(0.316, 0.006),
                line_strong: grey(0.435, 0.009),
                ink: grey(0.872, 0.005),
                ink_2: grey(0.745, 0.006),
                ink_3: grey(0.662, 0.008),
                veil: oklcha(0.1, 0.005, h, 0.55),
                good: oklch(0.77, 0.075, 155.0),
                warn: oklch(0.79, 0.075, 65.0),
                bad: oklch(0.74, 0.105, 25.0),
                good_tint: oklch(0.305, 0.03, 155.0),
                bad_tint: oklch(0.305, 0.038, 25.0),
                leave: oklch(0.52, 0.15, 26.0),
                leave_ink: oklch(0.98, 0.005, 26.0),
                marks: marks(0.4, [[0.035, 160.0], [0.037, 240.0], [0.042, 5.0], [0.038, 60.0]]),
                accent,
                tint,
                solid,
                solid_over,
                solid_ink,
            }
        } else {
            Self {
                dark,
                accent_name: name,
                side: grey(0.917, 0.0045),
                side_over: grey(0.887, 0.006),
                side_line: grey(0.855, 0.007),
                label: grey(0.976, 0.002),
                page: grey(0.966, 0.0024),
                panel: grey(0.942, 0.0036),
                well: grey(0.914, 0.005),
                line: grey(0.876, 0.006),
                line_strong: grey(0.77, 0.009),
                ink: grey(0.265, 0.009),
                ink_2: grey(0.41, 0.01),
                ink_3: grey(0.483, 0.01),
                veil: oklcha(0.3, 0.012, h, 0.34),
                good: oklch(0.45, 0.07, 155.0),
                warn: oklch(0.49, 0.08, 55.0),
                bad: oklch(0.47, 0.12, 25.0),
                good_tint: oklch(0.925, 0.025, 155.0),
                bad_tint: oklch(0.93, 0.02, 25.0),
                leave: oklch(0.52, 0.15, 26.0),
                leave_ink: oklch(0.98, 0.005, 26.0),
                marks: marks(0.885, [[0.035, 160.0], [0.032, 235.0], [0.035, 5.0], [0.038, 60.0]]),
                accent,
                tint,
                solid,
                solid_over,
                solid_ink,
            }
        }
    }

    /// Under what floats: menus, dialogs and the bar above a selection.
    pub fn shadow(&self) -> [Shadow; 2] {
        let layer = |y, blur, spread, color| Shadow { y, blur, spread, color, ..Shadow::default() };
        if self.dark {
            [layer(1.0, 2.0, 0.0, oklcha(0.0, 0.0, 0.0, 0.3)), layer(12.0, 34.0, -8.0, oklcha(0.0, 0.0, 0.0, 0.55))]
        } else {
            let (h, _) = self.accent_name.values(false);
            [layer(1.0, 2.0, 0.0, oklcha(0.25, 0.02, h, 0.07)), layer(10.0, 30.0, -8.0, oklcha(0.25, 0.02, h, 0.2))]
        }
    }

    /// The ground of selected words.
    pub fn selection(&self) -> Color {
        self.page.mix(self.accent, 0.26)
    }
}

/// Book cloths, for covers without a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cloth {
    Pine,
    Ink,
    Oxblood,
    Mulberry,
    Umber,
    /// Also for a book without a colour.
    #[default]
    Slate,
    Sage,
    Clay,
    Linen,
}

impl Cloth {
    pub const ALL: [(Self, &'static str, &'static str); 9] = [
        (Self::Pine, "pine", "Pine"),
        (Self::Ink, "ink", "Ink blue"),
        (Self::Oxblood, "oxblood", "Oxblood"),
        (Self::Mulberry, "mulberry", "Mulberry"),
        (Self::Umber, "umber", "Umber"),
        (Self::Slate, "slate", "Slate"),
        (Self::Sage, "sage", "Sage"),
        (Self::Clay, "clay", "Clay"),
        (Self::Linen, "linen", "Linen"),
    ];

    pub fn read(name: Option<&str>) -> Self {
        Self::ALL.iter().find(|(_, known, _)| Some(*known) == name).map_or_else(Self::default, |(cloth, ..)| *cloth)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(cloth, ..)| *cloth == self).map_or("slate", |(_, name, _)| name)
    }

    /// The cover, and what is printed on it.
    pub fn cover(self) -> (Color, Color) {
        let (cloth, ink) = match self {
            Self::Pine => ([0.405, 0.038, 168.0], [0.93, 0.012, 160.0]),
            Self::Ink => ([0.375, 0.045, 262.0], [0.93, 0.01, 262.0]),
            Self::Oxblood => ([0.395, 0.062, 20.0], [0.93, 0.012, 30.0]),
            Self::Mulberry => ([0.4, 0.045, 345.0], [0.935, 0.01, 345.0]),
            Self::Umber => ([0.415, 0.03, 52.0], [0.93, 0.012, 65.0]),
            Self::Slate => ([0.455, 0.02, 235.0], [0.95, 0.006, 235.0]),
            Self::Sage => ([0.71, 0.028, 150.0], [0.27, 0.02, 155.0]),
            Self::Clay => ([0.715, 0.036, 32.0], [0.275, 0.024, 28.0]),
            Self::Linen => ([0.825, 0.009, 70.0], [0.285, 0.01, 60.0]),
        };
        (oklch(cloth[0], cloth[1], cloth[2]), oklch(ink[0], ink[1], ink[2]))
    }

    /// The same colour as a line or a dot on the page.
    pub fn mark(self, dark: bool) -> Color {
        let [l, c, h] = match (self, dark) {
            (Self::Pine, false) => [0.52, 0.05, 168.0],
            (Self::Ink, false) => [0.51, 0.06, 262.0],
            (Self::Oxblood, false) => [0.52, 0.08, 22.0],
            (Self::Mulberry, false) => [0.52, 0.06, 345.0],
            (Self::Umber, false) => [0.52, 0.045, 52.0],
            (Self::Slate, false) => [0.52, 0.03, 235.0],
            (Self::Sage, false) => [0.55, 0.04, 150.0],
            (Self::Clay, false) => [0.55, 0.055, 32.0],
            (Self::Linen, false) => [0.55, 0.014, 70.0],
            (Self::Pine, true) => [0.71, 0.05, 168.0],
            (Self::Ink, true) => [0.71, 0.06, 262.0],
            (Self::Oxblood, true) => [0.7, 0.075, 22.0],
            (Self::Mulberry, true) => [0.71, 0.06, 345.0],
            (Self::Umber, true) => [0.7, 0.045, 52.0],
            (Self::Slate, true) => [0.71, 0.03, 235.0],
            (Self::Sage, true) => [0.77, 0.035, 150.0],
            (Self::Clay, true) => [0.76, 0.045, 32.0],
            (Self::Linen, true) => [0.8, 0.012, 70.0],
        };
        oklch(l, c, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far two colours are apart, as WCAG counts. `Color` holds linear light.
    fn contrast(a: Color, b: Color) -> f32 {
        let light = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b + 0.05;
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_text_can_be_read_on_its_ground() {
        for dark in [false, true] {
            for (accent, _) in Accent::ALL {
                let t = Theme::new(dark, accent);
                let mut pairs = Vec::new();
                for ground in [t.page, t.panel, t.side, t.label, t.well, t.side_over] {
                    pairs.extend([(t.ink, ground), (t.ink_2, ground)]);
                }
                pairs.extend([(t.ink_3, t.page), (t.ink_3, t.panel), (t.ink_3, t.side)]);
                pairs.extend([(t.accent, t.page), (t.accent, t.panel), (t.accent, t.tint), (t.ink, t.tint)]);
                pairs.extend([(t.solid_ink, t.solid), (t.solid_ink, t.solid_over), (t.leave_ink, t.leave)]);
                pairs.extend([
                    (t.bad, t.page),
                    (t.bad, t.bad_tint),
                    (t.good, t.page),
                    (t.warn, t.page),
                    (t.page, t.ink),
                    (t.page, t.bad),
                ]);
                pairs.extend(t.marks.map(|mark| (t.ink, mark)));
                for (at, (text, ground)) in pairs.into_iter().enumerate() {
                    let found = contrast(text, ground);
                    assert!(found >= 4.5, "{accent:?}, dark: {dark}, pair {at}: only {found:.2}");
                }
            }
        }
        for (cloth, name, _) in Cloth::ALL {
            let (ground, ink) = cloth.cover();
            assert!(contrast(ink, ground) >= 4.5, "{name}");
        }
    }

    #[test]
    fn a_book_without_a_known_colour_is_bound_in_slate() {
        assert_eq!(
            (Cloth::read(None), Cloth::read(Some("neon")), Cloth::read(Some("clay"))),
            (Cloth::Slate, Cloth::Slate, Cloth::Clay)
        );
    }
}
