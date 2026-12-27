//! Cells on the clipboard. Other programs get tab-separated text and an HTML table; this
//! app adds the cells themselves, so formulas can shift.

use std::rc::Rc;

use serde_json::{Value, json};

use crate::address::{MAX_COLUMNS, MAX_ROWS, Position};
use crate::content::{Align, Cell};
use crate::edits::Block;
use crate::format::{Kind, Shown};
use crate::html::{Tag, attribute, decode, next_tag};
use crate::numbers::{self, trim};

pub const TYPE: &str = "application/x-huangnotes-sheet";

pub struct Copied {
    pub cell: Option<Rc<Cell>>,
    pub shown: Shown,
}

const ENDS: [char; 3] = ['\t', '\r', '\n'];

/// Excel and Google Sheets put quotes around a cell only when it needs them.
fn quoted(text: &str) -> String {
    if text.contains(ENDS) || text.starts_with('"') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.into()
    }
}

pub fn write_text(rows: &[Vec<Copied>]) -> String {
    let line = |row: &Vec<Copied>| row.iter().map(|copied| quoted(&copied.shown.text)).collect::<Vec<_>>().join("\t");
    rows.iter().map(line).collect::<Vec<_>>().join("\r\n")
}

pub fn write_html(rows: &[Vec<Copied>]) -> String {
    let cell = |Copied { cell, shown }: &Copied| {
        let mut style = Vec::new();
        if cell.as_ref().is_some_and(|cell| cell.bold) {
            style.push("font-weight:700".to_owned());
        }
        if let Some(align) = cell.as_ref().and_then(|cell| cell.align) {
            style.push(format!("text-align:{}", align.name()));
        }
        // Keeps Excel from turning 007 into 7.
        if shown.kind == Kind::Text && numbers::parse(&shown.text).is_some() {
            style.push("mso-number-format:'\\@'".into());
        }
        let style = if style.is_empty() { String::new() } else { format!(" style=\"{}\"", style.join(";")) };
        let text = shown.text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        // Excel would start a new cell at a plain line break.
        let text = unify(&text).replace('\n', "<br style=\"mso-data-placement:same-cell\">");
        format!("<td{style}>{text}</td>")
    };
    let row = |row: &Vec<Copied>| format!("<tr>{}</tr>", row.iter().map(cell).collect::<String>());
    format!("<table>{}</table>", rows.iter().map(row).collect::<String>())
}

/// With the same line ends everywhere. Clipboards change them on the way.
pub fn unify(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The place behind the closing quote of a quoted cell.
fn closing(text: &str, start: usize) -> Option<usize> {
    let mut at = start + text[start..].strip_prefix('"').map(|_| 1)?;
    loop {
        at += text[at..].find('"')? + 1;
        match text[at..].chars().next() {
            Some('"') => at += 1,
            Some(next) if !ENDS.contains(&next) => return None,
            _ => return Some(at),
        }
    }
}

/// Reads tab-separated text. Quotes are taken away only where they hold a tab, a line break
/// or a doubled quote: a line of dialogue keeps its own.
pub fn read_text(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![Vec::new()];
    let mut at = 0;
    loop {
        let inner = closing(text, at).map(|end| (end, &text[at + 1..end - 1]));
        let (end, value) = match inner.filter(|(_, inner)| inner.contains(ENDS) || inner.contains("\"\"")) {
            Some((end, inner)) => (end, unify(&inner.replace("\"\"", "\""))),
            None => {
                let end = text[at..].find(ENDS).map_or(text.len(), |length| at + length);
                (end, text[at..end].to_owned())
            }
        };
        rows.last_mut().into_iter().for_each(|row| row.push(value.clone()));
        let rest = &text[end..];
        if rest.is_empty() {
            break;
        }
        if !rest.starts_with('\t') {
            rows.push(Vec::new());
        }
        at = end + if rest.starts_with("\r\n") { 2 } else { 1 };
    }
    // Excel ends the last row with a line break as well.
    if rows.len() > 1 && rows.last().is_some_and(|row| row.len() == 1 && row[0].is_empty()) {
        rows.pop();
    }
    rows
}

const BLOCKS: [&str; 12] = ["p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre"];
/// More cells than this don't come from a table that somebody made.
const MOST_CELLS: usize = 1_000_000;

/// A cell whose end wasn't read yet.
struct Open {
    text: String,
    bold: bool,
    centered: bool,
    row: usize,
    col: usize,
}

#[derive(Default)]
struct Rows {
    all: Vec<Vec<Option<Cell>>>,
    open: Option<Open>,
    count: usize,
}

impl Rows {
    fn close(&mut self) {
        let Some(open) = self.open.take() else { return };
        // Spaces around a line break belong to the way the HTML is written.
        let lines: Vec<&str> = open.text.split('\n').map(|line| line.trim_matches(' ')).collect();
        let text = lines.join("\n");
        let text = trim(&text);
        let mut cell = Cell::with_text(text);
        cell.bold = open.bold && !text.is_empty();
        // Excel aligns every number to the right, which they are here anyway.
        cell.align = (open.centered && !text.is_empty()).then_some(Align::Center);
        self.all[open.row][open.col] = Some(cell);
    }

    /// Begins a cell in this row, behind those that others above reach into.
    fn start(&mut self, row: usize, attributes: &str, is_heading: bool) -> Option<()> {
        self.close();
        let span = |name| attribute(attributes, name).parse::<usize>().unwrap_or(1).clamp(1, 1000);
        let (height, width) = (span("rowspan"), span("colspan"));
        self.count += height * width;
        if self.count > MOST_CELLS {
            return None;
        }
        if self.all.len() < row + height {
            self.all.resize_with(row + height, Vec::new);
        }
        let col = self.all[row].iter().position(Option::is_none).unwrap_or(self.all[row].len());
        for cells in &mut self.all[row..row + height] {
            if cells.len() < col + width {
                cells.resize(col + width, None);
            }
            cells[col..col + width].fill(Some(Cell::default()));
        }
        let style = attribute(attributes, "style").to_ascii_lowercase();
        let find = |name: &str| Some(style.split_once(name)?.1.trim_start().to_owned());
        let weight = find("font-weight:").unwrap_or_default();
        let is_bold = weight.starts_with("bold") || ["600", "700", "800", "900"].iter().any(|w| weight.starts_with(w));
        let align = find("text-align:").unwrap_or_else(|| attribute(attributes, "align").to_ascii_lowercase());
        let centered = align.split(|c: char| !c.is_alphanumeric()).next() == Some("center");
        self.open = Some(Open { text: String::new(), bold: is_heading || is_bold, centered, row, col });
        Some(())
    }

    /// Takes in text between two tags. Says no if it stands outside of the cells.
    fn text(&mut self, part: &str) -> Option<()> {
        let mut line = String::with_capacity(part.len());
        for c in part.chars() {
            let c = if matches!(c, '\t' | '\r' | '\n') { ' ' } else { c };
            if c != ' ' || !line.ends_with(' ') {
                line.push(c);
            }
        }
        let line = decode(&line);
        match &mut self.open {
            Some(open) => open.text.push_str(&line),
            None if !trim(&line).is_empty() => return None,
            None => {}
        }
        Some(())
    }
}

/// The cells of the one table that `html` consists of, or nothing if there is other text as
/// well. It reads the text of the clipboard only; nothing in it is run or loaded.
pub fn read_html(html: &str) -> Option<Vec<Vec<Cell>>> {
    let mut rows = Rows::default();
    let mut row: Option<usize> = None;
    // Windows gives only what was selected of a page. In Excel that is inside of the table.
    let lower = html.to_ascii_lowercase();
    let is_inside = lower.contains("<tr") && !lower.contains("<table");
    let mut depth = i32::from(is_inside);
    let mut done = 0;
    while let Some((tag, place)) = next_tag(html, done) {
        rows.text(&html[done..place.start])?;
        done = place.end;
        let (name, attributes, ends) = match tag {
            Tag::Hidden => ("", "", false),
            Tag::Open(name, attributes) => (name, attributes, false),
            Tag::Close(name) => (name, "", true),
        };
        let name = &name.to_ascii_lowercase()[..];
        if name == "table" {
            depth += if ends { -1 } else { 1 };
        }
        match (depth, name) {
            (1, "tr") if !ends => {
                rows.close();
                row = Some(row.map_or(0, |row| row + 1));
            }
            (1, "td" | "th") if ends => rows.close(),
            (1, "td" | "th") => rows.start(*row.get_or_insert(0), attributes, name == "th")?,
            (0, _) => rows.close(),
            _ => {
                let Some(open) = &mut rows.open else { continue };
                let is_blank = trim(&open.text).is_empty();
                match name {
                    "br" => open.text.push('\n'),
                    "b" | "strong" if !ends && is_blank => open.bold = true,
                    _ if BLOCKS.contains(&name) && !is_blank && !open.text.ends_with('\n') => open.text.push('\n'),
                    _ => {}
                }
            }
        }
    }
    rows.text(&html[done..])?;
    if is_inside {
        rows.close();
    }
    let mut all = rows.all;
    all.resize_with(all.len().max(row.map_or(0, |row| row + 1)), Vec::new);
    let width = all.iter().map(Vec::len).max().filter(|width| *width > 0)?;
    let filled = |mut cells: Vec<Option<Cell>>| {
        cells.resize(width, None);
        cells.into_iter().map(Option::unwrap_or_default).collect()
    };
    Some(all.into_iter().map(filled).collect())
}

/// What other programs put on the clipboard.
pub fn read_foreign(html: &str, text: &str) -> Option<Block> {
    let table = read_html(html);
    let lines = (!text.is_empty()).then(|| read_text(text));
    let rows: Vec<Vec<Cell>> = match (table, lines) {
        (None, None) => return None,
        (None, Some(lines)) => lines.iter().map(|row| row.iter().map(|text| Cell::with_text(text)).collect()).collect(),
        // The plain text keeps spaces and line breaks exactly. The table adds the looks.
        (Some(table), Some(lines))
            if table.len() == lines.len() && table.iter().zip(&lines).all(|(a, b)| a.len() == b.len()) =>
        {
            let both = |(cell, text): (Cell, &String)| Cell { typed: Some(text.as_str().into()), ..cell };
            table
                .into_iter()
                .zip(&lines)
                .map(|(cells, texts)| cells.into_iter().zip(texts).map(both).collect())
                .collect()
        }
        (Some(table), _) => table,
    };
    let rows = rows.into_iter().map(|row| row.into_iter().map(|cell| Some(Rc::new(cell))).collect()).collect();
    Some(Block { rows, from: None })
}

/// What this app puts on the clipboard for itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Parcel {
    pub id: String,
    pub block: Block,
}

impl Parcel {
    pub fn write(&self) -> String {
        let from = self.block.from.unwrap_or_default();
        let cell = |cell: &Option<Rc<Cell>>| cell.as_ref().map_or(Value::Null, |cell| cell.write());
        let rows: Vec<Vec<Value>> = self.block.rows.iter().map(|row| row.iter().map(cell).collect()).collect();
        json!({ "id": self.id, "from": { "row": from.row, "col": from.col }, "rows": rows }).to_string()
    }

    pub fn read(json: &[u8]) -> Option<Self> {
        // Windows fills up what is stored with zeros.
        let length = json.iter().rposition(|byte| *byte != 0)? + 1;
        let parcel: Value = serde_json::from_slice(&json[..length]).ok()?;
        let place = |name, most: i32| {
            let line = i32::try_from(parcel["from"][name].as_i64()?).ok()?;
            (0..most).contains(&line).then_some(line)
        };
        let from = Position::new(place("row", MAX_ROWS)?, place("col", MAX_COLUMNS)?);
        let row = |row: &Value| Some(row.as_array()?.iter().map(|cell| Cell::read(cell).map(Rc::new)).collect());
        let rows: Vec<Vec<_>> = parcel["rows"].as_array()?.iter().map(row).collect::<Option<_>>()?;
        let id = parcel["id"].as_str()?.to_owned();
        (!rows.is_empty()).then_some(Self { id, block: Block { rows, from: Some(from) } })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(rows: &[&[&str]]) -> Vec<Vec<Copied>> {
        let one = |text: &&str| Copied {
            cell: Some(Rc::new(Cell::with_text(text))),
            shown: Shown { text: (*text).into(), kind: Kind::Text },
        };
        rows.iter().map(|row| row.iter().map(one).collect()).collect()
    }

    fn cell(text: &str) -> Cell {
        Cell::with_text(text)
    }

    fn bold(text: &str) -> Cell {
        Cell { bold: true, ..cell(text) }
    }

    #[test]
    fn tab_separated_text_is_read() {
        let cases: [(&str, &[&[&str]]); 11] = [
            ("one", &[&["one"]]),
            ("a\tb\r\nc\td\r\n", &[&["a", "b"], &["c", "d"]]),
            ("a\t\n\tb", &[&["a", ""], &["", "b"]]),
            ("a\n\nb", &[&["a"], &[""], &["b"]]),
            ("\"first\nsecond\"\tb", &[&["first\nsecond", "b"]]),
            ("\"first\r\nsecond\"\r\nb", &[&["first\nsecond"], &["b"]]),
            ("\"say \"\"hi\"\"\"\tb", &[&["say \"hi\"", "b"]]),
            ("\"a\tb\"", &[&["a\tb"]]),
            // Dialogue keeps its quotation marks.
            ("\"Where are you?\"\n\"Here,\" she said.", &[&["\"Where are you?\""], &["\"Here,\" she said."]]),
            ("\"open\nnext", &[&["\"open"], &["next"]]),
            ("", &[&[""]]),
        ];
        for (text, rows) in cases {
            assert_eq!(read_text(text), rows, "{text:?}");
        }
    }

    #[test]
    fn text_comes_back_as_it_went_out() {
        let rows: [&[&str]; 3] =
            [&["a", "two\nlines", "\"quoted\""], &["tab\there", "", "=1+1"], &["a \"b\" c", "\"", "黄芳"]];
        assert_eq!(read_text(&write_text(&copied(&rows))), rows);
    }

    const EXCEL: &str = r#"<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><style><!--table {mso-x:"<td>";} --></style></head>
<body><table border=0 cellpadding=0 width=128 style='border-collapse:collapse'>
<!--StartFragment-->
 <col width=64 span=2 style='width:48pt'>
 <tr height=20 style='height:15.0pt'>
  <td height=20 class=xl65 width=64 style='font-weight:700'>Name</td>
  <td align=right width=64>1,200</td>
 </tr>
 <tr height=20>
  <td>two<br style="mso-data-placement:same-cell">
    lines</td>
  <td></td>
 </tr>
<!--EndFragment--></table></body></html>"#;

    #[test]
    fn what_excel_writes_is_read() {
        let expected = vec![vec![bold("Name"), cell("1,200")], vec![cell("two\nlines"), cell("")]];
        assert_eq!(read_html(EXCEL), Some(expected.clone()));
        // The part of it that Windows hands over.
        let (_, part) = EXCEL.split_once("<!--StartFragment-->").unwrap();
        let (part, _) = part.split_once("<!--EndFragment-->").unwrap();
        assert_eq!(read_html(part), Some(expected));
    }

    #[test]
    fn tables_of_web_pages_and_text_editors_are_read() {
        let html = concat!(
            "<meta charset=\"utf-8\"><table><tbody><tr><th colspan=\"2\"><p>Chapters &amp; scenes</p></th></tr>",
            "<tr><td rowspan=\"2\" style=\"text-align: center\">A&nbsp;&lt;1&gt;</td><td><p>one</p><p>two</p></td></tr>",
            "<tr><td><table><tr><td>inner</td></tr></table></td></tr></tbody></table>",
        );
        let centered = Cell { align: Some(Align::Center), ..cell("A <1>") };
        let expected = vec![
            vec![bold("Chapters & scenes"), Cell::default()],
            vec![centered, cell("one\ntwo")],
            vec![Cell::default(), cell("inner")],
        ];
        assert_eq!(read_html(html), Some(expected));
    }

    #[test]
    fn everything_that_is_more_than_a_table_is_left_to_the_plain_text() {
        for html in [
            "<p>Before</p><table><tr><td>x</td></tr></table>",
            "<table><tr><td>x</td></tr></table> after",
            "<b>only</b>",
            "",
            "<table></table>",
            "<table><tr><td rowspan=1000 colspan=1000>x</td><td>y</td></tr></table>",
        ] {
            assert_eq!(read_html(html), None, "{html}");
        }
    }

    #[test]
    fn tables_come_back_as_they_went_out() {
        let rows: [&[&str]; 2] = [&["a & b", "two\nlines"], &["<i>", "\"q\""]];
        let expected: Vec<Vec<Cell>> = rows.iter().map(|row| row.iter().map(|text| cell(text)).collect()).collect();
        assert_eq!(read_html(&write_html(&copied(&rows))), Some(expected));
    }

    #[test]
    fn excel_is_kept_from_reading_a_text_as_a_number() {
        assert!(write_html(&copied(&[&["007"]])).contains("mso-number-format"));
        assert!(!write_html(&copied(&[&["Bond"]])).contains("mso-number-format"));
    }

    #[test]
    fn texts_come_from_the_plain_form_and_looks_from_the_table() {
        let block = |rows: Vec<Cell>| {
            Some(Block { rows: vec![rows.into_iter().map(|cell| Some(Rc::new(cell))).collect()], from: None })
        };
        let html = "<table><tr><td><b>a  b</b></td><td>c</td></tr></table>";
        assert_eq!(read_foreign(html, "a  b\tc"), block(vec![bold("a  b"), cell("c")]));
        assert_eq!(read_foreign("", "a\tb"), block(vec![cell("a"), cell("b")]));
        assert_eq!(read_foreign("", ""), None);
    }

    #[test]
    fn a_parcel_is_opened_with_care() {
        let block = Block { rows: vec![vec![Some(Rc::new(bold("=A1"))), None]], from: Some(Position::new(2, 3)) };
        let parcel = Parcel { id: "x 1".into(), block };
        let mut json = parcel.write().into_bytes();
        json.extend([0, 0, 0]);
        assert_eq!(Parcel::read(&json), Some(parcel));
        for wrong in [
            "",
            "{}",
            "[1]",
            r#"{"id":"a","from":{"row":-1,"col":0},"rows":[[]]}"#,
            r#"{"id":"a","from":{"row":1,"col":0},"rows":[]}"#,
        ] {
            assert_eq!(Parcel::read(wrong.as_bytes()), None, "{wrong}");
        }
    }
}
