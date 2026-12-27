//! How values are written in the grid.

use std::rc::Rc;

use crate::content::{Cell, Format, MOST_DECIMALS};
use crate::dates;
use crate::lexer::is_formula;
use crate::numbers::{self, fixed, precise, scale, short, trim};
use crate::values::{Plain, Value, day_text, percent, truth_text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Empty,
    Text,
    Number,
    Date,
    Truth,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub text: Rc<str>,
    pub kind: Kind,
}

impl Shown {
    fn new(text: impl Into<Rc<str>>, kind: Kind) -> Self {
        Self { text: text.into(), kind }
    }

    /// Whether it is made of figures.
    pub fn is_numeric(&self) -> bool {
        matches!(self.kind, Kind::Number | Kind::Date)
    }
}

fn round(n: f64, decimals: usize) -> f64 {
    let decimals = decimals as i32;
    scale(numbers::round(precise(scale(n.abs(), decimals), 15)), -decimals).copysign(n) + 0.0
}

/// With no number of decimals chosen, as many as needed and at most two.
fn written(n: f64, decimals: Option<usize>) -> String {
    match decimals {
        _ if n.abs() >= 1e15 => short(n),
        None => numbers::text(round(n, 2)),
        Some(decimals) => fixed(round(n, decimals), decimals),
    }
}

/// With commas between thousands.
pub fn grouped(text: &str) -> String {
    let (whole, rest) = text.split_at(text.find('.').unwrap_or(text.len()));
    let digits = whole.bytes().rev().take_while(u8::is_ascii_digit).count();
    let mut out = String::with_capacity(text.len() + digits / 3);
    for (at, c) in whole.char_indices() {
        let left = whole.len() - at;
        if left < digits && left.is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}

/// Ten digits fit a column of the usual width.
fn general(n: f64) -> String {
    if !n.is_finite() || (n.fract() == 0.0 && n.abs() < 1e15) {
        return numbers::text(n);
    }
    let digits = (n.abs().log10().floor() + 1.0).clamp(10.0, 15.0) as usize;
    short(precise(n, digits))
}

pub fn show(cell: Option<&Cell>, value: &Value) -> Shown {
    let value = match value {
        Ok(value) => value,
        Err(error) => return Shown::new(error.code.text(), Kind::Error),
    };
    let (n, is_date) = match value {
        Plain::Blank => return Shown::default(),
        Plain::Text(text) if text.is_empty() => return Shown::default(),
        Plain::Text(text) => return Shown::new(text.clone(), Kind::Text),
        Plain::Truth(truth) => return Shown::new(truth_text(*truth), Kind::Truth),
        Plain::Number(n) => (*n, false),
        Plain::Day(day) => (*day, true),
    };
    let decimals = cell.and_then(Cell::shown_decimals);
    match cell.and_then(|cell| cell.format) {
        Some(Format::Number) => return Shown::new(grouped(&written(n, decimals)), Kind::Number),
        Some(Format::Percent) => {
            return Shown::new(grouped(&written(percent(n, -1), decimals)) + "%", Kind::Number);
        }
        Some(Format::Date) => {
            if let Some(day) = dates::day_of(n) {
                return Shown::new(dates::show(day), Kind::Date);
            }
        }
        _ => {}
    }
    let kind = if is_date { Kind::Date } else { Kind::Number };
    if !is_date && decimals.is_some() {
        return Shown::new(written(n, decimals), kind);
    }
    // Without a format, what was typed stays as it was typed: 1,200 or 24 Dec 1923.
    match cell.map(Cell::text) {
        Some(typed) if !typed.is_empty() && !is_formula(typed) => Shown::new(trim(typed), kind),
        _ if is_date => Shown::new(day_text(n), kind),
        _ => Shown::new(general(n), kind),
    }
}

impl Cell {
    /// How many decimals somebody chose. Another version may have stored more than there are here.
    pub fn shown_decimals(&self) -> Option<usize> {
        let other = || Some(self.other("decimals")?.as_f64()?.floor().clamp(0.0, f64::from(MOST_DECIMALS)) as usize);
        self.decimals.map(usize::from).or_else(other)
    }
}

/// A sum or an average for the line below the grid.
pub fn show_figure(n: f64) -> String {
    grouped(&written(n, None))
}

/// How many decimals a shown number has.
pub fn decimals_of(text: &str) -> usize {
    let number = text.strip_suffix('%').unwrap_or(text);
    let decimals = number.bytes().rev().take_while(u8::is_ascii_digit).count();
    if number[..number.len() - decimals].ends_with('.') { decimals } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_kept_apart() {
        let texts = ["1", "123", "1234", "-1234567.8912", "-123", "1E+21", "1.5E+300"].map(grouped);
        assert_eq!(texts, ["1", "123", "1,234", "-1,234,567.8912", "-123", "1E+21", "1.5E+300"]);
    }

    #[test]
    fn results_are_as_long_as_a_column_is_wide() {
        let texts = [1.0 / 3.0, 1e15 / 7.0, 0.1 + 0.2, 1e21, -0.0, 1234567.891, f64::INFINITY].map(general);
        assert_eq!(texts, ["0.3333333333", "142857142857143", "0.3", "1E+21", "0", "1234567.891", "Infinity"]);
        assert_eq!(
            [show_figure(1234.567), show_figure(-0.001), show_figure(2e15)],
            ["1,234.57", "0", "2,000,000,000,000,000"]
        );
        assert_eq!(["1.50", "12%", "1.5%", "7", "Mai.7"].map(decimals_of), [2, 0, 1, 0, 1]);
    }
}
