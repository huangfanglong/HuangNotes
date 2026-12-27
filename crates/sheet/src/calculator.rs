//! Keeps the values of a sheet. After a change it works out the formulas that depend on
//! it and no others, each once and after everything it reads. Nothing here recurses from
//! cell to cell, so a chain can be as long as the sheet.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use crate::address::{Position, Range};
use crate::evaluate::{Scope, Visit};
use crate::formula::Formula;
use crate::users::Users;
use crate::values::{CellError, ErrorCode, Plain, Value};

/// What a cell says: a formula, or a value that is there already.
#[derive(Clone, Debug)]
pub enum Input {
    Formula(Rc<Formula>),
    Value(Plain),
}

thread_local! {
    static READ: RefCell<HashMap<Rc<str>, Rc<Formula>>> = RefCell::default();
}

/// Formulas repeat a lot when a sheet is loaded again after rows were inserted.
pub fn read_formula(text: &Rc<str>) -> Rc<Formula> {
    READ.with_borrow_mut(|read| {
        if read.len() > 50_000 {
            read.clear();
        }
        read.entry(text.clone()).or_insert_with(|| Rc::new(Formula::read(text))).clone()
    })
}

#[derive(Default)]
pub struct Calculator {
    pub rows: i32,
    pub columns: i32,
    today: i64,
    /// By column and then row, which makes adding up a column a walk along it. Without
    /// those of empty cells.
    values: Vec<BTreeMap<i32, Value>>,
    formulas: HashMap<Position, Rc<Formula>>,
    users: Users,
    /// Whose values were asked for.
    #[cfg(test)]
    pub asked: RefCell<Vec<Position>>,
}

impl Scope for Calculator {
    fn rows(&self) -> i32 {
        self.rows
    }

    fn columns(&self) -> i32 {
        self.columns
    }

    fn today(&self) -> i64 {
        self.today
    }

    fn value(&self, at: Position) -> Value {
        #[cfg(test)]
        self.asked.borrow_mut().push(at);
        self.get(at).cloned().unwrap_or(Ok(Plain::Blank))
    }

    fn each(&self, range: Range, visit: Visit) -> Result<(), CellError> {
        let right = range.right.min(self.values.len() as i32 - 1);
        let column = |col: i32| self.values[col as usize].range(range.top..=range.bottom);
        if range.left == right {
            return column(right).try_for_each(|(row, value)| visit(value, Position::new(*row, right)));
        }
        let mut columns: Vec<_> = (range.left..=right).map(|col| (col, column(col).peekable())).collect();
        while let Some(row) = columns.iter_mut().filter_map(|(_, cells)| cells.peek().map(|(row, _)| **row)).min() {
            for (col, cells) in &mut columns {
                if let Some((_, value)) = cells.next_if(|(at, _)| **at == row) {
                    visit(value, Position::new(row, *col))?;
                }
            }
        }
        Ok(())
    }
}

impl Calculator {
    pub fn new(rows: i32, columns: i32, today: i64) -> Self {
        Self { rows, columns, today, ..Self::default() }
    }

    /// Nothing for an empty cell.
    pub fn get(&self, at: Position) -> Option<&Value> {
        self.values.get(usize::try_from(at.col).ok()?)?.get(&at.row)
    }

    /// Starts over with these cells.
    pub fn load(&mut self, cells: impl IntoIterator<Item = (Position, Input)>) {
        *self = Self::new(self.rows, self.columns, self.today);
        cells.into_iter().for_each(|(at, input)| self.put(at, input));
        self.settle(&self.formulas.keys().copied().collect::<Vec<_>>());
    }

    pub fn update(&mut self, changes: impl IntoIterator<Item = (Position, Input)>) {
        let put = |(at, input)| {
            self.put(at, input);
            at
        };
        let changed: Vec<Position> = changes.into_iter().map(put).collect();
        self.settle(&changed);
    }

    /// Sheets stay open past midnight. Says whether that changes anything.
    pub fn set_today(&mut self, today: i64) -> bool {
        if today == self.today {
            return false;
        }
        self.today = today;
        let daily: Vec<_> = self.formulas.iter().filter(|(_, formula)| formula.daily).map(|(at, _)| *at).collect();
        self.settle(&daily);
        !daily.is_empty()
    }

    fn put(&mut self, at: Position, input: Input) {
        if let Some(before) = self.formulas.remove(&at) {
            self.users.remove(at, &before.inputs);
        }
        match input {
            Input::Formula(formula) => {
                self.users.add(at, &formula.inputs);
                self.formulas.insert(at, formula);
            }
            Input::Value(value) => self.set(at, Ok(value)),
        }
    }

    fn set(&mut self, at: Position, value: Value) {
        let col = at.col as usize;
        if value == Ok(Plain::Blank) {
            self.values.get_mut(col).map(|column| column.remove(&at.row));
            return;
        }
        if self.values.len() <= col {
            self.values.resize_with(col + 1, BTreeMap::new);
        }
        self.values[col].insert(at.row, value);
    }

    fn settle(&mut self, changed: &[Position]) {
        // How many of its inputs each affected cell still waits for.
        let mut waiting: HashMap<Position, usize> = changed.iter().map(|at| (*at, 0)).collect();
        let mut reached: Vec<Position> = waiting.keys().copied().collect();
        let mut next = 0;
        while let Some(at) = reached.get(next) {
            next += 1;
            for user in self.users.of(*at) {
                *waiting.entry(user).or_insert_with(|| {
                    reached.push(user);
                    0
                }) += 1;
            }
        }
        // Only what reads a cell whose value came out different needs work.
        let mut stale: HashSet<Position> = changed.iter().copied().collect();
        reached.retain(|at| waiting[at] == 0);
        self.run(reached, &mut waiting, &mut stale, &HashSet::new());
        if !waiting.is_empty() {
            let circles = self.circles(&waiting);
            waiting.extend(circles.iter().map(|at| (*at, 0)));
            self.run(circles.iter().copied().collect(), &mut waiting, &mut stale, &circles);
        }
    }

    fn run(
        &mut self,
        mut ready: Vec<Position>,
        waiting: &mut HashMap<Position, usize>,
        stale: &mut HashSet<Position>,
        circles: &HashSet<Position>,
    ) {
        while let Some(at) = ready.pop() {
            waiting.remove(&at);
            let in_circle = circles.contains(&at);
            let mut changed = stale.contains(&at);
            if let Some(formula) = self.formulas.get(&at).filter(|_| changed || in_circle) {
                let value = if in_circle { Err(CellError::known(ErrorCode::Circle)) } else { formula.value(self) };
                changed = *self.get(at).unwrap_or(&Ok(Plain::Blank)) != value;
                if changed {
                    self.set(at, value);
                }
            }
            for user in self.users.of(at) {
                if changed {
                    stale.insert(user);
                }
                if circles.contains(&user) {
                    continue;
                }
                if let Some(left) = waiting.get_mut(&user) {
                    *left -= 1;
                    if *left == 0 {
                        ready.push(user);
                    }
                }
            }
        }
    }

    /// The cells that depend on themselves, among those still waiting. The rest only read
    /// such cells and may well catch the error (Tarjan's algorithm, with its own stack).
    fn circles(&self, waiting: &HashMap<Position, usize>) -> HashSet<Position> {
        struct Frame {
            at: Position,
            users: Vec<Position>,
            next: usize,
        }
        let mut order: HashMap<Position, usize> = HashMap::new();
        let mut low: HashMap<Position, usize> = HashMap::new();
        let mut open: Vec<Position> = Vec::new();
        let mut is_open: HashSet<Position> = HashSet::new();
        let mut circles = HashSet::new();
        let mut work: Vec<Frame> = Vec::new();
        let users = |at| self.users.of(at).into_iter().filter(|user| waiting.contains_key(user)).collect();
        for root in waiting.keys() {
            let mut enter = Some(*root).filter(|root| !order.contains_key(root));
            loop {
                if let Some(at) = enter.take() {
                    low.insert(at, order.len());
                    order.insert(at, order.len());
                    open.push(at);
                    is_open.insert(at);
                    work.push(Frame { at, users: users(at), next: 0 });
                }
                let Some(frame) = work.last_mut() else { break };
                let at = frame.at;
                if let Some(user) = frame.users.get(frame.next).copied() {
                    frame.next += 1;
                    if !order.contains_key(&user) {
                        enter = Some(user);
                    } else if is_open.contains(&user) {
                        low.insert(at, low[&at].min(order[&user]));
                    }
                    continue;
                }
                let reads_itself = frame.users.contains(&at);
                work.pop();
                if let Some(parent) = work.last() {
                    low.insert(parent.at, low[&parent.at].min(low[&at]));
                }
                if low[&at] != order[&at] {
                    continue;
                }
                let start = open.iter().rposition(|one| *one == at).unwrap_or(0);
                let group = open.split_off(start);
                is_open.retain(|one| !group.contains(one));
                if group.len() > 1 || reads_itself {
                    circles.extend(group);
                }
            }
        }
        circles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::to_serial;
    use crate::lexer::is_formula;
    use crate::values::read_literal;

    fn change((name, text): &(&str, &str)) -> (Position, Input) {
        let input = match is_formula(text) {
            true => Input::Formula(read_formula(&Rc::from(*text))),
            false => Input::Value(read_literal(text)),
        };
        (Position::read(name).unwrap(), input)
    }

    fn start(cells: &[(&str, &str)]) -> Calculator {
        let mut calculator = Calculator::new(20_000, 26, to_serial(2026, 12, 24));
        calculator.load(cells.iter().map(change));
        calculator
    }

    fn set(calculator: &mut Calculator, cells: &[(&str, &str)]) {
        calculator.update(cells.iter().map(change));
    }

    fn get(calculator: &Calculator, name: &str) -> String {
        match calculator.get(Position::read(name).unwrap()) {
            Some(Ok(value)) => value.to_text().to_string(),
            Some(Err(error)) => error.code.text().into(),
            None => String::new(),
        }
    }

    fn all<const N: usize>(calculator: &Calculator, names: [&str; N]) -> [String; N] {
        names.map(|name| get(calculator, name))
    }

    #[test]
    fn changes_go_through_cells_and_ranges() {
        let mut c = start(&[("A1", "1"), ("A2", "2"), ("B1", "=SUM(A1:A3)"), ("C1", "=B1*2"), ("D1", "=COUNT(A:A)")]);
        assert_eq!(all(&c, ["B1", "C1", "D1"]), ["3", "6", "2"]);
        set(&mut c, &[("A3", "4")]);
        assert_eq!(all(&c, ["B1", "C1", "D1"]), ["7", "14", "3"]);
        set(&mut c, &[("A1", ""), ("B1", "=A2")]);
        assert_eq!(all(&c, ["B1", "C1", "D1"]), ["2", "4", "2"]);
        // B1 no longer reads A3.
        set(&mut c, &[("A3", "100")]);
        assert_eq!(get(&c, "C1"), "4");
    }

    #[test]
    fn only_what_depends_on_a_change_is_worked_out() {
        let mut c =
            start(&[("A1", "1"), ("B1", "=A1+1"), ("C1", "=B1+1"), ("A2", "5"), ("B2", "=A2"), ("C2", "=SUM(A2:B2)")]);
        let asked = |c: &Calculator| c.asked.take().into_iter().map(Position::name).collect::<Vec<_>>();
        asked(&c);
        set(&mut c, &[("A1", "2")]);
        let names = asked(&c);
        assert!(!names.contains(&"A2".into()) && names.contains(&"B1".into()), "{names:?}");
        // The same result again stops there.
        set(&mut c, &[("A1", "=1+1")]);
        assert!(!asked(&c).contains(&"B1".into()));
    }

    #[test]
    fn a_formula_comes_after_what_it_reads() {
        // A diamond in which a wrong order would show an old value.
        let mut c = start(&[("A1", "1"), ("B1", "=A1"), ("C1", "=B1"), ("D1", "=C1"), ("E1", "=A1+D1")]);
        set(&mut c, &[("A1", "10")]);
        assert_eq!(get(&c, "E1"), "20");
    }

    #[test]
    fn a_chain_can_be_as_long_as_the_sheet() {
        const COUNT: usize = 10_000;
        let names: Vec<String> = (1..=COUNT).map(|row| format!("A{row}")).collect();
        let texts: Vec<String> = (1..COUNT).map(|row| format!("=A{row}+1")).collect();
        let mut cells: Vec<(&str, &str)> =
            (1..COUNT).rev().map(|row| (names[row].as_str(), texts[row - 1].as_str())).collect();
        cells.push(("A1", "1"));
        let mut c = start(&cells);
        let last = names[COUNT - 1].as_str();
        assert_eq!(get(&c, last), COUNT.to_string());
        set(&mut c, &[("A1", "101")]);
        assert_eq!(get(&c, last), (COUNT + 100).to_string());
        // The chain closes into a circle and opens again.
        set(&mut c, &[("A1", &format!("={last}"))]);
        assert_eq!(get(&c, "A5000"), "#CYCLE!");
        set(&mut c, &[("A1", "0")]);
        assert_eq!(get(&c, last), (COUNT - 1).to_string());
    }

    #[test]
    fn running_totals_of_a_long_column_are_kept() {
        let rows = 1..=3000;
        let cells: Vec<(String, String)> = rows
            .flat_map(|row| [(format!("A{row}"), "1".into()), (format!("B{row}"), format!("=SUM(A$1:A{row})"))])
            .collect();
        let cells: Vec<(&str, &str)> = cells.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let mut c = start(&cells);
        set(&mut c, &[("A1", "11")]);
        assert_eq!(get(&c, "B3000"), "3010");
    }

    #[test]
    fn today_moves_on_with_the_date() {
        let mut c = start(&[("A1", "=TODAY()"), ("B1", "=A1+1"), ("C1", "=1")]);
        assert!(!c.set_today(to_serial(2026, 12, 24)));
        assert!(c.set_today(to_serial(2027, 1, 1)));
        assert_eq!(all(&c, ["A1", "B1"]), ["2027-01-01", "2027-01-02"]);
    }

    #[test]
    fn circles_are_marked_and_so_is_what_reads_them() {
        let mut c = start(&[
            ("A1", "=B1"),
            ("B1", "=C1+1"),
            ("C1", "=A1"),
            ("D1", "=A1+1"),
            ("E1", "=IFERROR(A1,\"caught\")"),
            ("F1", "=F1"),
            ("G1", "=COUNT(A1:C1)"),
        ]);
        let circle = "#CYCLE!";
        assert_eq!(
            all(&c, ["A1", "B1", "C1", "D1", "E1", "F1", "G1"]),
            [circle, circle, circle, circle, "caught", circle, "0"]
        );
        set(&mut c, &[("C1", "5")]);
        assert_eq!(all(&c, ["A1", "B1", "C1", "D1", "E1", "G1"]), ["6", "6", "5", "7", "6", "3"]);
    }

    #[test]
    fn circles_go_through_ranges() {
        let mut c = start(&[("A1", "1"), ("A2", "2"), ("A3", "=SUM(A1:A3)")]);
        assert_eq!(get(&c, "A3"), "#CYCLE!");
        set(&mut c, &[("A3", "=SUM(A1:A2)")]);
        assert_eq!(get(&c, "A3"), "3");
    }

    #[test]
    fn it_is_the_same_whether_loaded_or_typed() {
        let cells =
            [("A1", "=B1+C1"), ("B1", "=A1"), ("C1", "=IFERROR(B1,0)"), ("D1", "=IFERROR(C1,\"none\")"), ("E1", "=D1")];
        let mut typed = start(&[]);
        for cell in cells {
            set(&mut typed, &[cell]);
        }
        let loaded = start(&cells);
        for (name, _) in cells {
            assert_eq!(get(&typed, name), get(&loaded, name));
        }
        assert_eq!(all(&loaded, ["C1", "E1"]), ["#CYCLE!", "none"]);
    }
}
