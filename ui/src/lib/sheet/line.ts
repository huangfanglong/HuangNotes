/** What the cells of a row look like: their text, and how far it reaches over empty neighbours. */
import type { Cell } from './content';
import { COLUMN, PAD } from './geometry';
import { decimalsOf, type Shown } from './format';
import { isFormula } from './lexer';
import type { Sheet } from './sheet';

export interface Drawn {
  col: number;
  text: string;
  /** Class names. */
  look: string;
  /** How far the text runs on over the cells to the right. */
  over: number;
}

/** Text that begins in a column that isn't drawn. */
export interface Tail {
  col: number;
  text: string;
  look: string;
  width: number;
}

export type Measure = (text: string, bold: boolean) => number;

export interface Tracks {
  edges: readonly number[];
  measure: Measure;
}

/** Hardly a character is wider at this size, emoji included. Shorter texts needn't be measured. */
const WIDEST = 18;
/** Nothing wider than this fits on a screen. */
const LONGEST = 600;

function oneLine(text: string): string {
  return text.slice(0, LONGEST).replace(/\s*\n\s*/g, ' ');
}

const ALIGNED: Partial<Record<Shown['kind'], string>> = { number: 'right', date: 'right', boolean: 'center', error: 'center' };

function lookOf(cell: Cell, { kind }: Shown): string[] {
  const names: string[] = [];
  const align = cell.align ?? ALIGNED[kind];
  if (align && align !== 'left') names.push(align);
  if (cell.bold) names.push('bold');
  if (typeof cell.fill === 'number' && cell.fill >= 1 && cell.fill <= 4) names.push(`fill-${cell.fill}`);
  if (kind === 'error') names.push('error');
  return names;
}

/** A cell that text from the left may cover. */
function free(sheet: Sheet, row: number, col: number): boolean {
  const cell = sheet.cell(row, col);
  return !cell?.v && !cell?.fill;
}

/** How far the text of a cell runs over the empty cells up to column `last`. */
function reach(sheet: Sheet, row: number, col: number, last: number, text: string, { edges, measure }: Tracks): number {
  const cell = sheet.cell(row, col);
  if (cell?.align && cell.align !== 'left') return 0;
  const width = edges[col + 1]! - edges[col]!;
  if (text.length * WIDEST + 2 * PAD <= width) return 0;
  const missing = measure(text, cell?.bold === true) + 2 * PAD - width;
  if (missing <= 0) return 0;
  let end = col;
  while (end < last && edges[end + 1]! - edges[col + 1]! < missing && free(sheet, row, end + 1)) end++;
  return Math.min(missing, edges[end + 1]! - edges[col + 1]!);
}

/** A number that is cut off would read as another one. A plain result gives up decimals first. */
function fitted(text: string, width: number, cell: Cell, measure: Measure): string {
  if (text.length * WIDEST + 2 * PAD <= width) return text;
  const room = width - 2 * PAD;
  const bold = cell.bold === true;
  // Figures are all as wide as a 0 here.
  const fits = (figures: string) => measure(figures.replace(/\d/g, '0'), bold) <= room + 1;
  if (fits(text)) return text;
  if (!cell.format && cell.decimals === undefined && isFormula(cell.v ?? '') && /^-?\d+\.\d+$/.test(text)) {
    for (let places = decimalsOf(text) - 1; places >= 0; places--) {
      const shorter = Number(text).toFixed(places);
      if (fits(shorter)) return shorter;
    }
  }
  return '#'.repeat(Math.max(1, Math.floor(room / measure('#', bold))));
}

export interface Line {
  cells: Drawn[];
  tail: Tail | null;
}

/**
 * The cells of `cols`, which stand next to each other. Text may run into them
 * from the columns before, back to column `start`.
 */
export function drawLine(sheet: Sheet, row: number, cols: readonly number[], start: number, tracks: Tracks): Line {
  const { edges, measure } = tracks;
  const last = cols.at(-1) ?? 0;
  const tail = tailOf(sheet, row, cols[0] ?? 0, last, start, tracks);
  let covered = tail ? edges[tail.col]! + tail.width : 0;
  const cells = cols.map((col): Drawn => {
    const cell = sheet.cell(row, col);
    const end = edges[col + 1]!;
    if (!cell) return { col, text: '', look: covered > end ? 'open' : '', over: 0 };
    const shown = sheet.shown(row, col);
    const names = lookOf(cell, shown);
    let { text } = shown;
    let over = 0;
    if (shown.kind === 'number' || shown.kind === 'date') {
      text = fitted(text, end - edges[col]!, cell, measure);
    } else if (shown.kind === 'text') {
      text = oneLine(text);
      over = reach(sheet, row, col, last, text, tracks);
      if (over) covered = end + over;
    }
    if (over) names.push('runs');
    if (covered > end) names.push('open');
    return { col, text, look: names.join(' '), over };
  });
  return { cells, tail };
}

function tailOf(sheet: Sheet, row: number, first: number, last: number, start: number, tracks: Tracks): Tail | null {
  let col = first - 1;
  while (col >= start && free(sheet, row, col)) col--;
  if (col < start || !sheet.cell(row, col)?.v) return null;
  const shown = sheet.shown(row, col);
  if (shown.kind !== 'text') return null;
  const text = oneLine(shown.text);
  const over = reach(sheet, row, col, last, text, tracks);
  const width = tracks.edges[col + 1]! - tracks.edges[col]! + over;
  if (tracks.edges[col]! + width <= tracks.edges[first]!) return null;
  return { col, text, look: sheet.cell(row, col)!.bold ? 'bold' : '', width };
}

/** The width that shows everything in a column, or the usual one if it is empty. */
export function fitWidth(sheet: Sheet, col: number, measure: Measure, most: number): number {
  let widest = 0;
  sheet.each(
    (cell, row) => {
      if (!cell.v) return;
      const { text, kind } = sheet.shown(row, col);
      const figures = kind === 'number' || kind === 'date';
      widest = Math.max(widest, measure(figures ? text.replace(/\d/g, '0') : oneLine(text), cell.bold === true));
    },
    { top: 0, left: col, bottom: Infinity, right: col },
  );
  return widest ? Math.min(most, Math.ceil(widest) + 2 * PAD + 2) : COLUMN;
}
