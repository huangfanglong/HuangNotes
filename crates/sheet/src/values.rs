//! What a cell can hold once it is worked out, and how one kind turns into another.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::rc::Rc;

use crate::numbers::{self, scale, short, trim, units};
use crate::{collate, dates};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    Reference,
    Name,
    Value,
    Division,
    Missing,
    Circle,
}

impl ErrorCode {
    pub const ALL: [Self; 6] = [Self::Reference, Self::Name, Self::Value, Self::Division, Self::Missing, Self::Circle];

    pub fn text(self) -> &'static str {
        match self {
            Self::Reference => "#REF!",
            Self::Name => "#NAME?",
            Self::Value => "#VALUE!",
            Self::Division => "#DIV/0!",
            Self::Missing => "#N/A",
            Self::Circle => "#CYCLE!",
        }
    }
}

/// What a cell shows if its formula gives no result, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellError {
    pub code: ErrorCode,
    pub reason: Cow<'static, str>,
}

impl CellError {
    pub fn new(code: ErrorCode, reason: impl Into<Cow<'static, str>>) -> Self {
        Self { code, reason: reason.into() }
    }

    /// Of a kind that says enough by itself.
    pub fn known(code: ErrorCode) -> Self {
        Self::new(
            code,
            match code {
                ErrorCode::Reference => "The formula points at a cell that is gone.",
                ErrorCode::Name => "The formula uses a name that isn't known.",
                ErrorCode::Value => "The formula contains an error.",
                ErrorCode::Division => "The formula divides by zero or by an empty cell.",
                ErrorCode::Missing => "Nothing matches what the formula looks for.",
                ErrorCode::Circle => "The formula depends on its own result.",
            },
        )
    }
}

pub fn wrong(reason: impl Into<Cow<'static, str>>) -> CellError {
    CellError::new(ErrorCode::Value, reason)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plain {
    /// An empty cell.
    Blank,
    Number(f64),
    Text(Rc<str>),
    Truth(bool),
    /// A date is a number that remembers it is one, so sums of days show as dates.
    Day(f64),
}

pub type Value = Result<Plain, CellError>;

impl From<f64> for Plain {
    fn from(n: f64) -> Self {
        Self::Number(n)
    }
}
impl From<bool> for Plain {
    fn from(truth: bool) -> Self {
        Self::Truth(truth)
    }
}
impl From<&str> for Plain {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}
impl From<String> for Plain {
    fn from(text: String) -> Self {
        Self::Text(text.into())
    }
}

/// The longest text that can be a number or a date. Longer ones are prose, which is the
/// bulk of a writer's sheet.
const LONGEST: usize = 40;

/// What a typed text that isn't a formula stands for.
pub fn read_literal(text: &str) -> Plain {
    if text.is_empty() {
        return Plain::Blank;
    }
    // As in Excel, a leading apostrophe keeps the rest as text.
    if let Some(rest) = text.strip_prefix('\'') {
        return rest.into();
    }
    let t = trim(text);
    if units(t) > LONGEST {
        return text.into();
    }
    if let Some(n) = numbers::parse(t) {
        return n.into();
    }
    if let Some(day) = dates::parse(t) {
        return Plain::Day(day as f64);
    }
    match () {
        () if t.eq_ignore_ascii_case("true") => true.into(),
        () if t.eq_ignore_ascii_case("false") => false.into(),
        () => text.into(),
    }
}

impl Plain {
    /// A number, or a day as one.
    pub fn numeric(&self) -> Option<f64> {
        match self {
            Self::Number(n) | Self::Day(n) => Some(*n),
            _ => None,
        }
    }

    pub fn to_number(&self) -> Result<f64, CellError> {
        match self {
            Self::Number(n) | Self::Day(n) => Ok(*n),
            Self::Blank => Ok(0.0),
            Self::Truth(truth) => Ok(f64::from(u8::from(*truth))),
            Self::Text(text) => read_literal(text).numeric().ok_or_else(|| {
                let start = numbers::head(text, LONGEST);
                let more = if start.len() < text.len() { "…" } else { "" };
                wrong(format!("“{start}{more}” is text where a number is needed."))
            }),
        }
    }

    pub fn to_text(&self) -> Rc<str> {
        match self {
            Self::Text(text) => text.clone(),
            Self::Blank => "".into(),
            Self::Number(n) => short(*n).into(),
            Self::Day(day) => day_text(*day).into(),
            Self::Truth(truth) => truth_text(*truth).into(),
        }
    }

    pub fn to_truth(&self) -> Result<bool, CellError> {
        match self {
            Self::Truth(truth) => Ok(*truth),
            Self::Text(text) => match trim(text) {
                word if word.eq_ignore_ascii_case("true") => Ok(true),
                word if word.eq_ignore_ascii_case("false") => Ok(false),
                _ => Err(wrong("Text stands where TRUE or FALSE is needed.")),
            },
            _ => Ok(self.to_number()? != 0.0),
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Self::Text(_) => 1,
            Self::Truth(_) => 2,
            _ => 0,
        }
    }

    pub fn same_kind(&self, other: &Self) -> bool {
        *self != Self::Blank && *other != Self::Blank && self.rank() == other.rank()
    }

    /// Numbers come before text and text before TRUE and FALSE. An empty cell is the
    /// least of whatever it is compared with.
    pub fn compare(&self, other: &Self) -> Ordering {
        let blank_as = |other: &Self| -> Self {
            match other {
                Self::Text(_) => "".into(),
                Self::Truth(_) => false.into(),
                _ => 0.0.into(),
            }
        };
        match (self, other) {
            (Self::Blank, Self::Blank) => Ordering::Equal,
            (Self::Blank, _) => blank_as(other).compare(other),
            (_, Self::Blank) => self.compare(&blank_as(self)),
            (Self::Text(a), Self::Text(b)) => collate::compare(a, b),
            (Self::Truth(a), Self::Truth(b)) => a.cmp(b),
            (Self::Number(a) | Self::Day(a), Self::Number(b) | Self::Day(b)) => {
                a.partial_cmp(b).unwrap_or(Ordering::Equal)
            }
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

pub fn truth_text(truth: bool) -> &'static str {
    if truth { "TRUE" } else { "FALSE" }
}

pub fn day_text(serial: f64) -> String {
    dates::day_of(serial).map_or_else(|| short(serial), dates::show)
}

pub fn finite(n: f64) -> Result<f64, CellError> {
    if n.is_finite() { Ok(n + 0.0) } else { Err(wrong("The result is too large or isn't a number.")) }
}

/// So many hundredths of it.
pub fn percent(n: f64, times: i32) -> f64 {
    scale(n, -2 * times)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_texts_become_values() {
        let kinds = ["", "'5", " 12 ", "24 Dec 1923", "true", " FALSE", "Mai", "5/6/2026"].map(read_literal);
        let expected = [
            Plain::Blank,
            "5".into(),
            12.0.into(),
            Plain::Day(8759.0),
            true.into(),
            false.into(),
            "Mai".into(),
            "5/6/2026".into(),
        ];
        assert_eq!(kinds, expected);
        assert_eq!(read_literal(&"1".repeat(41)), "1".repeat(41).into());
    }

    #[test]
    fn values_have_an_order() {
        let list: [Plain; 6] = [(-1.0).into(), Plain::Day(5.0), 7.0.into(), "10".into(), "a".into(), true.into()];
        assert!(list.windows(2).all(|pair| pair[0].compare(&pair[1]).is_lt()));
        assert!(Plain::Blank.compare(&"".into()).is_eq() && Plain::Blank.compare(&0.0.into()).is_eq());
        assert!(Plain::Blank.compare(&"a".into()).is_lt() && Plain::from(-1.0).compare(&Plain::Blank).is_lt());
    }
}
