/** The stored form of a sheet. Whatever this version doesn't know is kept as it is. */
import type { DocNode } from '../types';
import { MAX_COLUMNS, MAX_ROWS, cellName, columnIndex, columnName, parseCell } from './address';

export type Align = 'left' | 'center' | 'right';
export type Format = 'plain' | 'number' | 'percent' | 'date' | 'text';
export type Fill = 1 | 2 | 3 | 4;

/** Never changed in place: the history shares cells with the sheet. */
export interface Cell {
  /** What was typed. */
  readonly v?: string;
  readonly bold?: boolean;
  readonly align?: Align;
  readonly format?: Format;
  readonly decimals?: number;
  readonly fill?: Fill;
  readonly [name: string]: unknown;
}

export interface Shape {
  readonly rows: number;
  readonly columns: number;
  readonly frozenRows: number;
  readonly frozenColumns: number;
  /** In pixels, for columns that don't have the usual width. */
  readonly widths: ReadonlyMap<number, number>;
}

export interface Contents {
  /** By column and then row. */
  cells: (Cell | undefined)[][];
  shape: Shape;
  /** Other entries of the note, and cells beyond the largest sheet. */
  rest: Record<string, unknown>;
  strays: Record<string, unknown>;
}

export const ROWS = 200;
export const COLUMNS = 26;
export const NARROWEST = 24;
export const WIDEST = 1200;

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function count(value: unknown, otherwise: number, most: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.max(0, Math.min(most, Math.floor(value))) : otherwise;
}

export function isEmpty(cell: Cell | undefined): boolean {
  if (!cell) return true;
  for (const name in cell) if (cell[name] !== undefined && cell[name] !== '') return false;
  return true;
}

/** A cell from outside. What was typed has to be text. */
export function asCell(value: unknown): Cell | undefined {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return undefined;
  const cell = value as Cell;
  return cell.v === undefined || typeof cell.v === 'string' ? cell : { ...cell, v: String(cell.v) };
}

export function readContent(content: DocNode): Contents {
  const { type: _, cells: stored, widths: sizes, rows, columns, frozenRows, frozenColumns, ...rest } = content;
  const cells: Contents['cells'] = [];
  const strays: Record<string, unknown> = {};
  let bottom = 0;
  let right = 0;
  for (const [name, value] of Object.entries(record(stored))) {
    const place = parseCell(name);
    const cell = asCell(value);
    if (!place || !cell) {
      strays[name] = value;
      continue;
    }
    (cells[place.col] ??= [])[place.row] = cell;
    bottom = Math.max(bottom, place.row + 1);
    right = Math.max(right, place.col + 1);
  }
  const widths = new Map<number, number>();
  for (const [name, value] of Object.entries(record(sizes))) {
    const col = /^[A-Za-z]{1,3}$/.test(name) ? columnIndex(name) : -1;
    if (col >= 0 && col < MAX_COLUMNS) widths.set(col, Math.max(NARROWEST, count(value, 0, WIDEST)));
  }
  const shape: Shape = {
    rows: Math.max(1, bottom, count(rows, ROWS, MAX_ROWS)),
    columns: Math.max(1, right, count(columns, COLUMNS, MAX_COLUMNS)),
    frozenRows: count(frozenRows, 0, MAX_ROWS),
    frozenColumns: count(frozenColumns, 0, MAX_COLUMNS),
    widths,
  };
  return { cells, shape, rest, strays };
}

export function writeContent({ cells, shape, rest, strays }: Contents): DocNode {
  const named: Record<string, unknown> = { ...strays };
  cells.forEach((column, col) =>
    column.forEach((cell, row) => {
      if (!isEmpty(cell)) named[cellName(row, col)] = cell;
    }),
  );
  const widths: Record<string, number> = {};
  for (const [col, size] of shape.widths) widths[columnName(col)] = size;
  const { rows, columns, frozenRows, frozenColumns } = shape;
  return { ...rest, type: 'sheet', cells: named, widths, rows, columns, frozenRows, frozenColumns };
}
