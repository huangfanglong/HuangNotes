/** How values are written in the grid. */
import type { Cell } from './content';
import { isDay, showDate } from './dates';
import { isFormula } from './lexer';
import { CellError, Day, dayText, numberText, scale, toNumber, type Value } from './values';

export interface Shown {
  text: string;
  kind: 'empty' | 'text' | 'number' | 'date' | 'boolean' | 'error';
}

const EMPTY: Shown = { text: '', kind: 'empty' };
export const MOST_DECIMALS = 10;

function round(n: number, decimals: number): number {
  const size = scale(Math.round(Number(scale(Math.abs(n), decimals).toPrecision(15))), -decimals);
  return n < 0 && size > 0 ? -size : size;
}

/** With no number of decimals chosen, as many as needed and at most two. */
function written(n: number, decimals: number | undefined): string {
  if (Math.abs(n) >= 1e15) return numberText(n);
  return decimals === undefined ? String(round(n, 2)) : round(n, decimals).toFixed(decimals);
}

export function grouped(text: string): string {
  const [whole, ...rest] = text.split('.') as [string, ...string[]];
  return [whole.replace(/\B(?=(\d{3})+$)/g, ','), ...rest].join('.');
}

/** Ten digits fit a column of the usual width. */
function general(n: number): string {
  if (Number.isInteger(n) && Math.abs(n) < 1e15) return String(n);
  const digits = Math.max(10, Math.min(15, Math.floor(Math.log10(Math.abs(n))) + 1));
  return numberText(Number(n.toPrecision(digits)));
}

export function show(cell: Cell | undefined, value: Value): Shown {
  if (value === null || value === '') return EMPTY;
  if (typeof value === 'string') return { text: value, kind: 'text' };
  if (typeof value === 'boolean') return { text: value ? 'TRUE' : 'FALSE', kind: 'boolean' };
  if (value instanceof CellError) return { text: value.code, kind: 'error' };
  const n = toNumber(value);
  const decimals =
    typeof cell?.decimals === 'number' ? Math.max(0, Math.min(MOST_DECIMALS, Math.floor(cell.decimals))) : undefined;
  switch (cell?.format) {
    case 'number':
      return { text: grouped(written(n, decimals)), kind: 'number' };
    case 'percent':
      return { text: `${grouped(written(scale(n, 2), decimals))}%`, kind: 'number' };
    case 'date':
      if (isDay(n)) return { text: showDate(n), kind: 'date' };
  }
  const isDate = value instanceof Day;
  if (decimals === undefined || isDate) {
    // Without a format, what was typed stays as it was typed: 1,200 or 24 Dec 1923.
    if (cell?.v && !isFormula(cell.v)) return { text: cell.v.trim(), kind: isDate ? 'date' : 'number' };
    return isDate ? { text: dayText(value), kind: 'date' } : { text: general(n), kind: 'number' };
  }
  return { text: written(n, decimals), kind: 'number' };
}

/** A sum or an average for the line below the grid. */
export function showFigure(n: number): string {
  return grouped(written(n, undefined));
}

/** How many decimals a shown number has. */
export function decimalsOf(text: string): number {
  return /\.(\d+)%?$/.exec(text)?.[1]?.length ?? 0;
}
