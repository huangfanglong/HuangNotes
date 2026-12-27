//! Names of cells and blocks of cells. Rows and columns count from 0, so A1 is 0, 0.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    pub row: i32,
    pub col: i32,
}

/// Both corners belong to the block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Range {
    pub top: i32,
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    Col,
}

pub const MAX_ROWS: i32 = 100_000;
pub const MAX_COLUMNS: i32 = 1_000;

/// Everything a sheet can ever hold.
pub const EVERYTHING: Range = Range { top: 0, left: 0, bottom: MAX_ROWS - 1, right: MAX_COLUMNS - 1 };

impl Axis {
    /// The most lines of this kind.
    pub fn most(self) -> i32 {
        match self {
            Self::Row => MAX_ROWS,
            Self::Col => MAX_COLUMNS,
        }
    }
}

pub fn column_name(col: i32) -> String {
    let mut letters = Vec::new();
    let mut n = col + 1;
    while n > 0 {
        letters.push(char::from(b'A' + ((n - 1) % 26) as u8));
        n = (n - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// The number of a column whose name has one to three letters.
pub fn column_index(name: &str) -> i32 {
    name.bytes().fold(0, |n, letter| n * 26 + i32::from(letter & 31)) - 1
}

/// Whether this could be the name of a column.
pub fn is_column_name(name: &str) -> bool {
    (1..=3).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphabetic())
}

impl Position {
    pub const fn new(row: i32, col: i32) -> Self {
        Self { row, col }
    }

    pub fn name(self) -> String {
        format!("{}{}", column_name(self.col), self.row + 1)
    }

    /// Nothing for names that aren't one, and for cells no sheet is large enough for.
    pub fn read(name: &str) -> Option<Self> {
        let (letters, digits) = name.split_at_checked(name.bytes().take_while(u8::is_ascii_alphabetic).count())?;
        let numbered = (1..=7).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        if !is_column_name(letters) || !numbered || digits.starts_with('0') {
            return None;
        }
        let place = Self { row: digits.parse::<i32>().ok()? - 1, col: column_index(letters) };
        (place.row < MAX_ROWS && place.col < MAX_COLUMNS).then_some(place)
    }
}

impl From<Position> for Range {
    fn from(at: Position) -> Self {
        Self { top: at.row, left: at.col, bottom: at.row, right: at.col }
    }
}

impl Range {
    /// The block that has these cells at two of its corners.
    pub fn span(a: Position, b: Position) -> Self {
        Self { top: a.row.min(b.row), left: a.col.min(b.col), bottom: a.row.max(b.row), right: a.col.max(b.col) }
    }

    pub fn start(self) -> Position {
        Position { row: self.top, col: self.left }
    }

    pub fn end(self) -> Position {
        Position { row: self.bottom, col: self.right }
    }

    pub fn name(self) -> String {
        if self.is_cell() { self.start().name() } else { format!("{}:{}", self.start().name(), self.end().name()) }
    }

    pub fn is_cell(self) -> bool {
        self.top == self.bottom && self.left == self.right
    }

    pub fn contains(self, at: Position) -> bool {
        (self.top..=self.bottom).contains(&at.row) && (self.left..=self.right).contains(&at.col)
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top + 1
    }

    pub fn width(self) -> i32 {
        self.right - self.left + 1
    }

    /// Its first and last line.
    pub fn lines(self, axis: Axis) -> (i32, i32) {
        match axis {
            Axis::Row => (self.top, self.bottom),
            Axis::Col => (self.left, self.right),
        }
    }

    /// The same block from one line to another.
    pub fn with_lines(self, axis: Axis, from: i32, to: i32) -> Self {
        match axis {
            Axis::Row => Self { top: from, bottom: to, ..self },
            Axis::Col => Self { left: from, right: to, ..self },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_have_names() {
        let columns = ["A", "Z", "AA", "AZ", "BA", "ZZ", "AAA"].map(|name| Position::read(&format!("{name}1")));
        assert_eq!(columns.map(|at| at.map(|at| at.col)), [0, 25, 26, 51, 52, 701, 702].map(Some));
        assert_eq!(Position::new(9, 702).name(), "AAA10");
        for wrong in ["A0", "A", "7", "", "A1B", "ABCD1", "A12345678", "ZZZ1", "A100001", "Ä1"] {
            assert_eq!(Position::read(wrong), None, "{wrong}");
        }
        assert_eq!(Range { top: 0, left: 1, bottom: 8, right: 2 }.name(), "B1:C9");
    }
}
