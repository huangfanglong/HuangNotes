//! Functions that look for cells: conditions such as ">=10", and lookups.

use std::cmp::Ordering;
use std::rc::Rc;

use unicode_normalization::UnicodeNormalization;

use crate::address::{MAX_COLUMNS, MAX_ROWS, Position, Range};
use crate::collate::same;
use crate::evaluate::{Node, Scope};
use crate::functions::{number, whole};
use crate::values::{CellError, ErrorCode, Plain, Value, finite, read_literal, wrong};

fn range(node: &Node) -> Result<Range, CellError> {
    match node {
        Node::Range(range) => Ok(*range),
        _ => Err(wrong("The function needs a range such as A1:A9 here.")),
    }
}

/// Whole rows and columns end where the sheet does.
fn clip(r: Range, scope: &dyn Scope) -> Range {
    Range {
        bottom: if r.bottom == MAX_ROWS - 1 { r.top.max(scope.rows() - 1) } else { r.bottom },
        right: if r.right == MAX_COLUMNS - 1 { r.left.max(scope.columns() - 1) } else { r.right },
        ..r
    }
}

/// A part of a pattern: a letter, or what stands for others.
#[derive(Debug, PartialEq)]
enum Piece {
    Letter(char),
    One,
    Any,
}

/// Without the difference between capitals and small letters.
fn fold(c: char) -> char {
    let mut large = c.to_uppercase();
    let large = if large.len() == 1 { large.next().unwrap_or(c) } else { c };
    let mut small = large.to_lowercase();
    if small.len() == 1 { small.next().unwrap_or(c) } else { large }
}

/// `*` stands for any text, `?` for one character, and `~` takes that meaning away.
fn pattern(text: &str) -> Option<Vec<Piece>> {
    let is_sign = |c: &char| matches!(c, '*' | '?' | '~');
    if !text.contains(|c| is_sign(&c)) {
        return None;
    }
    let mut chars = text.nfc().peekable();
    let mut pieces = Vec::new();
    while let Some(c) = chars.next() {
        pieces.push(match c {
            '*' => Piece::Any,
            '?' => Piece::One,
            '~' => Piece::Letter(fold(chars.next_if(|next| is_sign(next)).unwrap_or(c))),
            _ => Piece::Letter(fold(c)),
        });
    }
    Some(pieces)
}

fn fits(pieces: &[Piece], text: &str) -> bool {
    let letters: Vec<char> = text.nfc().map(fold).collect();
    let (mut at, mut piece) = (0, 0);
    // Where to go on from if the text behind the last star turns out not to fit.
    let mut star: Option<(usize, usize)> = None;
    while at < letters.len() {
        match pieces.get(piece) {
            Some(Piece::Any) => {
                star = Some((piece + 1, at));
                piece += 1;
            }
            Some(Piece::One) => (at, piece) = (at + 1, piece + 1),
            Some(Piece::Letter(c)) if *c == letters[at] => (at, piece) = (at + 1, piece + 1),
            _ => {
                let Some((behind, from)) = star else { return false };
                star = Some((behind, from + 1));
                (at, piece) = (from + 1, behind);
            }
        }
    }
    pieces[piece..].iter().all(|piece| *piece == Piece::Any)
}

/// What a cell has to be.
enum Test {
    Blank,
    Pattern(Vec<Piece>),
    Text(Rc<str>),
    Equal(Plain),
    Compared(fn(Ordering) -> bool, Plain),
    Not(Box<Test>),
}

impl Test {
    fn equal(wanted: &Plain, wildcards: bool) -> Self {
        match wanted {
            Plain::Text(text) => match pattern(text).filter(|_| wildcards) {
                Some(pieces) => Self::Pattern(pieces),
                None => Self::Text(text.clone()),
            },
            _ => Self::Equal(wanted.clone()),
        }
    }

    /// Reads the condition of COUNTIF and its relatives.
    fn condition(wanted: &Plain) -> Self {
        let text = match wanted {
            Plain::Text(text) => text,
            Plain::Blank => return Self::Equal(0.0.into()),
            _ => return Self::equal(wanted, false),
        };
        type Holds = fn(Ordering) -> bool;
        let operators: [(&str, Option<Holds>); 6] = [
            ("<=", Some(Ordering::is_le)),
            (">=", Some(Ordering::is_ge)),
            ("<>", None),
            ("<", Some(Ordering::is_lt)),
            (">", Some(Ordering::is_gt)),
            ("=", None),
        ];
        let found = operators.into_iter().find_map(|(sign, holds)| Some((sign, holds, text.strip_prefix(sign)?)));
        let (sign, holds, rest) = found.unwrap_or(("", None, text));
        let operand = read_literal(rest);
        if let Some(holds) = holds {
            return Self::Compared(holds, operand);
        }
        let same = if operand == Plain::Blank { Self::Blank } else { Self::equal(&operand, true) };
        if sign == "<>" { Self::Not(Box::new(same)) } else { same }
    }

    fn holds(&self, value: &Value) -> bool {
        if let Self::Not(test) = self {
            return !test.holds(value);
        }
        let Ok(value) = value else { return false };
        match (self, value) {
            (Self::Blank, Plain::Blank) => true,
            (Self::Blank, Plain::Text(text)) => text.is_empty(),
            (Self::Pattern(pieces), Plain::Text(text)) => fits(pieces, text),
            (Self::Text(wanted), Plain::Text(text)) => same(text, wanted),
            (Self::Equal(wanted), _) => value.same_kind(wanted) && value.compare(wanted).is_eq(),
            (Self::Compared(holds, operand), _) => value.same_kind(operand) && holds(value.compare(operand)),
            _ => false,
        }
    }
}

pub fn count_if(args: &[Node], scope: &dyn Scope) -> Value {
    let area = clip(range(&args[0])?, scope);
    let test = Test::condition(&args[1].evaluate(scope)?);
    let (mut seen, mut count) = (0, 0);
    scope.each(area, &mut |value, _| {
        seen += 1;
        count += i64::from(test.holds(value));
        Ok(())
    })?;
    if test.holds(&Ok(Plain::Blank)) {
        count += i64::from(area.height()) * i64::from(area.width()) - seen;
    }
    Ok((count as f64).into())
}

/// The sum of what stands beside the cells that meet the condition, how many these are,
/// and whether all are dates.
fn matching(args: &[Node], scope: &dyn Scope) -> Result<(f64, u32, bool), CellError> {
    let tested = clip(range(&args[0])?, scope);
    let test = Test::condition(&args[1].evaluate(scope)?);
    let added = args.get(2).map_or(Ok(tested), range)?;
    let (mut sum, mut count, mut dates) = (0.0, 0, 0);
    scope.each(added, &mut |value, at| {
        if value.as_ref().is_ok_and(|value| value.numeric().is_none()) {
            return Ok(());
        }
        let beside = Position::new(tested.top + at.row - added.top, tested.left + at.col - added.left);
        if test.holds(&scope.value(beside)) {
            let value = value.as_ref().map_err(Clone::clone)?;
            sum += value.to_number()?;
            count += 1;
            dates += u32::from(matches!(value, Plain::Day(_)));
        }
        Ok(())
    })?;
    Ok((sum, count, dates == count))
}

pub fn sum_if(args: &[Node], scope: &dyn Scope) -> Value {
    finite(matching(args, scope)?.0).map(Plain::from)
}

pub fn average_if(args: &[Node], scope: &dyn Scope) -> Value {
    let (sum, count, dates) = matching(args, scope)?;
    match count {
        0 => Err(CellError::known(ErrorCode::Division)),
        _ if dates => Ok(Plain::Day(sum / f64::from(count))),
        _ => finite(sum / f64::from(count)).map(Plain::from),
    }
}

/// A single row or column.
struct Line<'a> {
    scope: &'a dyn Scope,
    start: Position,
    down: bool,
    length: i32,
}

impl<'a> Line<'a> {
    fn new(area: Range, scope: &'a dyn Scope) -> Result<Self, CellError> {
        let area = clip(area, scope);
        let start = area.start();
        match () {
            () if area.left == area.right => Ok(Self { scope, start, down: true, length: area.height() }),
            () if area.top == area.bottom => Ok(Self { scope, start, down: false, length: area.width() }),
            () => Err(wrong("The lookup needs a single row or column to look in.")),
        }
    }

    fn at(&self, i: i32) -> Value {
        let Position { row, col } = self.start;
        self.scope.value(if self.down { Position::new(row + i, col) } else { Position::new(row, col + i) })
    }

    fn places(&self, backwards: bool) -> impl Iterator<Item = i32> + use<> {
        let length = self.length;
        (0..length).map(move |n| if backwards { length - 1 - n } else { n })
    }

    fn find(&self, test: &Test, backwards: bool) -> Option<i32> {
        self.places(backwards).find(|i| test.holds(&self.at(*i)))
    }

    /// The largest value that isn't above the wanted one, or the smallest that isn't below.
    fn nearest(&self, wanted: &Plain, below: bool, backwards: bool) -> Option<i32> {
        let beyond = |order: Ordering| if below { order.is_gt() } else { order.is_lt() };
        let mut best: Option<(i32, Plain)> = None;
        for i in self.places(backwards) {
            let Ok(value) = self.at(i) else { continue };
            if !value.same_kind(wanted) || beyond(value.compare(wanted)) {
                continue;
            }
            if best.as_ref().is_none_or(|(_, best)| beyond(value.compare(best))) {
                best = Some((i, value));
            }
        }
        best.map(|(i, _)| i)
    }
}

fn nothing() -> CellError {
    CellError::known(ErrorCode::Missing)
}

pub fn vlookup(args: &[Node], scope: &dyn Scope) -> Value {
    let wanted = args[0].evaluate(scope)?;
    let table = range(&args[1])?;
    let col = whole(args, 2, scope)?;
    if col < 1 {
        return Err(wrong("Columns of the table count from 1."));
    }
    if col > i64::from(table.width()) {
        return Err(CellError::new(ErrorCode::Reference, "The table has fewer columns than the formula asks for."));
    }
    let near = args.get(3).map_or(Ok(true), |near| near.evaluate(scope)?.to_truth())?;
    let first = Line::new(Range { right: table.left, ..table }, scope)?;
    let found = if near { first.nearest(&wanted, true, true) } else { first.find(&Test::equal(&wanted, true), false) };
    scope.value(Position::new(table.top + found.ok_or_else(nothing)?, table.left + col as i32 - 1))
}

pub fn xlookup(args: &[Node], scope: &dyn Scope) -> Value {
    let wanted = args[0].evaluate(scope)?;
    let inside = clip(range(&args[1])?, scope);
    let results = clip(range(&args[2])?, scope);
    let mode = if args.len() > 4 { number(args, 4, scope)? } else { 0.0 };
    let backwards = args.len() > 5 && number(args, 5, scope)? < 0.0;
    let down = inside.left == inside.right;
    let as_long = if down { results.height() == inside.height() } else { results.width() == inside.width() };
    if !as_long {
        return Err(wrong("The two ranges of the lookup differ in length."));
    }
    let cells = Line::new(inside, scope)?;
    let found = if mode.abs() == 1.0 {
        cells.nearest(&wanted, mode < 0.0, backwards)
    } else {
        cells.find(&Test::equal(&wanted, mode == 2.0), backwards)
    };
    match (found, args.get(3)) {
        (Some(i), _) if down => scope.value(Position::new(results.top + i, results.left)),
        (Some(i), _) => scope.value(Position::new(results.top, results.left + i)),
        (None, Some(otherwise)) => otherwise.evaluate(scope),
        (None, None) => Err(nothing()),
    }
}

pub fn match_place(args: &[Node], scope: &dyn Scope) -> Value {
    let wanted = args[0].evaluate(scope)?;
    let cells = Line::new(range(&args[1])?, scope)?;
    let mode = if args.len() > 2 { number(args, 2, scope)? } else { 1.0 };
    let found = if mode == 0.0 {
        cells.find(&Test::equal(&wanted, true), false)
    } else {
        cells.nearest(&wanted, mode > 0.0, mode > 0.0)
    };
    Ok(f64::from(found.ok_or_else(nothing)? + 1).into())
}

pub fn index(args: &[Node], scope: &dyn Scope) -> Value {
    let area = range(&args[0])?;
    let first = whole(args, 1, scope)?;
    let (row, col) = if args.len() > 2 {
        (first, whole(args, 2, scope)?)
    } else if area.top == area.bottom && !area.is_cell() {
        (1, first)
    } else if area.left != area.right {
        return Err(wrong("The range has several columns. Say which one."));
    } else {
        (first, 1)
    };
    if row < 1 || col < 1 {
        return Err(wrong("Positions count from 1."));
    }
    if row > i64::from(area.height()) || col > i64::from(area.width()) {
        return Err(CellError::new(ErrorCode::Reference, "The position lies outside the range."));
    }
    scope.value(Position::new(area.top + row as i32 - 1, area.left + col as i32 - 1))
}

type Take<'a> = &'a mut dyn FnMut(&str) -> Result<(), CellError>;

/// Texts of all cells, in reading order, up to the first error.
pub fn each_text(args: &[Node], scope: &dyn Scope, blanks: bool, take: Take) -> Result<(), CellError> {
    for arg in args {
        let Node::Range(range) = arg else {
            take(&arg.evaluate(scope)?.to_text())?;
            continue;
        };
        let area = clip(*range, scope);
        // Goes on from the cell behind the last one that wasn't empty.
        let mut next = 0;
        let place =
            |at: Position| i64::from(at.row - area.top) * i64::from(area.width()) + i64::from(at.col - area.left);
        scope.each(area, &mut |value, at| {
            let value = value.as_ref().map_err(Clone::clone)?;
            if blanks {
                (next..place(at)).try_for_each(|_| take(""))?;
                next = place(at) + 1;
            }
            take(&value.to_text())
        })?;
        if blanks {
            (next..=place(area.end())).try_for_each(|_| take(""))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_and_question_marks_stand_for_others() {
        let fits = |wanted: &str, text: &str| fits(&pattern(wanted).unwrap(), text);
        assert!(fits("mai*", "Maiden") && fits("*a*b*", "xaybz") && fits("?an", "Lan") && fits("*", ""));
        assert!(fits("~*~~x", "*~X") && fits("đ?m*", "ĐÊM\ntối") && fits("*ab", "aab"));
        assert!(!fits("?an", "Loan") && !fits("a*b", "abc") && !fits("a~*", "ab") && !fits("*?", ""));
        assert_eq!(pattern("plain"), None);
    }
}
