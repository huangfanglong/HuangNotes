//! Edits of a table, what they leave behind, and the way back.

use super::*;
use crate::content::{Format, Look};
use crate::edits::*;
use crate::fill::Mode;
use crate::typing::read_name;
use serde_json::json;

/// Cells are given as in a note, or only as their text.
fn open_with(cells: Json, more: Json) -> Table {
    let cell = |cell: &Json| if cell.is_string() { json!({ "v": cell }) } else { cell.clone() };
    let cells: serde_json::Map<String, Json> =
        cells.as_object().unwrap().iter().map(|(name, value)| (name.clone(), cell(value))).collect();
    let mut content = more;
    content["cells"] = cells.into();
    Table::new(&content, 46380)
}

fn open(cells: Json) -> Table {
    open_with(cells, json!({}))
}

fn area(name: &str) -> Range {
    read_name(name).unwrap()
}

fn place(name: &str) -> Position {
    area(name).start()
}

fn edit(table: &mut Table, work: impl FnOnce(&mut Draft)) -> bool {
    table.edit(work, Selection::default(), Selection::default())
}

fn type_in(table: &mut Table, name: &str, text: &str) -> bool {
    edit(table, |draft| type_text(draft, area(name), text, place(name)))
}

fn shown(table: &Table, names: &str) -> Vec<String> {
    names.split(' ').map(|name| table.shown(place(name)).text.to_string()).collect()
}

fn texts(table: &Table, names: &str) -> Vec<String> {
    names.split(' ').map(|name| table.text(place(name)).to_owned()).collect()
}

fn stored(table: &Table) -> Json {
    table.write(None)["cells"].clone()
}

#[test]
fn it_starts_from_nothing() {
    let empty = json!({ "type": "sheet", "cells": {}, "widths": {}, "rows": 200, "columns": 26,
        "frozenRows": 0, "frozenColumns": 0 });
    assert_eq!(open(json!({})).write(None), empty);
    assert_eq!(Table::new(&json!({}), 0).shape().rows, 200);
}

#[test]
fn what_it_does_not_know_is_kept_and_results_are_never_stored() {
    let content = json!({
        "type": "sheet",
        "cells": {
            "B2": { "v": "=SUM(A1:A9)", "bold": true, "format": "number", "decimals": 2, "note": { "by": "later version" } },
            "ZZZZ9": { "v": "far" },
            "A1": { "v": "4" },
        },
        "widths": { "A": 160 },
        "rows": 300,
        "columns": 26,
        "frozenRows": 1,
        "frozenColumns": 0,
        "files": ["abc"],
        "future": 1,
    });
    let table = Table::new(&content, 0);
    assert_eq!(shown(&table, "B2"), ["4.00"]);
    assert_eq!(table.write(None), content);
}

#[test]
fn what_is_still_being_typed_is_included_without_changing_the_sheet() {
    let table = open(json!({ "A1": { "v": "old", "bold": true } }));
    let cells = |typing| table.write(typing)["cells"].clone();
    assert_eq!(cells(Some((place("A1"), "new"))), json!({ "A1": { "v": "new", "bold": true } }));
    assert_eq!(
        cells(Some((place("C8"), "more"))),
        json!({ "A1": { "v": "old", "bold": true }, "C8": { "v": "more" } })
    );
    assert_eq!(cells(None), json!({ "A1": { "v": "old", "bold": true } }));
}

#[test]
fn it_grows_to_hold_what_is_stored_or_typed() {
    let mut table = open(json!({ "AB500": "x" }));
    assert_eq!((table.shape().rows, table.shape().columns), (500, 28));
    type_in(&mut table, "A600", "y");
    assert_eq!(table.shape().rows, 600);
    table.undo();
    assert_eq!(table.shape().rows, 500);
}

#[test]
fn a_plain_value_shows_as_it_was_typed_and_its_result_in_formulas() {
    let table = open(json!({ "A1": "1,200", "A2": "12.50%", "A3": "24 Dec 1923", "A4": "007", "A5": "'5",
        "A6": "=A1+A4", "A7": "=A3+1", "A8": "=1/3", "A9": "=A5&\"!\"" }));
    assert_eq!(
        shown(&table, "A1 A2 A3 A4 A5 A6 A7 A8 A9"),
        ["1,200", "12.50%", "24 Dec 1923", "007", "5", "1207", "1923-12-25", "0.3333333333", "5!"]
    );
}

#[test]
fn numbers_are_written_in_the_chosen_format() {
    let table = open(json!({
        "A1": { "v": "1234.5", "format": "number" },
        "A2": { "v": "1234.5", "format": "number", "decimals": 2 },
        "A3": { "v": "-1234567.891", "format": "number", "decimals": 0 },
        "A4": { "v": "0.1234", "format": "percent" },
        "A5": { "v": "0.1234", "format": "percent", "decimals": 0 },
        "A6": { "v": "46380", "format": "date" },
        "A7": { "v": "=1+1", "format": "text" },
        "A8": { "v": "2", "decimals": 2 },
        "A9": { "v": "word", "format": "number" },
    }));
    assert_eq!(
        shown(&table, "A1 A2 A3 A4 A5 A6 A7 A8 A9"),
        ["1,234.5", "1,234.50", "-1,234,568", "12.34%", "12%", "2026-12-24", "=1+1", "2.00", "word"]
    );
}

#[test]
fn a_bare_number_in_a_percent_cell_is_a_percentage() {
    let mut table = open(json!({ "A1": { "format": "percent" }, "A2": { "v": "0.5", "format": "percent" } }));
    type_in(&mut table, "A1", "50");
    type_in(&mut table, "A2", "0.6");
    assert_eq!(texts(&table, "A1 A2"), ["50%", "0.6"]);
    assert_eq!(shown(&table, "A1 A2"), ["50%", "60%"]);
}

#[test]
fn a_cell_that_becomes_text_is_worked_out_again() {
    let mut table = open(json!({ "A1": "5", "B1": "=SUM(A1)" }));
    let as_text = |look| Look { format: Some(Format::Text), ..look };
    edit(&mut table, |draft| format_cells(draft, area("A1"), as_text));
    assert_eq!(shown(&table, "B1"), ["0"]);
}

fn lines() -> Json {
    json!({ "A1": "n", "A2": "1", "A3": "2", "A4": "3", "B4": "=SUM(A2:A4)", "C1": "=A4*2",
        "C4": { "v": "9", "bold": true, "format": "percent" } })
}

#[test]
fn rows_are_inserted_with_references_and_looks() {
    let mut table = open_with(lines(), json!({ "frozenRows": 1 }));
    edit(&mut table, |draft| assert!(insert_lines(draft, Axis::Row, 3, 2, 3)));
    assert_eq!(texts(&table, "A6 B6 C1"), ["3", "=SUM(A2:A6)", "=A6*2"]);
    assert_eq!(shown(&table, "B6 C1"), ["6", "6"]);
    assert_eq!(stored(&table)["C4"], json!({ "bold": true, "format": "percent" }));
    assert_eq!((table.shape().rows, table.shape().frozen_rows), (202, 1));
    table.undo();
    assert_eq!(stored(&table), stored(&open(lines())));
    assert_eq!(shown(&table, "B4"), ["6"]);
    table.redo();
    assert_eq!(shown(&table, "B6"), ["6"]);
}

#[test]
fn rows_are_deleted() {
    let mut table = open(lines());
    edit(&mut table, |draft| remove_lines(draft, Axis::Row, 2, 2));
    assert_eq!((texts(&table, "C1"), shown(&table, "C1")), (vec!["=#REF!*2".to_owned()], vec!["#REF!".to_owned()]));
    assert_eq!(table.shape().rows, 198);
    table.undo();
    assert_eq!(stored(&table), stored(&open(lines())));
    edit(&mut table, |draft| remove_lines(draft, Axis::Row, 1, 1));
    assert_eq!((texts(&table, "B3"), shown(&table, "B3")), (vec!["=SUM(A2:A3)".to_owned()], vec!["5".to_owned()]));
}

#[test]
fn widths_and_frozen_columns_move_along() {
    let mut table = open_with(json!({ "C1": "x" }), json!({ "widths": { "A": 50, "C": 160 }, "frozenColumns": 2 }));
    let widths = |table: &Table| table.write(None)["widths"].clone();
    edit(&mut table, |draft| assert!(insert_lines(draft, Axis::Col, 1, 2, 0)));
    assert_eq!(widths(&table), json!({ "A": 50, "B": 50, "C": 50, "E": 160 }));
    assert_eq!(table.shape().frozen_columns, 4);
    edit(&mut table, |draft| remove_lines(draft, Axis::Col, 0, 3));
    assert_eq!(widths(&table), json!({ "B": 160 }));
    assert_eq!(table.shape().frozen_columns, 1);
    table.undo();
    table.undo();
    assert_eq!(widths(&table), json!({ "A": 50, "C": 160 }));
}

#[test]
fn no_cell_is_pushed_off_the_largest_sheet() {
    let mut table = open(json!({ "A100000": "last" }));
    assert!(!edit(&mut table, |draft| assert!(!insert_lines(draft, Axis::Row, 0, 1, 0))));
}

#[test]
fn formulas_follow_cells_that_were_cut() {
    let mut table = open(json!({ "A1": "1", "A2": "2", "B1": "=SUM(A1:A2)", "C1": "=B1+A1" }));
    edit(&mut table, |draft| move_cells(draft, area("A1:B2"), place("A2")));
    assert_eq!(texts(&table, "A1 A2 A3 B2 C1"), ["", "1", "2", "=SUM(A2:A3)", "=B2+A2"]);
    assert_eq!(shown(&table, "C1"), ["4"]);
    table.undo();
    assert_eq!(texts(&table, "A1 B1 C1"), ["1", "=SUM(A1:A2)", "=B1+A1"]);
}

fn block(cells: Json, from: Option<Position>) -> Block {
    let row = cells.as_array().unwrap().iter().map(|cell| Cell::read(cell).map(Rc::new)).collect();
    Block { rows: vec![row], from }
}

#[test]
fn copied_formulas_shift_and_a_block_repeats() {
    let mut table = open(json!({ "A1": "1", "A2": "2", "A3": "3" }));
    let formula = block(json!([{ "v": "=A1*$A$1", "bold": true }]), Some(place("B1")));
    let range = landing(&formula, area("B1:B3"));
    edit(&mut table, |draft| paste_cells(draft, &formula, range));
    assert_eq!(texts(&table, "B1 B2 B3"), ["=A1*$A$1", "=A2*$A$1", "=A3*$A$1"]);
    let pair = block(json!([{ "v": "x" }, { "v": "y" }]), None);
    assert_eq!(landing(&pair, area("D1:D3")), area("D1:E3"));
    assert_eq!(landing(&pair, area("D1:F1")), area("D1:E1"));
}

#[test]
fn pasted_text_takes_on_the_look_of_the_cells_it_lands_in() {
    let mut table = open(json!({ "A1": { "v": "old", "fill": 2 }, "B1": "gone" }));
    let text = block(json!([{ "v": "new" }, {}]), None);
    edit(&mut table, |draft| paste_cells(draft, &text, area("A1:B1")));
    assert_eq!(stored(&table), json!({ "A1": { "v": "new", "fill": 2 } }));
}

#[test]
fn a_formula_is_filled_down() {
    let mut table = open(json!({ "A1": "1", "A2": "2", "A3": "3", "B1": "=A1*10", "C1": "1", "C2": "2" }));
    edit(&mut table, |draft| fill_cells(draft, area("B1"), area("B1:B3"), Mode::Auto));
    edit(&mut table, |draft| fill_cells(draft, area("C1:C2"), area("C1:C4"), Mode::Auto));
    assert_eq!((texts(&table, "B3 C4"), shown(&table, "B3")), (vec!["=A3*10".into(), "4".into()], vec!["30".into()]));
}

#[test]
fn rows_are_sorted_and_formulas_keep_to_theirs() {
    let mut table = open(json!({ "A1": "Chapter 10", "B1": "3", "C1": "=B1*2", "A2": "Chapter 9", "B2": "1",
        "C2": "=B2*2", "B3": "2", "C3": "=B3*2", "A4": "chapter 1", "B4": "4", "C4": "=B4*2" }));
    let mut sort = |by, descending| {
        edit(&mut table, |draft| sort_rows(draft, area("A1:C4"), by, descending));
        (texts(&table, "A1 A2 A3 A4 B1 B2 B3 B4 C1"), shown(&table, "C1 C2 C3 C4"))
    };
    let (cells, results) = sort(0, false);
    assert_eq!(cells[..4], ["chapter 1", "Chapter 9", "Chapter 10", ""]);
    assert_eq!((results, &cells[8][..]), (vec!["8".into(), "2".into(), "6".into(), "4".into()], "=B1*2"));
    assert_eq!(sort(1, true).0[4..8], ["4", "3", "2", "1"]);
    let (cells, _) = sort(0, true);
    assert_eq!((&cells[0][..], &cells[3][..]), ("Chapter 10", ""));
    for _ in 0..3 {
        table.undo();
    }
    assert_eq!(texts(&table, "A1 B3 C3"), ["Chapter 10", "2", "=B3*2"]);
}

#[test]
fn undoing_goes_back_and_forth_step_by_step() {
    let mut table = open(json!({ "A1": "1", "B1": "=A1" }));
    type_in(&mut table, "A1", "2");
    type_in(&mut table, "A1", "3");
    edit(&mut table, |draft| clear_text(draft, area("A1:B1")));
    assert_eq!(shown(&table, "A1 B1"), ["", ""]);
    table.undo();
    assert_eq!(shown(&table, "A1 B1"), ["3", "3"]);
    table.undo();
    assert_eq!(shown(&table, "B1"), ["2"]);
    table.redo();
    assert_eq!(shown(&table, "B1"), ["3"]);
    type_in(&mut table, "A1", "9");
    assert_eq!(table.redo(), None);
    (0..3).for_each(|_| assert!(table.undo().is_some()));
    assert_eq!(shown(&table, "B1"), ["1"]);
    assert_eq!(table.undo(), None);
}

#[test]
fn an_edit_that_changes_nothing_is_no_step() {
    let mut table = open(json!({ "A1": "x" }));
    assert!(!type_in(&mut table, "A1", "x"));
    assert_eq!(table.undo(), None);
}

#[test]
fn only_so_many_edits_can_be_undone() {
    let mut table = open(json!({}));
    for n in 0..=MOST_EDITS {
        type_in(&mut table, "A1", &n.to_string());
    }
    let undone = std::iter::from_fn(|| table.undo()).count();
    assert_eq!((undone, shown(&table, "A1")), (MOST_EDITS, vec!["0".to_owned()]));
}
