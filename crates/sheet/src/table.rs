//! The cells of a sheet, their values and the way back. Every edit is a list of small
//! steps that can be undone in reverse order.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::Value as Json;

use crate::address::{Axis, Position, Range};
use crate::calculator::{Calculator, Input, read_formula};
use crate::content::{Cell, Column, Contents, Shape};
use crate::evaluate::Scope;
use crate::format::{Shown, show};
use crate::lexer::is_formula;
use crate::selection::Selection;
use crate::values::{Plain, Value, read_literal};

#[derive(Clone, Debug)]
enum Step {
    Cell {
        at: Position,
        before: Option<Rc<Cell>>,
        after: Option<Rc<Cell>>,
    },
    /// Lines pushed apart, or closed up again.
    Gap {
        axis: Axis,
        at: i32,
        count: i32,
        open: bool,
    },
    Shape {
        before: Shape,
        after: Shape,
    },
}

struct Edit {
    steps: Vec<Step>,
    before: Selection,
    after: Selection,
}

const MOST_EDITS: usize = 300;
/// Bounds the memory that undoing a few huge edits takes.
const MOST_STEPS: usize = 1_500_000;

fn input_of(cell: Option<&Rc<Cell>>) -> Input {
    let Some((cell, typed)) = cell.and_then(|cell| Some((cell, cell.typed.as_ref()?))) else {
        return Input::Value(Plain::Blank);
    };
    match () {
        () if typed.is_empty() => Input::Value(Plain::Blank),
        () if cell.is_text() => Input::Value(Plain::Text(typed.clone())),
        () if is_formula(typed) => Input::Formula(read_formula(typed)),
        () => Input::Value(read_literal(typed)),
    }
}

pub struct Table {
    contents: Contents,
    calculator: Calculator,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl Table {
    pub fn new(content: &Json, today: i64) -> Self {
        let contents = Contents::read(content);
        let calculator = Calculator::new(contents.shape.rows, contents.shape.columns, today);
        let mut table = Self { contents, calculator, undo: Vec::new(), redo: Vec::new() };
        table.calculator.load(inputs(&table.contents));
        table
    }

    pub fn shape(&self) -> &Shape {
        &self.contents.shape
    }

    pub fn cell(&self, at: Position) -> Option<&Rc<Cell>> {
        self.contents.columns.get(usize::try_from(at.col).ok()?)?.get(&at.row)
    }

    /// What was typed into a cell.
    pub fn text(&self, at: Position) -> &str {
        self.cell(at).map_or("", |cell| cell.text())
    }

    pub fn value(&self, at: Position) -> Value {
        self.calculator.value(at)
    }

    pub fn shown(&self, at: Position) -> Shown {
        show(self.cell(at).map(|cell| &**cell), &self.value(at))
    }

    pub fn set_today(&mut self, today: i64) -> bool {
        self.calculator.set_today(today)
    }

    /// The cells that hold anything, column by column.
    pub fn cells(&self, within: Range) -> impl Iterator<Item = (Position, &Rc<Cell>)> {
        let count = if within.top > within.bottom { 0 } else { within.width().max(0) };
        let columns = (0..).zip(&self.contents.columns);
        let columns = columns.skip(within.left.max(0) as usize).take(count as usize);
        let rows = within.top..=within.bottom;
        columns.flat_map(move |(col, column)| {
            column.range(rows.clone()).map(move |(row, cell)| (Position::new(*row, col), cell))
        })
    }

    /// Those in which something was typed.
    pub fn filled(&self, within: Range) -> impl Iterator<Item = (Position, &Rc<Cell>)> {
        self.cells(within).filter(|(_, cell)| !cell.text().is_empty())
    }

    /// The block from A1 to the last cell with something in it.
    pub fn used(&self) -> Option<Range> {
        let last = |column: &Column| column.iter().rfind(|(_, cell)| !cell.text().is_empty()).map(|(row, _)| *row);
        let columns = (0..).zip(&self.contents.columns);
        columns.filter_map(|(right, column)| Some((last(column)?, right))).fold(None, |used, (row, right)| {
            let Range { bottom, .. } = used.unwrap_or_default();
            Some(Range { top: 0, left: 0, bottom: bottom.max(row), right })
        })
    }

    /// `typing` is text that is still being typed into a cell.
    pub fn write(&self, typing: Option<(Position, &str)>) -> Json {
        let Some((at, text)) = typing else { return self.contents.write() };
        let mut contents = self.contents.clone();
        let cell = Cell { typed: Some(text.into()), ..self.cell(at).map(|cell| (**cell).clone()).unwrap_or_default() };
        put(&mut contents.columns, at, Some(Rc::new(cell)));
        contents.write()
    }

    /// Runs an edit and says whether anything changed.
    pub fn edit(&mut self, work: impl FnOnce(&mut Draft), before: Selection, after: Selection) -> bool {
        let mut draft = Draft { table: self, steps: Vec::new() };
        work(&mut draft);
        let steps = draft.steps;
        if steps.is_empty() {
            return false;
        }
        self.recalculate(&steps);
        self.undo.push(Edit { steps, before, after });
        self.redo.clear();
        let mut size = 0;
        let kept = self.undo.iter().rev().take(MOST_EDITS).take_while(|edit| {
            size += edit.steps.len();
            size <= MOST_STEPS
        });
        // The newest edit can always be undone, however large.
        let kept = kept.count().max(1);
        self.undo.drain(..self.undo.len() - kept);
        true
    }

    /// Gives back what was selected before the edit.
    pub fn undo(&mut self) -> Option<Selection> {
        let edit = self.undo.pop()?;
        edit.steps.iter().rev().for_each(|step| self.take(step, false));
        self.recalculate(&edit.steps);
        let before = edit.before;
        self.redo.push(edit);
        Some(before)
    }

    pub fn redo(&mut self) -> Option<Selection> {
        let edit = self.redo.pop()?;
        edit.steps.iter().for_each(|step| self.take(step, true));
        self.recalculate(&edit.steps);
        let after = edit.after;
        self.undo.push(edit);
        Some(after)
    }

    fn take(&mut self, step: &Step, forward: bool) {
        let Contents { columns, shape, .. } = &mut self.contents;
        match step {
            Step::Cell { at, before, after } => put(columns, *at, if forward { after } else { before }.clone()),
            Step::Gap { axis, at, count, open } => gap(columns, *axis, *at, *count, *open == forward),
            Step::Shape { before, after } => *shape = if forward { after } else { before }.clone(),
        }
    }

    fn recalculate(&mut self, steps: &[Step]) {
        self.calculator.rows = self.contents.shape.rows;
        self.calculator.columns = self.contents.shape.columns;
        if steps.iter().any(|step| matches!(step, Step::Gap { .. })) {
            self.calculator.load(inputs(&self.contents));
            return;
        }
        let mut changed = BTreeMap::new();
        for step in steps {
            let Step::Cell { at, before, after } = step else { continue };
            // Bold or a colour changes nothing about the value.
            let input = |cell: &Option<Rc<Cell>>| cell.as_ref().map(|cell| (cell.typed.clone(), cell.is_text()));
            let blank = (None, false);
            if input(before).unwrap_or_else(|| blank.clone()) != input(after).unwrap_or(blank) {
                changed.insert(*at, input_of(self.cell(*at)));
            }
        }
        self.calculator.update(changed);
    }
}

fn inputs(contents: &Contents) -> impl Iterator<Item = (Position, Input)> {
    let columns = (0..).zip(&contents.columns);
    let cells =
        columns.flat_map(|(col, column)| column.iter().map(move |(row, cell)| (Position::new(*row, col), cell)));
    cells.filter(|(_, cell)| !cell.text().is_empty()).map(|(at, cell)| (at, input_of(Some(cell))))
}

fn put(columns: &mut Vec<Column>, at: Position, cell: Option<Rc<Cell>>) {
    let col = at.col as usize;
    match cell {
        Some(cell) => {
            if columns.len() <= col {
                columns.resize_with(col + 1, Column::new);
            }
            columns[col].insert(at.row, cell);
        }
        None => {
            columns.get_mut(col).map(|column| column.remove(&at.row));
        }
    }
}

fn gap(columns: &mut Vec<Column>, axis: Axis, at: i32, count: i32, open: bool) {
    if axis == Axis::Row {
        for column in columns {
            let mut behind = column.split_off(&at);
            if !open {
                behind = behind.split_off(&(at + count));
            }
            let by = if open { count } else { -count };
            column.extend(behind.into_iter().map(|(row, cell)| (row + by, cell)));
        }
        return;
    }
    let (at, count) = (at as usize, count as usize);
    if columns.len() > at {
        let end = if open { at } else { columns.len().min(at + count) };
        let new = if open { count } else { 0 };
        columns.splice(at..end, std::iter::repeat_with(Column::new).take(new));
    }
}

/// What an edit works with. Changes show at once, values only once the edit is done.
pub struct Draft<'a> {
    pub table: &'a mut Table,
    steps: Vec<Step>,
}

impl Draft<'_> {
    fn add(&mut self, step: Step) {
        self.table.take(&step, true);
        self.steps.push(step);
    }

    pub fn set(&mut self, at: Position, cell: Option<Rc<Cell>>) {
        let before = self.table.cell(at).cloned();
        let after = cell.filter(|cell| !cell.is_empty());
        if before == after {
            return;
        }
        self.add(Step::Cell { at, before, after });
        let Shape { rows, columns, .. } = *self.table.shape();
        if at.row >= rows || at.col >= columns {
            self.shape(|shape| {
                shape.rows = rows.max(at.row + 1);
                shape.columns = columns.max(at.col + 1);
            });
        }
    }

    /// Changes something about a cell, also about one that is still empty.
    pub fn patch(&mut self, at: Position, change: impl FnOnce(Cell) -> Cell) {
        let cell = self.table.cell(at).map(|cell| (**cell).clone()).unwrap_or_default();
        self.set(at, Some(Rc::new(change(cell))));
    }

    pub fn gap(&mut self, axis: Axis, at: i32, count: i32, open: bool) {
        self.add(Step::Gap { axis, at, count, open });
    }

    pub fn shape(&mut self, change: impl FnOnce(&mut Shape)) {
        let before = self.table.shape().clone();
        let mut after = before.clone();
        change(&mut after);
        if before != after {
            self.add(Step::Shape { before, after });
        }
    }
}

#[cfg(test)]
mod tests;
