/** Where rows and columns lie, in pixels. */
import type { Range } from './address';

/**
 * Multiples of four stay whole pixels when Windows scales by 125 or 150 %, so
 * all rows come out equally high.
 */
export const ROW = 24;
export const COLUMN = 104;
/** Height of the column names. */
export const HEAD = ROW;
/** Space beside the text of a cell. */
export const PAD = 7;

/** The left edges of all columns and the right edge of the last. */
export function edgesOf(columns: number, widths: ReadonlyMap<number, number>): number[] {
  const edges = [0];
  for (let col = 0; col < columns; col++) edges.push(edges[col]! + (widths.get(col) ?? COLUMN));
  return edges;
}

/** The column at a distance from the start of the first one. */
export function columnAt(edges: readonly number[], x: number): number {
  let low = 0;
  let high = edges.length - 2;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (edges[middle]! <= x) low = middle;
    else high = middle - 1;
  }
  return low;
}

/** Room for the row numbers. */
export function headWidth(rows: number): number {
  return Math.max(42, String(rows).length * 8 + 18);
}

/** Frozen lines have to leave some of the window to the lines that scroll. */
export function pinned(count: number, room: number, end: (count: number) => number): number {
  let fits = count;
  while (fits > 0 && end(fits) > room * 0.7) fits--;
  return fits;
}

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
  /** Sides where the range goes on in another part of the grid. */
  open: string;
}

/**
 * The outline of the part of a range that lies in one pane. It covers the grid
 * lines around the cells, except at the very edge, where names stand.
 */
export function boxOf(range: Range, pane: Range, edges: readonly number[], head: number): Box | null {
  const top = Math.max(range.top, pane.top);
  const left = Math.max(range.left, pane.left);
  const bottom = Math.min(range.bottom, pane.bottom);
  const right = Math.min(range.right, pane.right, edges.length - 2);
  if (top > bottom || left > right) return null;
  const x = left === 0 ? 0 : 1;
  const y = top === 0 ? 0 : 1;
  const open = [
    range.top < pane.top && 'top',
    range.left < pane.left && 'left',
    range.bottom > pane.bottom && 'bottom',
    range.right > pane.right && 'right',
  ];
  return {
    left: head + edges[left]! - x,
    top: HEAD + top * ROW - y,
    width: edges[right + 1]! - edges[left]! + x,
    height: (bottom - top + 1) * ROW + y,
    open: open.filter(Boolean).join(' '),
  };
}
