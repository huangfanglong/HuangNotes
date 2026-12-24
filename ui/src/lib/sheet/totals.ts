import type { Range } from './address';
import type { Sheet } from './sheet';

export interface Totals {
  /** Cells that aren't empty. */
  count: number;
  numbers: number;
  sum: number;
}

/** Adds up a block of cells. Dates count, but a sum of them would mean nothing. */
export function totals(sheet: Sheet, range: Range): Totals {
  const out: Totals = { count: 0, numbers: 0, sum: 0 };
  sheet.each((cell, row, col) => {
    if (!cell.v) return;
    out.count++;
    const value = sheet.value(row, col);
    if (typeof value !== 'number') return;
    out.numbers++;
    out.sum += value;
  }, range);
  return out;
}
