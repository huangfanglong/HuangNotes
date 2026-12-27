//! The type of the cells, and how wide texts are in it.

use huangnotes_base::fonts::{NORMAL, STRONG, T2, numeral};
use rune::tok::TextStyle;

use crate::geometry::ROW;

/// A line is as high as a row without the line that is drawn below it.
pub const fn style(is_bold: bool) -> TextStyle {
    TextStyle { line_height: ROW - 1.0, ..numeral(T2, if is_bold { STRONG } else { NORMAL }) }
}

pub fn width(text: &str, is_bold: bool) -> f32 {
    rune::text::measure(text, &[], style(is_bold), None).0
}
