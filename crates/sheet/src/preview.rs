//! A sheet as plain text, for showing it inside another note and for export.

use serde_json::Value;

use crate::address::Position;
use crate::dates::today;
use crate::format::Kind;
use crate::numbers::is_space;
use crate::table::Table;

/// The shown values of the top left part that is in use. All rows have the same length.
pub fn texts(content: &Value, most_rows: i32, most_columns: i32) -> Vec<Vec<String>> {
    let table = Table::new(content, today());
    let Some(used) = table.used() else { return Vec::new() };
    let (rows, columns) = (used.height().min(most_rows), used.width().min(most_columns));
    let row = |row| (0..columns).map(|col| table.shown(Position::new(row, col)).text.to_string()).collect();
    (0..rows).map(row).collect()
}

/// Values as shown, but without commas between thousands, which other programs may read as decimals.
pub fn to_csv(content: &Value) -> String {
    let table = Table::new(content, today());
    let Some(used) = table.used() else { return String::new() };
    let field = |row, col| {
        let shown = table.shown(Position::new(row, col));
        let plain = if shown.kind == Kind::Number { shown.text.replace(',', "") } else { shown.text.to_string() };
        let needs_quotes =
            plain.contains(['"', ',', '\r', '\n']) || plain.starts_with(is_space) || plain.ends_with(is_space);
        if needs_quotes { format!("\"{}\"", plain.replace('"', "\"\"")) } else { plain }
    };
    let line = |row| (0..=used.right).map(|col| field(row, col)).collect::<Vec<_>>().join(",") + "\r\n";
    (0..=used.bottom).map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn content() -> Value {
        json!({ "type": "sheet", "cells": {
            "A1": { "v": "Chapter" },
            "B1": { "v": "Words, so far" },
            "A2": { "v": "One \"first\"" },
            "B2": { "v": "1,200" },
            "B3": { "v": "=B2*2", "format": "number", "decimals": 1 },
            "D3": { "v": "2026-12-24" },
            "K40": { "v": "beyond", "fill": 1 },
        } })
    }

    #[test]
    fn the_top_left_part_is_shown() {
        assert_eq!(
            texts(&content(), 3, 4),
            [
                ["Chapter", "Words, so far", "", ""],
                ["One \"first\"", "1,200", "", ""],
                ["", "2,400.0", "", "2026-12-24"]
            ]
        );
        assert_eq!(texts(&content(), 20, 8).len(), 20);
        assert!(texts(&json!({}), 20, 8).is_empty());
    }

    #[test]
    fn csv_can_be_read_by_other_programs() {
        let mut content = content();
        content["cells"].as_object_mut().unwrap().remove("K40");
        let expected = "Chapter,\"Words, so far\",,\r\n\"One \"\"first\"\"\",1200,,\r\n,2400.0,,2026-12-24\r\n";
        assert_eq!(to_csv(&content), expected);
        assert_eq!(to_csv(&json!({})), "");
    }
}
