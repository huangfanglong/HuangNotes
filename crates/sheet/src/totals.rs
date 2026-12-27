//! What the selected cells add up to.

use crate::address::Range;
use crate::table::Table;
use crate::values::Plain;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    /// Cells that aren't empty.
    pub count: u32,
    pub numbers: u32,
    pub sum: f64,
}

/// Adds up a block of cells. Dates count, but a sum of them would mean nothing.
pub fn totals(table: &Table, range: Range) -> Totals {
    let mut out = Totals::default();
    for (at, _) in table.filled(range) {
        out.count += 1;
        if let Ok(Plain::Number(n)) = table.value(at) {
            out.numbers += 1;
            out.sum += n;
        }
    }
    out
}
