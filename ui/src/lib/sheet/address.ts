/** Names of cells and blocks of cells. Rows and columns count from 0, so A1 is 0, 0. */

export interface Position {
  row: number;
  col: number;
}

/** Both corners belong to the block. */
export interface Range {
  top: number;
  left: number;
  bottom: number;
  right: number;
}

export const MAX_ROWS = 100_000;
export const MAX_COLUMNS = 1_000;

const names: string[] = [];

export function columnName(col: number): string {
  let name = names[col];
  if (name === undefined) {
    name = '';
    for (let n = col + 1; n > 0; n = Math.floor((n - 1) / 26)) name = String.fromCharCode(65 + ((n - 1) % 26)) + name;
    names[col] = name;
  }
  return name;
}

export function columnIndex(name: string): number {
  let n = 0;
  for (let i = 0; i < name.length; i++) n = n * 26 + (name.charCodeAt(i) & 31);
  return n - 1;
}

export function cellName(row: number, col: number): string {
  return columnName(col) + (row + 1);
}

export function parseCell(name: string): Position | null {
  const match = /^([A-Za-z]{1,3})([1-9]\d{0,6})$/.exec(name);
  if (!match) return null;
  const row = Number(match[2]) - 1;
  const col = columnIndex(match[1]!);
  return row < MAX_ROWS && col < MAX_COLUMNS ? { row, col } : null;
}

export function rangeName(range: Range): string {
  const from = cellName(range.top, range.left);
  return isCell(range) ? from : `${from}:${cellName(range.bottom, range.right)}`;
}

export function span(a: Position, b: Position): Range {
  return {
    top: Math.min(a.row, b.row),
    left: Math.min(a.col, b.col),
    bottom: Math.max(a.row, b.row),
    right: Math.max(a.col, b.col),
  };
}

export function isCell(range: Range): boolean {
  return range.top === range.bottom && range.left === range.right;
}

export function contains(range: Range, row: number, col: number): boolean {
  return row >= range.top && row <= range.bottom && col >= range.left && col <= range.right;
}

export function sameRange(a: Range, b: Range): boolean {
  return a.top === b.top && a.left === b.left && a.bottom === b.bottom && a.right === b.right;
}

export function height(range: Range): number {
  return range.bottom - range.top + 1;
}

export function width(range: Range): number {
  return range.right - range.left + 1;
}
