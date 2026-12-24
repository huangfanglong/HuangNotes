/** What is selected, and where the keys take it. */
import { contains, sameRange, span, type Position, type Range } from './address';

export interface Selection {
  /** The cell that typing goes to. */
  readonly active: Position;
  /** The corner that stays and the corner that moves when the selection grows. */
  readonly anchor: Position;
  readonly head: Position;
  /** Whole rows, columns or the whole sheet, however far it grows. */
  readonly whole: 'rows' | 'columns' | 'all' | null;
}

/** The parts of a sheet that moving about needs. */
export interface Ground {
  readonly rows: number;
  readonly columns: number;
  filled(row: number, col: number): boolean;
}

export function at(position: Position): Selection {
  return { active: position, anchor: position, head: position, whole: null };
}

export function over(range: Range): Selection {
  const anchor = { row: range.top, col: range.left };
  return { active: anchor, anchor, head: { row: range.bottom, col: range.right }, whole: null };
}

export function selected({ anchor, head, whole }: Selection, { rows, columns }: Pick<Ground, 'rows' | 'columns'>): Range {
  const range = span(anchor, head);
  if (whole === 'rows' || whole === 'all') Object.assign(range, { left: 0, right: columns - 1 });
  if (whole === 'columns' || whole === 'all') Object.assign(range, { top: 0, bottom: rows - 1 });
  return range;
}

/** Keeps a selection inside a sheet that has become smaller. */
export function fitted(selection: Selection, { rows, columns }: Pick<Ground, 'rows' | 'columns'>): Selection {
  const fit = ({ row, col }: Position): Position => ({
    row: Math.max(0, Math.min(row, rows - 1)),
    col: Math.max(0, Math.min(col, columns - 1)),
  });
  return { ...selection, active: fit(selection.active), anchor: fit(selection.anchor), head: fit(selection.head) };
}

export type Direction = 'up' | 'down' | 'left' | 'right';

const STEPS: Record<Direction, Position> = {
  up: { row: -1, col: 0 },
  down: { row: 1, col: 0 },
  left: { row: 0, col: -1 },
  right: { row: 0, col: 1 },
};

function inside({ row, col }: Position, ground: Ground): boolean {
  return row >= 0 && col >= 0 && row < ground.rows && col < ground.columns;
}

export function step(from: Position, direction: Direction, ground: Ground, count = 1): Position {
  const by = STEPS[direction];
  return {
    row: Math.max(0, Math.min(ground.rows - 1, from.row + by.row * count)),
    col: Math.max(0, Math.min(ground.columns - 1, from.col + by.col * count)),
  };
}

/** Ctrl+arrow: to the end of the filled cells, or over a gap to the next ones. */
export function edge(from: Position, direction: Direction, ground: Ground): Position {
  const by = STEPS[direction];
  const next = (p: Position): Position => ({ row: p.row + by.row, col: p.col + by.col });
  let here = next(from);
  if (!inside(here, ground)) return from;
  const full = (p: Position) => ground.filled(p.row, p.col);
  if (full(from) && full(here)) {
    for (let ahead = next(here); inside(ahead, ground) && full(ahead); ahead = next(ahead)) here = ahead;
    return here;
  }
  for (; !full(here); here = next(here)) if (!inside(next(here), ground)) return here;
  return here;
}

/** The block of filled cells around a cell, bounded by empty rows and columns. */
export function region(from: Position, ground: Ground): Range {
  const range = span(from, from);
  const any = (part: Range) => {
    for (let row = part.top; row <= part.bottom; row++) {
      for (let col = part.left; col <= part.right; col++) if (ground.filled(row, col)) return true;
    }
    return false;
  };
  // One cell wider than the block: cells that touch at a corner belong together.
  const row = (r: number) =>
    any({ top: r, bottom: r, left: Math.max(0, range.left - 1), right: Math.min(ground.columns - 1, range.right + 1) });
  const column = (c: number) =>
    any({ left: c, right: c, top: Math.max(0, range.top - 1), bottom: Math.min(ground.rows - 1, range.bottom + 1) });
  for (let before; !before || !sameRange(before, range); ) {
    before = { ...range };
    while (range.bottom < ground.rows - 1 && row(range.bottom + 1)) range.bottom++;
    while (range.top > 0 && row(range.top - 1)) range.top--;
    while (range.right < ground.columns - 1 && column(range.right + 1)) range.right++;
    while (range.left > 0 && column(range.left - 1)) range.left--;
  }
  return range;
}

/** Enter and Tab walk through a selection of several cells and start over at its end. */
export function within(selection: Selection, range: Range, by: 'row' | 'col', back: boolean): Selection {
  const { row, col } = contains(range, selection.active.row, selection.active.col) ? selection.active : selection.anchor;
  const rows = range.bottom - range.top + 1;
  const cols = range.right - range.left + 1;
  const total = rows * cols;
  const r = row - range.top;
  const c = col - range.left;
  // Tab goes along the rows and Enter down the columns.
  const place = by === 'col' ? r * cols + c : c * rows + r;
  const next = (place + (back ? total - 1 : 1)) % total;
  const active =
    by === 'col'
      ? { row: range.top + Math.floor(next / cols), col: range.left + (next % cols) }
      : { row: range.top + (next % rows), col: range.left + Math.floor(next / rows) };
  return { ...selection, active };
}
