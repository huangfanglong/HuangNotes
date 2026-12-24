/** Formulas while they are typed: where a reference can go, and which cells are meant. */
import { cellName, columnName, rangeName, span, type Position, type Range } from './address';
import { rangeOf, tokenize, tokensSoFar, writeReference } from './lexer';
import type { Selection } from './selection';

/** Whether a click on a cell can put its name at this place of the text. */
export function takesReference(text: string, caret: number): boolean {
  if (!/^[=＝]/.test(text) || caret < 1) return false;
  try {
    const last = tokenize(text.slice(0, caret)).at(-1);
    return !last || (last.kind === 'mark' && last.mark !== ')' && last.mark !== '%');
  } catch {
    // Inside a text in quotes, cells are only words.
    return false;
  }
}

/** The name that pointing at cells puts into a formula. */
export function nameOf({ anchor, head, whole }: Pick<Selection, 'anchor' | 'head' | 'whole'>): string {
  const range = span(anchor, head);
  if (whole === 'columns') return `${columnName(range.left)}:${columnName(range.right)}`;
  if (whole === 'rows') return `${range.top + 1}:${range.bottom + 1}`;
  return rangeName(range);
}

/** The cells a formula mentions so far. */
export function mentioned(text: string): Range[] {
  const out: Range[] = [];
  for (const token of tokensSoFar(text)) if (token.kind === 'reference') out.push(rangeOf(token.reference));
  return out;
}

/** F4 turns the reference at the caret from A1 to $A$1, A$1, $A1 and back. */
export function toggleFixed(text: string, caret: number): { text: string; caret: number } | null {
  const token = tokensSoFar(text).findLast((t) => t.start <= caret && caret <= t.end);
  if (token?.kind !== 'reference') return null;
  const { shape, from, to } = token.reference;
  const fixed = { colFixed: !from.colFixed, rowFixed: from.colFixed === from.rowFixed };
  const name = writeReference({ shape, from: { ...from, ...fixed }, to: { ...to, ...fixed } });
  return { text: text.slice(0, token.start) + name + text.slice(token.end), caret: token.start + name.length };
}

/** Reads what was typed into the name box: B2, B2:D9, B:D or 3:5. */
export function readName(text: string): Range | null {
  const tokens = tokensSoFar(`=${text}`);
  const [token] = tokens;
  return tokens.length === 1 && token?.kind === 'reference' ? rangeOf(token.reference) : null;
}

export function labelOf(selection: Selection, { row, col }: Position): string {
  const { anchor, head, whole } = selection;
  if (whole === 'all') return 'All';
  const range = span(anchor, head);
  const several = range.top !== range.bottom || range.left !== range.right;
  return whole || several ? nameOf(selection) : cellName(row, col);
}
