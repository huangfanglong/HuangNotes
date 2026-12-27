//! The menus of cells, rows and columns.

use huangnotes_base::ui::ask::Question;
use huangnotes_base::ui::menu::{At, Entry, Item};
use huangnotes_base::{Id, Window, tasks, with};
use rune::Tx;

use super::{act, field, field_key};
use crate::address::{Axis, column_name};
use crate::commands::Side;
use crate::content::Format;
use crate::entry::Place;
use crate::geometry::COLUMN;
use crate::selection::Whole;
use crate::sheet::Sheet;

pub const FORMATS: [(Option<Format>, &str); 5] = [
    (None, "As typed"),
    (Some(Format::Number), "Number"),
    (Some(Format::Percent), "Percent"),
    (Some(Format::Date), "Date"),
    (Some(Format::Text), "Text"),
];

/// Freezing more than this would leave little of the window.
const fn most_frozen(axis: Axis) -> i32 {
    match axis {
        Axis::Row => 12,
        Axis::Col => 6,
    }
}

fn counted(n: i32, one: &str) -> String {
    if n == 1 { one.into() } else { format!("{n} {one}s") }
}

fn with_capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

/// An entry that does something with the sheet.
fn item(id: Id<Sheet>, label: impl Into<String>, work: impl Fn(&mut Sheet) + 'static) -> Item {
    Item::new(label).run(move |w, tx| {
        act(id, w, tx, &work);
    })
}

fn freezing(sheet: &Sheet, id: Id<Sheet>, axis: Axis) -> Vec<Entry> {
    let shape = sheet.shape();
    let (now, what) = match axis {
        Axis::Row => (shape.frozen_rows, "row"),
        Axis::Col => (shape.frozen_columns, "column"),
    };
    let count = sheet.range().lines(axis).1 + 1;
    let name = |n: i32| if axis == Axis::Row { n.to_string() } else { column_name(n - 1) };
    let label = if count == 1 {
        format!("Freeze {what} {}", name(1))
    } else {
        format!("Freeze {what}s {} to {}", name(1), name(count))
    };
    let freeze = (count != now).then(|| {
        item(id, label, move |sheet| sheet.freeze(axis, count)).icon("push-pin").off(count > most_frozen(axis)).into()
    });
    let unfreeze = (now > 0).then(|| item(id, format!("Unfreeze {what}s"), move |sheet| sheet.freeze(axis, 0)).into());
    freeze.into_iter().chain(unfreeze).collect()
}

/// The menu for what is selected. A single cell inside it counts as all of it.
fn entries(sheet: &Sheet, id: Id<Sheet>) -> Vec<Entry> {
    let copy = Item::new("Copy").icon("copy").shortcut(Some("Mod+C"));
    let copy = copy.run(move |w, tx| field::copy(id, w, false, tx));
    if sheet.is_readonly() {
        return vec![copy.into()];
    }
    let cut = Item::new("Cut").icon("scissors").shortcut(Some("Mod+X"));
    let cut = cut.run(move |w, tx| field::copy(id, w, true, tx));
    let paste = Item::new("Paste").shortcut(Some("Mod+V")).run(move |_, tx| field::paste(id, None, tx));

    let range = sheet.range();
    let rows = counted(range.height(), "row");
    let columns = counted(range.width(), "column");
    let added = [
        (Axis::Row, Side::Before, format!("{rows} above")),
        (Axis::Row, Side::After, format!("{rows} below")),
        (Axis::Col, Side::Before, format!("{columns} to the left")),
        (Axis::Col, Side::After, format!("{columns} to the right")),
    ];
    let add = |(axis, side, _): &(Axis, Side, String), label: String| -> Entry {
        let (axis, side) = (*axis, *side);
        item(id, label, move |sheet| sheet.insert_lines(axis, side)).into()
    };
    let adding = |places: &[(Axis, Side, String)]| -> Vec<Entry> {
        places.iter().map(|place| add(place, format!("Insert {}", place.2))).collect()
    };
    let removing = |axis: Axis, label: String| item(id, label, move |sheet| sheet.remove_lines(axis));
    let sorting = || -> [Entry; 2] {
        [
            item(id, "Sort A to Z", |sheet| sheet.sort(false)).into(),
            item(id, "Sort Z to A", |sheet| sheet.sort(true)).into(),
        ]
    };

    let mut all: Vec<Entry> = vec![cut.into(), copy.into(), paste.into(), Entry::Line];
    match sheet.selection.whole {
        Some(Whole::Rows) => {
            all.extend(adding(&added[..2]));
            all.push(removing(Axis::Row, format!("Delete {rows}")).icon("trash").into());
            all.push(Entry::Line);
            all.extend(freezing(sheet, id, Axis::Row));
            all.push(Entry::Line);
        }
        Some(Whole::Columns) => {
            all.extend(adding(&added[2..]));
            all.push(removing(Axis::Col, format!("Delete {columns}")).icon("trash").into());
            all.push(Entry::Line);
            all.extend(sorting());
            all.push(Entry::Line);
            let fit = item(id, "Fit width to text", |sheet| {
                let cols = sheet.alike(sheet.range().left);
                sheet.fit_columns(&cols);
            });
            all.push(fit.icon("arrows-out-line-horizontal").into());
            all.push(Item::new("Set width…").run(move |w, _| ask_width(id, w)).into());
            all.extend(freezing(sheet, id, Axis::Col));
            all.push(Entry::Line);
        }
        None => {
            let insert = added.iter().map(|place| add(place, with_capital(&place.2))).collect();
            all.push(Item::new("Insert").icon("plus").items(insert).into());
            let delete = [(Axis::Row, &rows), (Axis::Col, &columns)];
            let delete = delete.map(|(axis, label)| removing(axis, with_capital(label)).into());
            all.push(Item::new("Delete").icon("trash").items(delete.into()).into());
            all.push(Entry::Line);
            all.extend(sorting());
            if !range.is_cell() {
                all.push(item(id, "Continue the series", Sheet::continue_series).into());
            }
            all.push(Entry::Line);
        }
        Some(Whole::All) => {}
    }
    all.push(item(id, "Clear", Sheet::clear).shortcut(Some("Delete")).into());
    all.push(item(id, "Clear formatting", Sheet::clear_format).into());
    all
}

/// Opens the menu for what is selected. The cells have the keys once it closes.
pub fn open(id: Id<Sheet>, w: &mut Window, at: At, tx: &mut Tx) {
    if let Some(entries) = w.get(id).map(|sheet| entries(sheet, id)) {
        w.open_menu_for(field_key(id, Place::Cell), at, entries, tx);
    }
}

fn ask_width(id: Id<Sheet>, w: &Window) {
    let Some(sheet) = w.get(id) else { return };
    let cols = sheet.alike(sheet.range().left);
    let title = match cols[..] {
        [col] => format!("Width of column {}", column_name(col)),
        _ => "Width of the columns".into(),
    };
    let now = sheet.edges().width(cols[0]).to_string();
    let question = Question::new(title, "Set width").label(format!("In pixels. The usual width is {COLUMN}."));
    tasks::spawn(async move {
        let answer = question.line(&now).await;
        let Some(width) = answer.and_then(|text| text.trim().parse::<f64>().ok()).filter(|width| *width > 0.0) else {
            return;
        };
        let sizes: Vec<(i32, i32)> = cols.iter().map(|col| (*col, width.round() as i32)).collect();
        with(move |w, tx| act(id, w, tx, |sheet| sheet.set_widths(&sizes))).await;
    });
}

/// The menu below the button with the format.
pub fn choose_format(id: Id<Sheet>, w: &mut Window, below: String, tx: &mut Tx) {
    let Some(now) = w.get(id).map(format_of) else { return };
    let entry = |(format, label): (Option<Format>, &str)| -> Entry {
        item(id, label, move |sheet| sheet.set_format(format)).checked(format == now).into()
    };
    w.open_menu(At::Below(below), FORMATS.map(entry).into(), tx);
}

/// The format of the cell that is typed into or selected.
pub fn format_of(sheet: &Sheet) -> Option<Format> {
    sheet.table.cell(sheet.target()).and_then(|cell| cell.format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Selection;
    use crate::typing::read_name;
    use serde_json::json;

    fn labels(sheet: &Sheet, id: Id<Sheet>) -> Vec<String> {
        let label = |entry: Entry| if let Entry::Item(item) = entry { Some(item.label) } else { None };
        entries(sheet, id).into_iter().filter_map(label).collect()
    }

    #[test]
    fn a_menu_offers_what_fits_the_selection() {
        let mut w = Window::default();
        let id = w.add(Sheet::new(&json!({ "frozenRows": 1 }), false));
        let mut after = |name: &str| {
            let sheet = w.get_mut(id).unwrap();
            assert!(sheet.go_to_name(read_name(name)));
            labels(sheet, id)
        };
        let rows = after("2:3");
        for label in ["Insert 2 rows above", "Delete 2 rows", "Freeze rows 1 to 3", "Unfreeze rows"] {
            assert!(rows.iter().any(|own| own == label), "{label} in {rows:?}");
        }
        let columns = after("B:B");
        for label in ["Insert column to the left", "Fit width to text", "Freeze columns A to B"] {
            assert!(columns.iter().any(|own| own == label), "{label} in {columns:?}");
        }
        assert_eq!(
            after("B2"),
            ["Cut", "Copy", "Paste", "Insert", "Delete", "Sort A to Z", "Sort Z to A", "Clear", "Clear formatting"]
        );
        assert!(after("B2:C3").contains(&"Continue the series".into()));
        let sheet = w.get_mut(id).unwrap();
        sheet.set_readonly(true);
        assert_eq!(labels(sheet, id), ["Copy"]);
        sheet.selection = Selection { whole: Some(Whole::All), ..Selection::default() };
        sheet.set_readonly(false);
        assert_eq!(labels(sheet, id), ["Cut", "Copy", "Paste", "Clear", "Clear formatting"]);
    }
}
