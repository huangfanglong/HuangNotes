//! Rewrites the references in a formula when cells are copied, moved or pushed aside.

use crate::address::{Axis, Range};
use crate::lexer::{Corner, Kind, Reference, Shape, is_formula, tokenize};

/// What becomes of a reference.
enum Rewrite {
    Keep,
    To(Reference),
    /// The cell is gone.
    Gone,
}

impl Rewrite {
    fn within(next: Reference) -> Self {
        if next.in_sheet() { Self::To(next) } else { Self::Gone }
    }
}

fn rewrite(text: &str, change: impl Fn(&Reference) -> Rewrite) -> String {
    if !is_formula(text) {
        return text.into();
    }
    // One that can't be read gives an error anyway. The typing stays as it is.
    let Ok(tokens) = tokenize(text) else { return text.into() };
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for token in tokens {
        let Kind::Reference(reference) = token.kind else { continue };
        let next = match change(&reference) {
            Rewrite::Keep => continue,
            Rewrite::To(next) => next.write(),
            Rewrite::Gone => "#REF!".into(),
        };
        out.push_str(&text[done..token.place.start]);
        out.push_str(&next);
        done = token.place.end;
    }
    out.push_str(&text[done..]);
    out
}

/// The formula as it reads in a cell some rows and columns away. Parts with a $ stay.
pub fn shifted(text: &str, rows: i32, cols: i32) -> String {
    if rows == 0 && cols == 0 {
        return text.into();
    }
    rewrite(text, |Reference { shape, from, to }| {
        let moved = |c: &Corner| Corner {
            row: if c.row_fixed || *shape == Shape::Columns { c.row } else { c.row + rows },
            col: if c.col_fixed || *shape == Shape::Rows { c.col } else { c.col + cols },
            ..*c
        };
        Rewrite::within(Reference { shape: *shape, from: moved(from), to: moved(to) })
    })
}

/// Whole columns don't care about rows, nor whole rows about columns.
fn is_untouched(reference: &Reference, axis: Axis, at: i32) -> bool {
    let whole = if axis == Axis::Row { Shape::Columns } else { Shape::Rows };
    reference.shape == whole || reference.range().lines(axis).1 < at
}

pub fn after_insert(text: &str, axis: Axis, at: i32, count: i32) -> String {
    rewrite(text, |reference| {
        if is_untouched(reference, axis, at) {
            return Rewrite::Keep;
        }
        let last = axis.most() - 1;
        let moved = |c: Corner| {
            let line = c.along(axis);
            if line < at { c } else { c.moved_to(axis, (line + count).min(last)) }
        };
        // A range that reaches beyond the end is cut off there. What begins there is gone.
        let first = reference.range().lines(axis).0;
        if first >= at && first + count > last {
            return Rewrite::Gone;
        }
        Rewrite::To(Reference { from: moved(reference.from), to: moved(reference.to), ..*reference })
    })
}

pub fn after_remove(text: &str, axis: Axis, at: i32, count: i32) -> String {
    let end = at + count;
    rewrite(text, |reference| {
        if is_untouched(reference, axis, at) {
            return Rewrite::Keep;
        }
        let (low, high) = reference.range().lines(axis);
        if low >= at && high < end {
            return Rewrite::Gone;
        }
        // A corner that is removed moves to the nearest cell of the range that stays.
        let moved = |c: Corner| match c.along(axis) {
            line if line < at => c,
            line if line >= end => c.moved_to(axis, line - count),
            line if line == low => c.moved_to(axis, at),
            _ => c.moved_to(axis, at - 1),
        };
        Rewrite::To(Reference { from: moved(reference.from), to: moved(reference.to), ..*reference })
    })
}

/// After the cells of `moved` went elsewhere, references to them follow.
pub fn after_move(text: &str, moved: Range, rows: i32, cols: i32) -> String {
    rewrite(text, |reference| {
        let range = reference.range();
        if !moved.contains(range.start()) || !moved.contains(range.end()) {
            return Rewrite::Keep;
        }
        let along = |c: Corner| Corner { row: c.row + rows, col: c.col + cols, ..c };
        Rewrite::within(Reference { from: along(reference.from), to: along(reference.to), ..*reference })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::Axis::{Col, Row};

    #[test]
    fn copied_formulas_point_elsewhere() {
        for (text, rows, cols, expected) in [
            ("=A1+$A1+A$1+$A$1", 2, 1, "=B3+$A3+B$1+$A$1"),
            ("=sum( a1:B2 ; 3 )", 1, 0, "=sum( A2:B3 ; 3 )"),
            ("=SUM(A:B)*2", 5, 1, "=SUM(B:C)*2"),
            ("=SUM(1:$3)", 1, 1, "=SUM(2:$3)"),
            ("=A1", -1, 0, "=#REF!"),
            ("=B2&\"A1 stays\"", 1, 1, "=C3&\"A1 stays\""),
            ("=LOG10(A1)", 1, 0, "=LOG10(A2)"),
            ("no formula A1", 1, 1, "no formula A1"),
            ("=\"open A1", 1, 1, "=\"open A1"),
        ] {
            assert_eq!(shifted(text, rows, cols), expected, "{text} by {rows}, {cols}");
        }
    }

    #[test]
    fn formulas_follow_inserted_lines() {
        for (text, axis, at, count, expected) in [
            ("=A5", Row, 2, 2, "=A7"),
            ("=A2", Row, 2, 2, "=A2"),
            ("=$A$5", Row, 0, 1, "=$A$6"),
            ("=SUM(A1:A5)", Row, 3, 1, "=SUM(A1:A6)"),
            // Below its last row a range doesn't grow.
            ("=SUM(A1:A5)", Row, 5, 1, "=SUM(A1:A5)"),
            ("=SUM(A5:A1)", Row, 0, 1, "=SUM(A6:A2)"),
            ("=SUM(A:C)", Row, 0, 1, "=SUM(A:C)"),
            ("=SUM(A:C)", Col, 1, 1, "=SUM(A:D)"),
            ("=SUM(2:3)", Row, 0, 1, "=SUM(3:4)"),
            ("=A100000", Row, 0, 1, "=#REF!"),
            ("=SUM(A2:A99999)", Row, 5, 9, "=SUM(A2:A100000)"),
        ] {
            assert_eq!(after_insert(text, axis, at, count), expected, "{text}, {axis:?} {at}");
        }
    }

    #[test]
    fn formulas_follow_removed_lines() {
        for (text, axis, at, count, expected) in [
            ("=A5", Row, 1, 2, "=A3"),
            ("=A2", Row, 1, 2, "=#REF!"),
            ("=A1+B9", Row, 0, 1, "=#REF!+B8"),
            ("=SUM(A1:A5)", Row, 1, 2, "=SUM(A1:A3)"),
            ("=SUM(A2:A5)", Row, 0, 3, "=SUM(A1:A2)"),
            ("=SUM(A2:A5)", Row, 3, 9, "=SUM(A2:A3)"),
            ("=SUM(A2:A3)", Row, 1, 2, "=SUM(#REF!)"),
            ("=SUM(A:C)", Col, 1, 1, "=SUM(A:B)"),
            ("=SUM(B:B)", Col, 1, 1, "=SUM(#REF!)"),
            ("=SUM(D5:B2)", Col, 1, 1, "=SUM(C5:B2)"),
        ] {
            assert_eq!(after_remove(text, axis, at, count), expected, "{text}, {axis:?} {at}");
        }
    }

    #[test]
    fn formulas_follow_cells_that_were_moved() {
        let block = Range { top: 1, left: 1, bottom: 3, right: 2 };
        assert_eq!(
            after_move("=B2+$C$4+A1+SUM(B2:C3)+SUM(A1:C3)", block, 10, 1),
            "=C12+$D$14+A1+SUM(C12:D13)+SUM(A1:C3)"
        );
    }
}
