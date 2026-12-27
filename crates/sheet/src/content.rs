//! The stored form of a sheet. Whatever this version doesn't know is kept as it is.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::{Map, Value};

use crate::address::{MAX_COLUMNS, MAX_ROWS, Position, column_index, column_name, is_column_name};
use crate::numbers;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Number,
    Percent,
    Date,
    Text,
}

impl Align {
    const NAMES: [(&'static str, Self); 3] = [("left", Self::Left), ("center", Self::Center), ("right", Self::Right)];

    pub fn name(self) -> &'static str {
        name_of(&Self::NAMES, self)
    }
}

impl Format {
    const NAMES: [(&'static str, Self); 4] =
        [("number", Self::Number), ("percent", Self::Percent), ("date", Self::Date), ("text", Self::Text)];

    pub fn name(self) -> &'static str {
        name_of(&Self::NAMES, self)
    }
}

fn name_of<T: PartialEq>(names: &[(&'static str, T)], wanted: T) -> &'static str {
    names.iter().find(|(_, one)| *one == wanted).map_or("", |(name, _)| name)
}

fn named<T: Copy>(names: &[(&'static str, T)], value: &Value) -> Option<T> {
    let name = value.as_str()?;
    names.iter().find(|(known, _)| *known == name).map(|(_, one)| *one)
}

pub const MOST_DECIMALS: u8 = 10;

/// Never changed in place: the history shares cells with the table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    /// What was typed.
    pub typed: Option<Rc<str>>,
    pub bold: bool,
    pub align: Option<Align>,
    pub format: Option<Format>,
    pub decimals: Option<u8>,
    /// The number of a marker, from 1.
    pub fill: Option<u8>,
    /// Entries by other versions, and those that make no sense to this one.
    pub others: Option<Rc<Map<String, Value>>>,
}

/// What a value from outside is as text, as JavaScript writes it.
fn written(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(truth) => truth.to_string(),
        Value::Number(n) => numbers::text(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => text.clone(),
        Value::Array(list) => {
            let one = |value: &Value| if value.is_null() { String::new() } else { written(value) };
            list.iter().map(one).collect::<Vec<_>>().join(",")
        }
        Value::Object(_) => "[object Object]".into(),
    }
}

impl Cell {
    pub fn with_text(text: &str) -> Self {
        Self { typed: Some(text.into()), ..Self::default() }
    }

    /// What was typed, or nothing.
    pub fn text(&self) -> &str {
        self.typed.as_deref().unwrap_or_default()
    }

    pub fn is_text(&self) -> bool {
        self.format == Some(Format::Text)
    }

    /// A cell from outside. What was typed has to be text.
    pub fn read(value: &Value) -> Option<Self> {
        let Value::Object(entries) = value else { return None };
        let mut cell = Self::default();
        let mut others = Map::new();
        for (name, value) in entries {
            let whole = |most: u8| value.as_f64().filter(|n| n.fract() == 0.0 && (0.0..=f64::from(most)).contains(n));
            let known = match name.as_str() {
                "v" => {
                    cell.typed = Some(value.as_str().map_or_else(|| written(value).into(), Into::into));
                    true
                }
                "bold" => {
                    cell.bold = *value == Value::Bool(true);
                    cell.bold
                }
                "align" => {
                    cell.align = named(&Align::NAMES, value);
                    cell.align.is_some()
                }
                "format" => {
                    cell.format = named(&Format::NAMES, value);
                    cell.format.is_some()
                }
                "decimals" => {
                    cell.decimals = whole(MOST_DECIMALS).map(|n| n as u8);
                    cell.decimals.is_some()
                }
                "fill" => {
                    cell.fill = whole(4).map(|n| n as u8).filter(|n| *n > 0);
                    cell.fill.is_some()
                }
                _ => false,
            };
            if !known {
                others.insert(name.clone(), value.clone());
            }
        }
        cell.others = (!others.is_empty()).then(|| Rc::new(others));
        Some(cell)
    }

    pub fn write(&self) -> Value {
        let mut entries = self.others.as_deref().cloned().unwrap_or_default();
        let mut put = |name: &str, value: Value| drop(entries.insert(name.into(), value));
        if let Some(typed) = &self.typed {
            put("v", (**typed).into());
        }
        if self.bold {
            put("bold", true.into());
        }
        if let Some(align) = self.align {
            put("align", align.name().into());
        }
        if let Some(format) = self.format {
            put("format", format.name().into());
        }
        if let Some(decimals) = self.decimals {
            put("decimals", decimals.into());
        }
        if let Some(fill) = self.fill {
            put("fill", fill.into());
        }
        Value::Object(entries)
    }

    /// An entry that this version doesn't know or couldn't read.
    pub fn other(&self, name: &str) -> Option<&Value> {
        self.others.as_deref()?.get(name)
    }

    /// Without anything worth storing.
    pub fn is_empty(&self) -> bool {
        let others = self.others.as_deref().is_some_and(|others| others.values().any(|value| value != ""));
        self.text().is_empty() && !others && self.look() == Look::default()
    }

    pub fn look(&self) -> Look {
        Look { bold: self.bold, align: self.align, format: self.format, decimals: self.decimals, fill: self.fill }
    }

    /// The same cell with another look. What another version said about it goes, too.
    pub fn with_look(mut self, look: Look) -> Self {
        let Look { bold, align, format, decimals, fill } = look;
        let changed = [
            ("bold", bold != self.bold),
            ("align", align != self.align),
            ("format", format != self.format),
            ("decimals", decimals != self.decimals),
            ("fill", fill != self.fill),
        ];
        for (name, _) in changed.into_iter().filter(|(_, changed)| *changed) {
            self.forget(name);
        }
        Self { bold, align, format, decimals, fill, ..self }
    }

    /// Takes away an entry that this version couldn't read.
    fn forget(&mut self, name: &str) {
        if self.others.as_deref().is_some_and(|others| others.contains_key(name)) {
            let mut others = self.others.as_deref().cloned().unwrap_or_default();
            others.remove(name);
            self.others = (!others.is_empty()).then(|| Rc::new(others));
        }
    }

    /// Without any of the looks that somebody can choose.
    pub fn plain(mut self) -> Self {
        ["bold", "align", "format", "decimals", "fill"].iter().for_each(|name| self.forget(name));
        self.with_look(Look::default())
    }
}

/// How somebody wants a cell to look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub bold: bool,
    pub align: Option<Align>,
    pub format: Option<Format>,
    pub decimals: Option<u8>,
    pub fill: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub rows: i32,
    pub columns: i32,
    pub frozen_rows: i32,
    pub frozen_columns: i32,
    /// In pixels, for columns that don't have the usual width.
    pub widths: Rc<BTreeMap<i32, i32>>,
}

/// The cells of a column by their rows.
pub type Column = BTreeMap<i32, Rc<Cell>>;

#[derive(Clone, Debug, Default)]
pub struct Contents {
    pub columns: Vec<Column>,
    pub shape: Shape,
    /// Other entries of the note.
    rest: Map<String, Value>,
    /// Cells beyond the largest sheet, and what isn't a cell.
    strays: Map<String, Value>,
}

pub const ROWS: i32 = 200;
pub const COLUMNS: i32 = 26;
pub const NARROWEST: i32 = 24;
pub const WIDEST: i32 = 1200;

fn count(value: Option<&Value>, otherwise: i32, most: i32) -> i32 {
    value.and_then(Value::as_f64).map_or(otherwise, |n| n.floor().clamp(0.0, f64::from(most)) as i32)
}

impl Contents {
    pub fn read(content: &Value) -> Self {
        let mut rest = content.as_object().cloned().unwrap_or_default();
        rest.remove("type");
        let mut entries = |name: &str| match rest.remove(name) {
            Some(Value::Object(entries)) => entries,
            _ => Map::new(),
        };
        let mut columns: Vec<Column> = Vec::new();
        let mut strays = Map::new();
        let mut bottom = 0;
        for (name, value) in entries("cells") {
            let (Some(at), Some(cell)) = (Position::read(&name), Cell::read(&value)) else {
                strays.insert(name, value);
                continue;
            };
            let col = at.col as usize;
            if columns.len() <= col {
                columns.resize_with(col + 1, Column::new);
            }
            columns[col].insert(at.row, Rc::new(cell));
            bottom = bottom.max(at.row + 1);
        }
        let widths = entries("widths").into_iter().filter(|(name, _)| is_column_name(name)).map(|(name, size)| {
            let size = count(Some(&size), 0, WIDEST).max(NARROWEST);
            (column_index(&name), size)
        });
        let widths = widths.filter(|(col, _)| *col < MAX_COLUMNS).collect();
        let mut number = |name: &str, otherwise, most| count(rest.remove(name).as_ref(), otherwise, most);
        let shape = Shape {
            rows: number("rows", ROWS, MAX_ROWS).max(bottom).max(1),
            columns: number("columns", COLUMNS, MAX_COLUMNS).max(columns.len() as i32).max(1),
            frozen_rows: number("frozenRows", 0, MAX_ROWS),
            frozen_columns: number("frozenColumns", 0, MAX_COLUMNS),
            widths: Rc::new(widths),
        };
        Self { columns, shape, rest, strays }
    }

    pub fn write(&self) -> Value {
        let mut cells = self.strays.clone();
        for (col, column) in (0..).zip(&self.columns) {
            for (row, cell) in column.iter().filter(|(_, cell)| !cell.is_empty()) {
                cells.insert(Position::new(*row, col).name(), cell.write());
            }
        }
        let Shape { rows, columns, frozen_rows, frozen_columns, widths } = &self.shape;
        let widths: Map<String, Value> = widths.iter().map(|(col, size)| (column_name(*col), (*size).into())).collect();
        let mut out = self.rest.clone();
        let known: [(&str, Value); 7] = [
            ("type", "sheet".into()),
            ("cells", cells.into()),
            ("widths", widths.into()),
            ("rows", (*rows).into()),
            ("columns", (*columns).into()),
            ("frozenRows", (*frozen_rows).into()),
            ("frozenColumns", (*frozen_columns).into()),
        ];
        out.extend(known.map(|(name, value)| (name.to_owned(), value)));
        Value::Object(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn odd_entries_stay_until_they_are_replaced() {
        let odd = json!({ "v": 5, "bold": false, "align": "justify", "decimals": 99, "fill": 7, "note": { "by": 1 } });
        let cell = Cell::read(&odd).unwrap();
        assert_eq!((cell.text(), cell.look()), ("5", Look::default()));
        let mut kept = odd;
        kept["v"] = json!("5");
        assert_eq!(cell.write(), kept);
        let bold = cell.clone().with_look(Look { bold: true, ..cell.look() });
        kept["bold"] = json!(true);
        assert_eq!(bold.write(), kept);
        assert_eq!(bold.plain().write(), json!({ "v": "5", "note": { "by": 1 } }));
    }

    #[test]
    fn nothing_from_outside_is_too_strange() {
        for content in [
            json!(null),
            json!([1]),
            json!({ "cells": 7, "widths": [], "rows": "many", "columns": -4 }),
            json!({ "cells": { "A1": null, "a1": [], "?": {}, "A99999999": { "v": 1 } }, "rows": 1e99, "frozenRows": 2.9 }),
        ] {
            let read = Contents::read(&content);
            assert!(read.shape.rows >= 1 && read.shape.columns >= 1);
            assert_eq!(Contents::read(&read.write()).write(), read.write());
        }
        let read = Contents::read(&json!({ "widths": { "A": 3, "B": 99999, "C": 100.7, "ZZZ": 50, "7": 1 } }));
        assert_eq!(read.write()["widths"], json!({ "A": 24, "B": 1200, "C": 100 }));
    }
}
