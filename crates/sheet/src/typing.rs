//! Formulas while they are typed: where a reference can go, and which cells are meant.

use crate::address::{Range, column_name};
use crate::lexer::{Corner, Kind, Mark, Reference, tokenize, tokens_so_far};
use crate::selection::{Selection, Whole};

/// Whether a click on a cell can put its name at this place of the text.
pub fn takes_reference(text: &str, caret: usize) -> bool {
    let Some(before) = text.get(..caret).filter(|before| before.starts_with(['=', '＝'])) else { return false };
    // Inside a text in quotes, cells are only words.
    tokenize(before).is_ok_and(|tokens| match tokens.last().map(|token| &token.kind) {
        None => true,
        Some(Kind::Mark(mark)) => !matches!(mark, Mark::Close | Mark::Percent),
        Some(_) => false,
    })
}

/// The name that pointing at cells puts into a formula.
pub fn name_of(selection: &Selection) -> String {
    let range = Range::span(selection.anchor, selection.head);
    match selection.whole {
        Some(Whole::Columns) => format!("{}:{}", column_name(range.left), column_name(range.right)),
        Some(Whole::Rows) => format!("{}:{}", range.top + 1, range.bottom + 1),
        _ => range.name(),
    }
}

/// The cells a formula mentions so far.
pub fn mentioned(text: &str) -> Vec<Range> {
    let reference = |kind| if let Kind::Reference(reference) = kind { Some(reference.range()) } else { None };
    tokens_so_far(text).into_iter().filter_map(|token| reference(token.kind)).collect()
}

/// F4 turns the reference at the caret from A1 to $A$1, A$1, $A1 and back. Gives the new
/// text and the place of the caret in it.
pub fn toggle_fixed(text: &str, caret: usize) -> Option<(String, usize)> {
    let token =
        tokens_so_far(text).into_iter().rfind(|token| (token.place.start..=token.place.end).contains(&caret))?;
    let Kind::Reference(Reference { shape, from, to }) = token.kind else { return None };
    let (col_fixed, row_fixed) = (!from.col_fixed, from.col_fixed == from.row_fixed);
    let fix = |corner: Corner| Corner { col_fixed, row_fixed, ..corner };
    let name = Reference { shape, from: fix(from), to: fix(to) }.write();
    let caret = token.place.start + name.len();
    let mut text = text.to_owned();
    text.replace_range(token.place, &name);
    Some((text, caret))
}

/// Reads what was typed into the name box: B2, B2:D9, B:D or 3:5.
pub fn read_name(text: &str) -> Option<Range> {
    match &tokens_so_far(&format!("={text}"))[..] {
        [token] => match &token.kind {
            Kind::Reference(reference) => Some(reference.range()),
            _ => None,
        },
        _ => None,
    }
}

/// What the name box shows.
pub fn label_of(selection: &Selection) -> String {
    let several = selection.anchor != selection.head;
    match selection.whole {
        Some(Whole::All) => "All".into(),
        None if !several => selection.active.name(),
        _ => name_of(selection),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f4_goes_through_all_ways_to_fix_a_reference() {
        let mut text = "=SUM(b2:C3)".to_owned();
        let mut seen = Vec::new();
        for _ in 0..4 {
            let caret;
            (text, caret) = toggle_fixed(&text, 6).unwrap();
            assert_eq!(caret, text.len() - 1);
            seen.push(text.clone());
        }
        assert_eq!(seen, ["=SUM($B$2:$C$3)", "=SUM(B$2:C$3)", "=SUM($B2:$C3)", "=SUM(B2:C3)"]);
        assert_eq!(toggle_fixed("=1+2", 2), None);
        assert_eq!(toggle_fixed("=A1&\"é", 2), Some(("=$A$1&\"é".into(), 5)));
    }

    #[test]
    fn names_lead_to_cells() {
        let names = ["b2", " B2:d9", "B:D", "3:5"].map(|name| read_name(name).map(Range::name));
        assert_eq!(names[..2], [Some("B2".to_owned()), Some("B2:D9".to_owned())]);
        assert_eq!(names[2..], [Some("B1:D100000".to_owned()), Some("A3:ALL5".to_owned())]);
        assert!(["", "B2+1", "hello", "SUM(A1)", "7"].into_iter().all(|name| read_name(name).is_none()));
    }

    #[test]
    fn a_reference_goes_behind_an_operator() {
        for (text, takes) in [("=", true), ("=A1", false), ("=A1+", true), ("=SUM(", true), ("=SUM(A1)", false)] {
            assert_eq!(takes_reference(text, text.len()), takes, "{text}");
        }
        assert!(!takes_reference("=5%", 3) && !takes_reference("=\"see ", 6) && !takes_reference("A1+", 3));
        assert!(!takes_reference("=1", 0) && takes_reference("=A1+B1", 4));
    }
}
