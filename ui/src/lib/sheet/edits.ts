/** Edits that reach over several cells. Each runs inside `Sheet.edit`, so it is undone in one go. */
import { MAX_COLUMNS, MAX_ROWS, height, width, type Position, type Range } from './address';
import { COLUMNS, ROWS, type Cell } from './content';
import { continueLine, type Mode } from './fill';
import { isFormula } from './lexer';
import { afterInsert, afterMove, afterRemove, shifted, type Axis } from './references';
import type { Selection } from './selection';
import type { Draft, Sheet } from './sheet';
import { CellError, compare, parseNumber, type Value } from './values';

/** Cells on their way from one place to another. */
export interface Block {
  rows: (Cell | undefined)[][];
  /** Where they stood in a sheet. Formulas shift by the way they went. */
  from?: Position;
}

/** In a percent cell a bare 50 means 50 %, unless plain fractions were typed there before. */
function asTyped(cell: Cell | undefined, text: string): string {
  if (cell?.format !== 'percent' || !/^\s*[+-]?[\d.,]+\s*$/.test(text) || parseNumber(text) === null) return text;
  return cell.v && !isFormula(cell.v) && !cell.v.includes('%') ? text : `${text.trim()}%`;
}

/** Puts a typed text into every cell of a range. A formula shifts as if it were copied from `from`. */
export function typeText(draft: Draft, range: Range, text: string, from: Position): void {
  for (let row = range.top; row <= range.bottom; row++) {
    for (let col = range.left; col <= range.right; col++) {
      const cell = draft.sheet.cell(row, col);
      const own = isFormula(text) && cell?.format !== 'text' ? shifted(text, row - from.row, col - from.col) : asTyped(cell, text);
      draft.patch(row, col, { v: own || undefined });
    }
  }
}

function filled(sheet: Sheet, range?: Range): { cell: Cell; row: number; col: number }[] {
  const out: { cell: Cell; row: number; col: number }[] = [];
  sheet.each((cell, row, col) => void (cell.v && out.push({ cell, row, col })), range);
  return out;
}

export function clearText(draft: Draft, range: Range): void {
  for (const { row, col } of filled(draft.sheet, range)) draft.patch(row, col, { v: undefined });
}

/** Whole rows and columns are formatted as far as the sheet is in use, and a first screenful beyond. */
export function reach(sheet: Sheet, range: Range, whole: Selection['whole']): Range {
  if (!whole) return range;
  const used = sheet.used();
  const bottom = whole === 'rows' ? range.bottom : Math.min(range.bottom, Math.max(used?.bottom ?? 0, ROWS - 1));
  const right = whole === 'columns' ? range.right : Math.min(range.right, Math.max(used?.right ?? 0, COLUMNS - 1));
  return { ...range, bottom, right };
}

export function formatCells(draft: Draft, range: Range, changes: Partial<Cell>): void {
  for (let col = range.left; col <= range.right; col++) {
    for (let row = range.top; row <= range.bottom; row++) draft.patch(row, col, changes);
  }
}

const sizeOf = (axis: Axis, sheet: Sheet) => (axis === 'row' ? sheet.shape.rows : sheet.shape.columns);

function rewriteFormulas(draft: Draft, change: (text: string) => string): void {
  for (const { cell, row, col } of filled(draft.sheet)) {
    if (cell.format === 'text' || !isFormula(cell.v!)) continue;
    const text = change(cell.v!);
    if (text !== cell.v) draft.patch(row, col, { v: text });
  }
}

function moveWidths(widths: ReadonlyMap<number, number>, at: number, count: number): Map<number, number> {
  const out = new Map<number, number>();
  for (const [col, size] of widths) {
    if (col < at) out.set(col, size);
    else if (count > 0 || col >= at - count) out.set(col + count, size);
  }
  return out;
}

/** Makes room before line `at`. The new lines look like line `like`. Says no if cells would fall off the sheet. */
export function insertLines(draft: Draft, axis: Axis, at: number, count: number, like: number): boolean {
  const { sheet } = draft;
  const used = sheet.used();
  const last = used ? (axis === 'row' ? used.bottom : used.right) : -1;
  const most = axis === 'row' ? MAX_ROWS : MAX_COLUMNS;
  if (Math.max(last + 1, at) + count > most) return false;
  const looks: { place: number; cell: Cell }[] = [];
  const line = axis === 'row' ? { top: like, bottom: like, left: 0, right: MAX_COLUMNS } : { left: like, right: like, top: 0, bottom: MAX_ROWS };
  sheet.each((cell, row, col) => {
    const { v: _, ...look } = cell;
    looks.push({ place: axis === 'row' ? col : row, cell: look });
  }, line);
  rewriteFormulas(draft, (text) => afterInsert(text, axis, at, count));
  draft.gap(axis, at, count, true);
  const { rows, columns, frozenRows, frozenColumns, widths } = sheet.shape;
  const before = sizeOf(axis, sheet);
  // Past the end there is nothing to push aside. The view shows more rows than are stored.
  const size = at < before ? Math.min(most, before + count) : before;
  if (axis === 'row') {
    draft.shape({ rows: size, columns, frozenRows: frozenRows + (at < frozenRows ? count : 0) });
  } else {
    const moved = moveWidths(widths, at, count);
    const own = widths.get(like);
    if (own !== undefined) for (let i = 0; i < count; i++) moved.set(at + i, own);
    draft.shape({ rows, columns: size, frozenColumns: frozenColumns + (at < frozenColumns ? count : 0), widths: moved });
  }
  for (const { place, cell } of looks) {
    for (let i = at; i < at + count; i++) draft.set(axis === 'row' ? i : place, axis === 'row' ? place : i, cell);
  }
  return true;
}

export function removeLines(draft: Draft, axis: Axis, at: number, count: number): void {
  const { sheet } = draft;
  const lines =
    axis === 'row'
      ? { top: at, bottom: at + count - 1, left: 0, right: MAX_COLUMNS }
      : { left: at, right: at + count - 1, top: 0, bottom: MAX_ROWS };
  const gone: Position[] = [];
  sheet.each((_, row, col) => gone.push({ row, col }), lines);
  for (const { row, col } of gone) draft.set(row, col, undefined);
  rewriteFormulas(draft, (text) => afterRemove(text, axis, at, count));
  draft.gap(axis, at, count, false);
  const { frozenRows, frozenColumns, widths } = sheet.shape;
  /** What is left of the first so many lines. */
  const left = (lines: number) => lines - Math.max(0, Math.min(lines, at + count) - at);
  const size = Math.max(1, left(sizeOf(axis, sheet)));
  if (axis === 'row') draft.shape({ rows: size, frozenRows: left(frozenRows) });
  else draft.shape({ columns: size, frozenColumns: left(frozenColumns), widths: moveWidths(widths, at, -count) });
}

/** Moves cells. Formulas anywhere that point at them follow. */
export function moveCells(draft: Draft, from: Range, to: Position): void {
  const { sheet } = draft;
  const rows = to.row - from.top;
  const cols = to.col - from.left;
  rewriteFormulas(draft, (text) => afterMove(text, from, rows, cols));
  const cells: { cell: Cell; row: number; col: number }[] = [];
  sheet.each((cell, row, col) => cells.push({ cell, row, col }), from);
  for (const { row, col } of cells) draft.set(row, col, undefined);
  for (let row = 0; row < height(from); row++) {
    for (let col = 0; col < width(from); col++) draft.set(to.row + row, to.col + col, undefined);
  }
  for (const { cell, row, col } of cells) {
    if (row + rows < MAX_ROWS && col + cols < MAX_COLUMNS) draft.set(row + rows, col + cols, cell);
  }
}

const widest = (block: Block) => block.rows.reduce((most, row) => Math.max(most, row.length), 1);

/** Where a block lands. It repeats downwards or sideways if that fills the target exactly. */
export function landing(block: Block, target: Range): Range {
  const rows = block.rows.length;
  const cols = widest(block);
  const down = height(target) % rows ? rows : height(target);
  const across = width(target) % cols ? cols : width(target);
  return {
    top: target.top,
    left: target.left,
    bottom: Math.min(MAX_ROWS, target.top + down) - 1,
    right: Math.min(MAX_COLUMNS, target.left + across) - 1,
  };
}

export function pasteCells(draft: Draft, block: Block, range: Range): void {
  const rows = block.rows.length;
  const cols = widest(block);
  for (let row = range.top; row <= range.bottom; row++) {
    for (let col = range.left; col <= range.right; col++) {
      const r = (row - range.top) % rows;
      const c = (col - range.left) % cols;
      const cell = block.rows[r]?.[c];
      if (!block.from) {
        // Text from elsewhere takes on the look of the cells it lands in.
        draft.patch(row, col, { ...cell, v: cell?.v ? asTyped(draft.sheet.cell(row, col), cell.v) : undefined });
        continue;
      }
      const text = cell?.v;
      const own = text && isFormula(text) && cell.format !== 'text' ? shifted(text, row - block.from.row - r, col - block.from.col - c) : text;
      draft.set(row, col, own === text ? cell : { ...cell, v: own });
    }
  }
}

/** Continues `source` over the rest of `target`, which reaches past it on one side. */
export function fillCells(draft: Draft, source: Range, target: Range, mode: Mode): void {
  const down = target.top < source.top || target.bottom > source.bottom;
  const axis: Axis = down ? 'row' : 'col';
  const [first, last] = down ? [source.left, source.right] : [source.top, source.bottom];
  const [start, end] = down ? [source.top, source.bottom] : [source.left, source.right];
  const [from, to] = down ? [target.top, target.bottom] : [target.left, target.right];
  for (let line = first; line <= last; line++) {
    const cells: (Cell | undefined)[] = [];
    for (let i = start; i <= end; i++) cells.push(down ? draft.sheet.cell(i, line) : draft.sheet.cell(line, i));
    const at = continueLine(cells, axis, mode);
    for (let i = from; i <= to; i++) {
      if (i < start || i > end) draft.set(down ? i : line, down ? line : i, at(i - start));
    }
  }
}

/** Reads numbers inside text as numbers, so Chapter 10 comes after Chapter 9. */
const collator = new Intl.Collator(undefined, { numeric: true });

function order(a: Value, b: Value, sign: number): number {
  // Empty cells and errors go last in either direction.
  const last = (value: Value) => (value === null || value === '' ? 2 : value instanceof CellError ? 1 : 0);
  if (last(a) || last(b)) return last(a) - last(b);
  if (typeof a === 'string' && typeof b === 'string') return collator.compare(a, b) * sign;
  return compare(a as Exclude<Value, CellError>, b as Exclude<Value, CellError>) * sign;
}

export function sortRows(draft: Draft, range: Range, by: number, descending: boolean): void {
  const { sheet } = draft;
  const rows = Array.from({ length: height(range) }, (_, i) => {
    const row = range.top + i;
    const cells = Array.from({ length: width(range) }, (_, c) => sheet.cell(row, range.left + c));
    return { row, cells, key: sheet.value(row, by) };
  });
  rows.sort((a, b) => order(a.key, b.key, descending ? -1 : 1));
  rows.forEach(({ row: from, cells }, i) => {
    const row = range.top + i;
    cells.forEach((cell, c) => {
      // A formula goes on using the cells beside it.
      const moves = cell?.v && isFormula(cell.v) && cell.format !== 'text' && row !== from;
      draft.set(row, range.left + c, moves ? { ...cell, v: shifted(cell.v!, row - from, 0) } : cell);
    });
  });
}
