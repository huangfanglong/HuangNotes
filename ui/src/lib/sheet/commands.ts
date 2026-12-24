/** What the bar, the menus and the keys do with the selected cells. */
import { height, isCell, width, type Range } from './address';
import { WIDEST, NARROWEST, type Align, type Cell, type Fill, type Format } from './content';
import { showDate, todaySerial } from './dates';
import { clearText, fillCells, formatCells, insertLines, reach, removeLines, sortRows, typeText } from './edits';
import type { Mode } from './fill';
import { MOST_DECIMALS, decimalsOf } from './format';
import { fitWidth } from './line';
import { textMeasure } from './measure';
import type { Axis } from './references';
import { fitted, over, region, type Selection } from './selection';
import type { Sheet } from './sheet';
import type { SheetView } from './view.svelte';

function apply(view: SheetView, changes: Partial<Cell>): void {
  const range = reach(view.sheet, view.range, view.selection.whole);
  view.change((draft) => formatCells(draft, range, changes));
}

function active(view: SheetView): Cell | undefined {
  const { row, col } = view.selection.active;
  return view.sheet.cell(row, col);
}

export function toggleBold(view: SheetView): void {
  apply(view, { bold: active(view)?.bold ? undefined : true });
}

/** Choosing the same alignment again gives it back to the value: numbers right, text left. */
export function setAlign(view: SheetView, align: Align): void {
  apply(view, { align: active(view)?.align === align ? undefined : align });
}

export function setFill(view: SheetView, fill: Fill): void {
  apply(view, { fill: active(view)?.fill === fill ? undefined : fill });
}

export function setFormat(view: SheetView, format: Format): void {
  apply(view, { format: format === 'plain' ? undefined : format, decimals: undefined });
}

export function changeDecimals(view: SheetView, by: 1 | -1): void {
  const { row, col } = view.selection.active;
  const { text, kind } = view.sheet.shown(row, col);
  const now = kind === 'number' ? decimalsOf(text) : (active(view)?.decimals ?? 0);
  apply(view, { decimals: Math.max(0, Math.min(MOST_DECIMALS, now + by)) });
}

export function clear(view: SheetView): void {
  view.change((draft) => clearText(draft, view.range));
}

export function clearFormat(view: SheetView): void {
  apply(view, { bold: undefined, align: undefined, format: undefined, decimals: undefined, fill: undefined });
}

export function typeToday(view: SheetView): void {
  const { active } = view.selection;
  view.change((draft) => typeText(draft, { top: active.row, bottom: active.row, left: active.col, right: active.col }, showDate(todaySerial()), active));
}

function lines(axis: Axis, from: number, to: number): Selection {
  const start = axis === 'row' ? { row: from, col: 0 } : { row: 0, col: from };
  const end = axis === 'row' ? { row: to, col: 0 } : { row: 0, col: to };
  return { active: start, anchor: start, head: end, whole: axis === 'row' ? 'rows' : 'columns' };
}

/** Adds as many rows or columns as are selected. */
export function insert(view: SheetView, axis: Axis, side: 'before' | 'after'): void {
  const { top, left, bottom, right } = view.range;
  const [from, to] = axis === 'row' ? [top, bottom] : [left, right];
  const at = side === 'before' ? from : to + 1;
  const after = lines(axis, at, at + to - from);
  const like = side === 'before' ? from : to;
  if (view.change((draft) => void insertLines(draft, axis, at, to - from + 1, like), after)) view.mark(after);
}

export function remove(view: SheetView, axis: Axis): void {
  const { top, left, bottom, right } = view.range;
  const [from, to] = axis === 'row' ? [top, bottom] : [left, right];
  const after = lines(axis, from, from);
  if (view.change((draft) => removeLines(draft, axis, from, to - from + 1), after)) view.mark(fitted(after, view));
}

/** Copies the first row or column of the selection over the rest. A single cell takes what is before it. */
export function fillFrom(view: SheetView, axis: Axis): void {
  let range = reach(view.sheet, view.range, view.selection.whole);
  if (axis === 'row' ? height(range) === 1 : width(range) === 1) {
    if ((axis === 'row' ? range.top : range.left) === 0) return;
    range = axis === 'row' ? { ...range, top: range.top - 1 } : { ...range, left: range.left - 1 };
  }
  const source = axis === 'row' ? { ...range, bottom: range.top } : { ...range, right: range.left };
  view.change((draft) => fillCells(draft, source, range, 'copy'));
}

export function fillTo(view: SheetView, target: Range, mode: Mode): void {
  const source = view.range;
  const after = over(target);
  if (view.change((draft) => fillCells(draft, source, target, mode), after)) view.mark(after);
}

/** Fills down as far as a column beside it is filled, like a double click on the handle in Excel. */
export function fillAlong(view: SheetView): void {
  const { range, sheet } = view;
  for (const beside of [range.left - 1, range.right + 1]) {
    let end = range.bottom;
    while (beside >= 0 && sheet.text(end + 1, beside)) end++;
    if (end > range.bottom) return fillTo(view, { ...range, bottom: end }, 'auto');
  }
}

/** Continues the filled start of the selection over its empty rest, down or to the right. */
export function continueSeries(view: SheetView): void {
  const range = reach(view.sheet, view.range, view.selection.whole);
  const { sheet } = view;
  const any = (part: Range) => {
    let found = false;
    sheet.each((cell) => void (found ||= !!cell.v), part);
    return found;
  };
  const down = height(range) >= width(range);
  let end = down ? range.bottom : range.right;
  const start = down ? range.top : range.left;
  while (end > start && !any(down ? { ...range, top: end, bottom: end } : { ...range, left: end, right: end })) end--;
  const source = down ? { ...range, bottom: end } : { ...range, right: end };
  view.change((draft) => fillCells(draft, source, range, 'series'));
}

/** Whether the first row of a block names its columns: texts above numbers or dates, or bold above plain. */
function hasHeading(sheet: Sheet, { top, left, right }: Range): boolean {
  const cols = Array.from({ length: right - left + 1 }, (_, i) => left + i);
  const kinds = (row: number) => cols.map((col) => sheet.shown(row, col).kind);
  const first = kinds(top);
  const next = kinds(top + 1);
  if (!first.includes('text') || first.some((kind) => kind !== 'text' && kind !== 'empty')) return false;
  const bold = (row: number) => cols.every((col) => !sheet.text(row, col) || sheet.cell(row, col)?.bold);
  return first.some((kind, i) => kind === 'text' && (next[i] === 'number' || next[i] === 'date')) || (bold(top) && !bold(top + 1));
}

/**
 * What a sort moves. From a single cell or a whole column it takes the rows
 * around, and leaves out frozen rows and a heading.
 */
function sorted(view: SheetView): Range {
  const { sheet, selection, range } = view;
  if (!selection.whole && !isCell(range)) return range;
  const block = selection.whole ? (sheet.used() ?? range) : region(selection.active, view.ground);
  let top = Math.min(block.bottom, Math.max(block.top, sheet.shape.frozenRows));
  if (top === block.top && top < block.bottom && hasHeading(sheet, block)) top++;
  return { ...block, top };
}

export function sort(view: SheetView, descending: boolean): void {
  const range = sorted(view);
  view.change((draft) => sortRows(draft, range, view.selection.active.col, descending));
}

export function freeze(view: SheetView, axis: Axis, count: number): void {
  view.change((draft) => draft.shape(axis === 'row' ? { frozenRows: count } : { frozenColumns: count }));
}

/** The columns a change of width at `col` applies to. */
export function alike(view: SheetView, col: number): number[] {
  const { range } = view;
  const all = view.wholeColumns && col >= range.left && col <= range.right;
  return all ? Array.from({ length: width(range) }, (_, i) => range.left + i) : [col];
}

export function setWidths(view: SheetView, sizes: Iterable<[col: number, size: number]>): void {
  const widths = new Map(view.sheet.shape.widths);
  let last = 0;
  for (const [col, size] of sizes) {
    widths.set(col, Math.max(NARROWEST, Math.min(WIDEST, Math.round(size))));
    last = Math.max(last, col);
  }
  view.change((draft) => draft.shape({ widths, columns: Math.max(draft.sheet.shape.columns, last + 1) }));
}

export function fitColumns(view: SheetView, cols: number[]): void {
  const measure = textMeasure();
  setWidths(view, cols.map((col) => [col, fitWidth(view.sheet, col, measure, 480)]));
}
