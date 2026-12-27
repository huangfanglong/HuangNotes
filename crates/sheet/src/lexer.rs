//! Splits a formula into tokens that know where they stand in the text. Changing a
//! reference replaces only its token, so spacing and spelling stay as typed.

use std::ops::Range as Place;

use crate::address::{Axis, MAX_COLUMNS, MAX_ROWS, Range, column_index, column_name};
use crate::numbers::{head, is_space};
use crate::values::{CellError, ErrorCode, wrong};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    pub row: i32,
    pub col: i32,
    /// Written with a $, so copying the formula doesn't shift it.
    pub row_fixed: bool,
    pub col_fixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Has the same corner twice.
    Cell,
    Area,
    /// A:C
    Columns,
    /// 1:3
    Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    pub shape: Shape,
    pub from: Corner,
    pub to: Corner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Join,
    Equal,
    Unequal,
    Less,
    Greater,
    AtMost,
    AtLeast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Operator(Operator),
    Percent,
    Open,
    Close,
    Comma,
    Semicolon,
    Colon,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Number(f64),
    Text(String),
    Reference(Reference),
    /// In capitals.
    Name(String),
    Error(ErrorCode),
    Mark(Mark),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    /// In bytes of the text.
    pub place: Place<usize>,
}

const MARKS: [(&str, Mark); 18] = [
    ("<>", Mark::Operator(Operator::Unequal)),
    ("<=", Mark::Operator(Operator::AtMost)),
    (">=", Mark::Operator(Operator::AtLeast)),
    ("-", Mark::Operator(Operator::Subtract)),
    ("+", Mark::Operator(Operator::Add)),
    ("*", Mark::Operator(Operator::Multiply)),
    ("/", Mark::Operator(Operator::Divide)),
    ("^", Mark::Operator(Operator::Power)),
    ("&", Mark::Operator(Operator::Join)),
    ("=", Mark::Operator(Operator::Equal)),
    ("<", Mark::Operator(Operator::Less)),
    (">", Mark::Operator(Operator::Greater)),
    ("%", Mark::Percent),
    ("(", Mark::Open),
    (")", Mark::Close),
    (",", Mark::Comma),
    (";", Mark::Semicolon),
    (":", Mark::Colon),
];

impl Mark {
    pub fn text(self) -> &'static str {
        MARKS.iter().find(|(_, mark)| *mark == self).map_or("", |(text, _)| text)
    }
}

const SIGNS: [char; 2] = ['=', '＝'];
const QUOTES: [char; 4] = ['"', '＂', '“', '”'];

pub fn is_formula(text: &str) -> bool {
    text.strip_prefix(SIGNS).is_some_and(|rest| !rest.is_empty())
}

/// Chinese input methods type wide forms of the same marks.
fn narrow(c: char) -> char {
    match c {
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    }
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.')
}

/// A formula letter by letter, with the place of each in the text. Every method takes a
/// place among the letters, and gives back the one behind what it read.
struct Letters {
    all: Vec<(usize, char)>,
    length: usize,
}

impl Letters {
    fn get(&self, at: usize) -> Option<char> {
        self.all.get(at).map(|(_, c)| *c)
    }

    fn place(&self, at: usize) -> usize {
        self.all.get(at).map_or(self.length, |(place, _)| *place)
    }

    fn text(&self, from: usize, to: usize) -> String {
        self.all[from..to].iter().map(|(_, c)| *c).collect()
    }

    fn run(&self, at: usize, most: usize, fits: impl Fn(char) -> bool) -> usize {
        at + self.all[at.min(self.all.len())..].iter().take(most).take_while(|(_, c)| fits(*c)).count()
    }

    fn spaces(&self, at: usize) -> usize {
        self.run(at, usize::MAX, is_space)
    }

    fn sign(&self, at: usize) -> (bool, usize) {
        let fixed = self.get(at) == Some('$');
        (fixed, at + usize::from(fixed))
    }

    fn column(&self, at: usize) -> Option<(bool, i32, usize)> {
        let (fixed, start) = self.sign(at);
        let end = self.run(start, 3, |c| c.is_ascii_alphabetic());
        (end > start).then(|| (fixed, column_index(&self.text(start, end)), end))
    }

    fn row(&self, at: usize) -> Option<(bool, i32, usize)> {
        let (fixed, start) = self.sign(at);
        let end = self.run(start, 7, |c| c.is_ascii_digit());
        let row: i32 = self.text(start, end).parse().ok().filter(|_| self.get(start) != Some('0'))?;
        Some((fixed, row - 1, end))
    }

    fn corner(&self, at: usize) -> Option<(Corner, usize)> {
        let (col_fixed, col, at) = self.column(at)?;
        let (row_fixed, row, at) = self.row(at)?;
        Some((Corner { row, col, row_fixed, col_fixed }, at))
    }

    /// The colon between two corners, with space around it.
    fn colon(&self, at: usize) -> Option<usize> {
        let at = self.spaces(at);
        (self.get(at) == Some(':')).then(|| self.spaces(at + 1))
    }

    /// Whether what was read ends here and isn't the start of a longer name.
    fn ends(&self, at: usize, others: &[char]) -> bool {
        self.get(at).is_none_or(|c| !in_name(c) && !others.contains(&c))
    }

    fn cells(&self, at: usize) -> Option<(Reference, usize)> {
        let (from, end) = self.corner(at)?;
        let area = self.colon(end).and_then(|at| self.corner(at)).filter(|(_, end)| self.ends(*end, &['(']));
        match area {
            Some((to, end)) => Some((Reference { shape: Shape::Area, from, to }, end)),
            None => self.ends(end, &['(']).then_some((Reference { shape: Shape::Cell, from, to: from }, end)),
        }
    }

    fn columns(&self, at: usize) -> Option<(Reference, usize)> {
        let (from_fixed, from, at) = self.column(at)?;
        let (to_fixed, to, end) = self.column(self.colon(at)?)?;
        let corner = |row, col, col_fixed| Corner { row, col, row_fixed: false, col_fixed };
        let (from, to) = (corner(0, from, from_fixed), corner(MAX_ROWS - 1, to, to_fixed));
        self.ends(end, &['(', '$']).then_some((Reference { shape: Shape::Columns, from, to }, end))
    }

    fn rows(&self, at: usize) -> Option<(Reference, usize)> {
        let (from_fixed, from, at) = self.row(at)?;
        let (to_fixed, to, end) = self.row(self.colon(at)?)?;
        let corner = |row, col, row_fixed| Corner { row, col, row_fixed, col_fixed: false };
        let (from, to) = (corner(from, 0, from_fixed), corner(to, MAX_COLUMNS - 1, to_fixed));
        self.ends(end, &[]).then_some((Reference { shape: Shape::Rows, from, to }, end))
    }

    fn number(&self, at: usize) -> Option<(f64, usize)> {
        let digits = |at| self.run(at, usize::MAX, |c| c.is_ascii_digit());
        let whole = digits(at);
        let mut end = if self.get(whole) == Some('.') { digits(whole + 1) } else { whole };
        if whole == at && end <= at + 1 {
            return None;
        }
        if matches!(self.get(end), Some('e' | 'E')) {
            let start = end + 1 + usize::from(matches!(self.get(end + 1), Some('+' | '-')));
            if digits(start) > start {
                end = digits(start);
            }
        }
        Some((self.text(at, end).parse().ok()?, end))
    }

    fn name(&self, at: usize) -> Option<(String, usize)> {
        self.get(at).filter(|c| c.is_alphabetic() || *c == '_')?;
        let end = self.run(at, usize::MAX, in_name);
        Some((self.text(at, end).to_uppercase(), end))
    }

    fn starts_with(&self, at: usize, text: &str) -> bool {
        text.chars().enumerate().all(|(i, c)| self.get(at + i).is_some_and(|own| own.eq_ignore_ascii_case(&c)))
    }

    /// The first token from here on.
    fn token(&self, at: usize) -> Option<(Kind, usize)> {
        let reference = self.cells(at).or_else(|| self.columns(at)).or_else(|| self.rows(at));
        if let Some((reference, end)) = reference {
            return Some((Kind::Reference(reference), end));
        }
        if let Some((n, end)) = self.number(at) {
            return Some((Kind::Number(n), end));
        }
        if let Some((name, end)) = self.name(at) {
            return Some((Kind::Name(name), end));
        }
        if let Some(code) = ErrorCode::ALL.into_iter().find(|code| self.starts_with(at, code.text())) {
            return Some((Kind::Error(code), at + code.text().len()));
        }
        let (text, mark) = MARKS.into_iter().find(|(text, _)| self.starts_with(at, text))?;
        Some((Kind::Mark(mark), at + text.len()))
    }
}

/// `text` starts with the equals sign. Gives an error at anything that isn't known.
pub fn tokenize(text: &str) -> Result<Vec<Token>, CellError> {
    let letters =
        Letters { all: text.char_indices().map(|(place, c)| (place, narrow(c))).collect(), length: text.len() };
    let mut tokens = Vec::new();
    let mut at = letters.spaces(1);
    while let Some(c) = text[letters.place(at)..].chars().next() {
        let start = letters.place(at);
        if QUOTES.contains(&c) {
            let (value, end) = read_string(text, start, c)?;
            tokens.push(Token { kind: Kind::Text(value), place: start..end });
            at += text[start..end].chars().count();
        } else {
            let (kind, end) = letters
                .token(at)
                .ok_or_else(|| wrong(format!("The formula can't be read from “{}” on.", head(&text[start..], 12))))?;
            tokens.push(Token { kind, place: start..letters.place(end) });
            at = end;
        }
        at = letters.spaces(at);
    }
    Ok(tokens)
}

/// Doubled quotes stand for one. Curly quotes, which phones type, work as well.
fn read_string(text: &str, start: usize, opening: char) -> Result<(String, usize), CellError> {
    let closes = |c: char| if opening == '"' { c == '"' } else { matches!(c, '"' | '＂' | '”') };
    let mut value = String::new();
    let mut rest = text[start + opening.len_utf8()..].char_indices().peekable();
    while let Some((at, c)) = rest.next() {
        if closes(c) && rest.next_if(|(_, next)| *next == c).is_none() {
            return Ok((value, start + opening.len_utf8() + at + c.len_utf8()));
        }
        value.push(c);
    }
    Err(wrong("A text in the formula has no closing quotation mark."))
}

/// The tokens up to the first thing that can't be read, for a formula that is still being typed.
pub fn tokens_so_far(text: &str) -> Vec<Token> {
    if !is_formula(text) {
        return Vec::new();
    }
    let mut end = text.len();
    loop {
        if let Ok(tokens) = tokenize(&text[..end]) {
            return tokens;
        }
        // An open string is the usual reason. What stands before it still counts.
        match text[..end].rfind(['"', '“']) {
            Some(quote) => end = quote,
            None => return Vec::new(),
        }
    }
}

impl Corner {
    pub fn along(self, axis: Axis) -> i32 {
        match axis {
            Axis::Row => self.row,
            Axis::Col => self.col,
        }
    }

    pub fn moved_to(self, axis: Axis, line: i32) -> Self {
        match axis {
            Axis::Row => Self { row: line, ..self },
            Axis::Col => Self { col: line, ..self },
        }
    }
}

impl Reference {
    pub fn range(&self) -> Range {
        let (from, to) = (self.from, self.to);
        Range {
            top: from.row.min(to.row),
            left: from.col.min(to.col),
            bottom: from.row.max(to.row),
            right: from.col.max(to.col),
        }
    }

    pub fn in_sheet(&self) -> bool {
        [self.from, self.to].iter().all(|c| (0..MAX_ROWS).contains(&c.row) && (0..MAX_COLUMNS).contains(&c.col))
    }

    pub fn write(&self) -> String {
        let sign = |fixed| if fixed { "$" } else { "" };
        let col = |c: Corner| format!("{}{}", sign(c.col_fixed), column_name(c.col));
        let row = |c: Corner| format!("{}{}", sign(c.row_fixed), c.row + 1);
        let (from, to) = (self.from, self.to);
        match self.shape {
            Shape::Cell => col(from) + &row(from),
            Shape::Area => format!("{}{}:{}{}", col(from), row(from), col(to), row(to)),
            Shape::Columns => format!("{}:{}", col(from), col(to)),
            Shape::Rows => format!("{}:{}", row(from), row(to)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str) -> String {
        let tokens = tokenize(text).unwrap();
        let one = |token: &Token| match &token.kind {
            Kind::Reference(reference) => reference.write(),
            Kind::Number(n) => n.to_string(),
            Kind::Text(text) => format!("‹{text}›"),
            Kind::Name(name) => name.clone(),
            Kind::Error(code) => code.text().into(),
            Kind::Mark(mark) => mark.text().into(),
        };
        tokens.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_formula_is_taken_apart() {
        for (text, parts) in [
            ("=sum(a1:$b$2 , 1.5e3)", "SUM ( A1:$B$2 , 1500 )"),
            ("=A : C+$2:3", "A:C + $2:3"),
            ("=A1:B2x", "A1 : B2X"),
            ("=LOG10(A1)<>1e", "LOG10 ( A1 ) <> 1 E"),
            ("=\"a\"\"b\"&“c”””", "‹a\"b› & ‹c”›"),
            ("＝Ａ１＋２；＃n/a", "A1 + 2 ; #N/A"),
            ("=A12345678", "A12345678"),
            ("=A1:C", "A1 : C"),
        ] {
            assert_eq!(written(text), parts, "{text}");
        }
        assert!(tokenize("=@").is_err() && tokenize("=\"open").is_err());
    }

    #[test]
    fn tokens_know_their_place() {
        let text = "=“é”&Ｂ２";
        let places: Vec<&str> = tokenize(text).unwrap().into_iter().map(|token| &text[token.place]).collect();
        assert_eq!(places, ["“é”", "&", "Ｂ２"]);
        assert_eq!(tokens_so_far("=A1&\"see").len(), 2);
        assert_eq!(tokens_so_far("=A1&\"see\"&\"").len(), 4);
        assert_eq!(tokens_so_far("no"), []);
    }
}
