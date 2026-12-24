/** Rewrites the references in a formula when cells are copied, moved or pushed aside. */
import { MAX_COLUMNS, MAX_ROWS, type Range } from './address';
import { inSheet, isFormula, rangeOf, tokenize, writeReference, type Corner, type Reference } from './lexer';

export type Axis = 'row' | 'col';

/** Null stands for a cell that is gone. */
type Rewrite = (reference: Reference) => Reference | null;

function rewrite(text: string, change: Rewrite): string {
  if (!isFormula(text)) return text;
  let tokens;
  try {
    tokens = tokenize(text);
  } catch {
    // It gives an error anyway. The typing stays as it is.
    return text;
  }
  let out = '';
  let done = 0;
  for (const token of tokens) {
    if (token.kind !== 'reference') continue;
    const next = change(token.reference);
    if (next === token.reference) continue;
    out += text.slice(done, token.start) + (next ? writeReference(next) : '#REF!');
    done = token.end;
  }
  return out + text.slice(done);
}

/** The formula as it reads in a cell some rows and columns away. Parts with a $ stay. */
export function shifted(text: string, rows: number, cols: number): string {
  if (!rows && !cols) return text;
  return rewrite(text, (reference) => {
    const { shape, from, to } = reference;
    const move = (c: Corner): Corner => ({
      ...c,
      row: c.rowFixed || shape === 'columns' ? c.row : c.row + rows,
      col: c.colFixed || shape === 'rows' ? c.col : c.col + cols,
    });
    const next: Reference = { shape, from: move(from), to: move(to) };
    return inSheet(next) ? next : null;
  });
}

const most = (axis: Axis) => (axis === 'row' ? MAX_ROWS : MAX_COLUMNS) - 1;

/** Whole columns don't care about rows, nor whole rows about columns. */
function untouched(shape: Reference['shape'], axis: Axis): boolean {
  return shape === (axis === 'row' ? 'columns' : 'rows');
}

export function afterInsert(text: string, axis: Axis, at: number, count: number): string {
  return rewrite(text, (reference) => {
    const { shape, from, to } = reference;
    if (untouched(shape, axis) || Math.max(from[axis], to[axis]) < at) return reference;
    const move = (c: Corner): Corner => (c[axis] < at ? c : { ...c, [axis]: c[axis] + count });
    const next = { shape, from: move(from), to: move(to) };
    if (shape === 'cell') return next.from[axis] > most(axis) ? null : next;
    if (Math.min(next.from[axis], next.to[axis]) > most(axis)) return null;
    const trim = (c: Corner): Corner => ({ ...c, [axis]: Math.min(c[axis], most(axis)) });
    return { shape, from: trim(next.from), to: trim(next.to) };
  });
}

export function afterRemove(text: string, axis: Axis, at: number, count: number): string {
  const end = at + count;
  return rewrite(text, (reference) => {
    const { shape, from, to } = reference;
    if (untouched(shape, axis) || Math.max(from[axis], to[axis]) < at) return reference;
    const low = Math.min(from[axis], to[axis]);
    const high = Math.max(from[axis], to[axis]);
    if (low >= at && high < end) return null;
    // A corner that is removed moves to the nearest cell of the range that stays.
    const move = (c: Corner): Corner => {
      const line = c[axis];
      if (line < at) return c;
      if (line >= end) return { ...c, [axis]: line - count };
      return { ...c, [axis]: line === low ? at : at - 1 };
    };
    return { shape, from: move(from), to: move(to) };
  });
}

/** After the cells of `moved` went elsewhere, references to them follow. */
export function afterMove(text: string, moved: Range, rows: number, cols: number): string {
  return rewrite(text, (reference) => {
    const range = rangeOf(reference);
    const inside =
      range.top >= moved.top && range.bottom <= moved.bottom && range.left >= moved.left && range.right <= moved.right;
    if (!inside) return reference;
    const move = (c: Corner): Corner => ({ ...c, row: c.row + rows, col: c.col + cols });
    const next = { shape: reference.shape, from: move(reference.from), to: move(reference.to) };
    return inSheet(next) ? next : null;
  });
}
