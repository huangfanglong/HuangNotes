//! Works out a parsed formula. An error travels up until something like IFERROR catches
//! it, so functions only deal with sound values.

use crate::address::{Position, Range};
use crate::lexer::Operator;
use crate::numbers::units;
use crate::values::{CellError, ErrorCode, Plain, Value, finite, percent, read_literal, wrong};

/// A run of operators of the same strength is one node, so a long sum doesn't nest.
#[derive(Clone, Debug)]
pub enum Node {
    Value(Value),
    Range(Range),
    /// With several signs, as --A1 is a common way to turn TRUE into 1.
    Negate {
        of: Box<Node>,
        times: usize,
    },
    Percent {
        of: Box<Node>,
        times: usize,
    },
    Chain {
        first: Box<Node>,
        rest: Vec<(Operator, Node)>,
    },
    Call {
        run: Run,
        args: Vec<Node>,
    },
}

pub type Run = fn(&[Node], &dyn Scope) -> Value;

pub type Visit<'a> = &'a mut dyn FnMut(&Value, Position) -> Result<(), CellError>;

/// The sheet as a formula sees it.
pub trait Scope {
    /// They bound references to whole columns and rows.
    fn rows(&self) -> i32;
    fn columns(&self) -> i32;
    fn today(&self) -> i64;
    fn value(&self, at: Position) -> Value;
    /// Visits the cells that aren't empty, row by row, up to the first error.
    fn each(&self, range: Range, visit: Visit) -> Result<(), CellError>;
}

const LONGEST_TEXT: usize = 100_000;

/// Cells that double each other's text would fill the memory within a few rows.
pub fn bounded(text: String) -> Value {
    if text.len() > LONGEST_TEXT && units(&text) > LONGEST_TEXT { Err(too_long()) } else { Ok(text.into()) }
}

fn too_long() -> CellError {
    wrong("The text is too long for a cell.")
}

/// Texts with something between them, given up as soon as they are too long.
pub struct Joined<'a> {
    text: String,
    between: &'a str,
    first: bool,
}

impl<'a> Joined<'a> {
    pub fn with(between: &'a str) -> Self {
        Self { text: String::new(), between, first: true }
    }

    pub fn add(&mut self, part: &str) -> Result<(), CellError> {
        if !std::mem::take(&mut self.first) {
            self.text.push_str(self.between);
        }
        self.text.push_str(part);
        // No text has more bytes than three for each of what is counted.
        if self.text.len() > 3 * LONGEST_TEXT { Err(too_long()) } else { Ok(()) }
    }

    pub fn done(self) -> Value {
        bounded(self.text)
    }
}

impl Node {
    pub fn evaluate(&self, scope: &dyn Scope) -> Value {
        match self {
            Self::Value(value) => value.clone(),
            Self::Range(range) if range.is_cell() => scope.value(range.start()),
            Self::Range(_) => Err(wrong("A range stands where a single value is needed.")),
            Self::Negate { of, times } => {
                let n = of.evaluate(scope)?.to_number()?;
                Ok((0..*times).fold(n, |n, _| 0.0 - n).into())
            }
            Self::Percent { of, times } => Ok(percent(of.evaluate(scope)?.to_number()?, *times as i32).into()),
            Self::Chain { first, rest } => {
                let mut value = first.evaluate(scope)?;
                for (operator, node) in rest {
                    value = operate(*operator, &value, &node.evaluate(scope)?)?;
                }
                Ok(value)
            }
            Self::Call { run, args } => run(args, scope),
        }
    }
}

fn operate(operator: Operator, a: &Plain, b: &Plain) -> Value {
    let order = || a.compare(b);
    let truth = match operator {
        Operator::Equal => order().is_eq(),
        Operator::Unequal => order().is_ne(),
        Operator::Less => order().is_lt(),
        Operator::Greater => order().is_gt(),
        Operator::AtMost => order().is_le(),
        Operator::AtLeast => order().is_ge(),
        Operator::Join => return bounded([a.to_text(), b.to_text()].concat()),
        _ => return calculate(operator, dated(a)?, dated(b)?),
    };
    Ok(truth.into())
}

/// A number, and whether it is a date.
fn dated(value: &Plain) -> Result<(f64, bool), CellError> {
    match value {
        Plain::Day(day) => Ok((*day, true)),
        Plain::Text(text) => match read_literal(text) {
            Plain::Day(day) => Ok((day, true)),
            Plain::Blank => Ok((value.to_number()?, false)),
            read => Ok((read.to_number()?, false)),
        },
        _ => Ok((value.to_number()?, false)),
    }
}

fn calculate(operator: Operator, (x, x_is_day): (f64, bool), (y, y_is_day): (f64, bool)) -> Value {
    let zero = || CellError::known(ErrorCode::Division);
    match operator {
        // A date and a number of days make a date.
        Operator::Add if x_is_day != y_is_day => return Ok(Plain::Day(x + y)),
        Operator::Subtract if x_is_day && !y_is_day => return Ok(Plain::Day(x - y)),
        Operator::Add => finite(x + y),
        Operator::Subtract => finite(x - y),
        Operator::Multiply => finite(x * y),
        Operator::Divide if y == 0.0 => Err(zero()),
        Operator::Divide => finite(x / y),
        _ if x == 0.0 && y < 0.0 => Err(zero()),
        _ => finite(x.powf(y)),
    }
    .map(Plain::from)
}
