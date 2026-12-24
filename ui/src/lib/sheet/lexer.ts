/**
 * Splits a formula into tokens that know where they stand in the text. Changing
 * a reference replaces only its token, so spacing and spelling stay as typed.
 */
import { MAX_COLUMNS, MAX_ROWS, columnIndex, columnName, type Range } from './address';
import { wrong, type ErrorCode } from './values';

export interface Corner {
  row: number;
  col: number;
  /** Written with a $, so copying the formula doesn't shift it. */
  rowFixed: boolean;
  colFixed: boolean;
}

/** `columns` is A:C and `rows` is 1:3. A `cell` has the same corner twice. */
export interface Reference {
  shape: 'cell' | 'area' | 'columns' | 'rows';
  from: Corner;
  to: Corner;
}

interface Place {
  start: number;
  end: number;
}

export type Token = Place &
  (
    | { kind: 'number'; value: number }
    | { kind: 'text'; value: string }
    | { kind: 'reference'; reference: Reference }
    | { kind: 'name'; name: string }
    | { kind: 'error'; code: ErrorCode }
    | { kind: 'mark'; mark: string }
  );

export function isFormula(text: string): boolean {
  return text.length > 1 && (text[0] === '=' || text[0] === '＝');
}

const SPACE = /[\s\u3000]+/y;
const CELLS =
  /(\$?)([A-Za-z]{1,3})(\$?)([1-9]\d{0,6})(?:\s*:\s*(\$?)([A-Za-z]{1,3})(\$?)([1-9]\d{0,6}))?(?![\p{L}\p{N}_.(])/uy;
const COLUMNS = /(\$?)([A-Za-z]{1,3})\s*:\s*(\$?)([A-Za-z]{1,3})(?![\p{L}\p{N}_.($])/uy;
const ROWS = /(\$?)([1-9]\d{0,6})\s*:\s*(\$?)([1-9]\d{0,6})(?![\p{L}\p{N}_.])/uy;
const NUMBER = /(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/y;
const NAME = /[\p{L}_][\p{L}\p{N}_.]*/uy;
const ERROR = /#(?:REF!|NAME\?|VALUE!|DIV\/0!|N\/A|CYCLE!)/iy;
const MARK = /<>|<=|>=|[-+*/^&%=<>(),;:]/y;

/** Chinese input methods type wide forms of the same marks. Positions stay the same. */
function narrow(text: string): string {
  return text.replace(/[！-～]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0));
}

function corner(colFixed: string, col: string, rowFixed: string, row: string): Corner {
  return { row: Number(row) - 1, col: columnIndex(col), rowFixed: rowFixed !== '', colFixed: colFixed !== '' };
}

/** `text` starts with the equals sign. Throws a CellError at anything it doesn't know. */
export function tokenize(text: string): Token[] {
  const plain = narrow(text);
  const tokens: Token[] = [];
  let at = 1;
  const match = (pattern: RegExp): RegExpExecArray | null => {
    pattern.lastIndex = at;
    return pattern.exec(plain);
  };
  while (at < text.length) {
    const start = at;
    let m = match(SPACE);
    if (m) {
      at += m[0].length;
      continue;
    }
    if (/["＂“”]/.test(text[at]!)) {
      const [value, end] = readString(text, at);
      tokens.push({ kind: 'text', value, start, end });
      at = end;
      continue;
    }
    const done = (m: RegExpExecArray) => ({ start, end: (at = start + m[0].length) });
    if ((m = match(CELLS))) {
      const from = corner(m[1]!, m[2]!, m[3]!, m[4]!);
      const to = m[6] ? corner(m[5]!, m[6], m[7]!, m[8]!) : from;
      tokens.push({ kind: 'reference', reference: { shape: m[6] ? 'area' : 'cell', from, to }, ...done(m) });
    } else if ((m = match(COLUMNS))) {
      const from = corner(m[1]!, m[2]!, '', '1');
      const to = corner(m[3]!, m[4]!, '', String(MAX_ROWS));
      tokens.push({ kind: 'reference', reference: { shape: 'columns', from, to }, ...done(m) });
    } else if ((m = match(ROWS))) {
      const from = corner('', 'A', m[1]!, m[2]!);
      const to = corner('', columnName(MAX_COLUMNS - 1), m[3]!, m[4]!);
      tokens.push({ kind: 'reference', reference: { shape: 'rows', from, to }, ...done(m) });
    } else if ((m = match(NUMBER))) {
      tokens.push({ kind: 'number', value: Number(m[0]), ...done(m) });
    } else if ((m = match(NAME))) {
      tokens.push({ kind: 'name', name: m[0].toUpperCase(), ...done(m) });
    } else if ((m = match(ERROR))) {
      tokens.push({ kind: 'error', code: m[0].toUpperCase() as ErrorCode, ...done(m) });
    } else if ((m = match(MARK))) {
      tokens.push({ kind: 'mark', mark: m[0], ...done(m) });
    } else {
      throw wrong(`The formula can't be read from “${text.slice(at, at + 12)}” on.`);
    }
  }
  return tokens;
}

/** Doubled quotes stand for one. Curly quotes, which phones type, work as well. */
function readString(text: string, start: number): [value: string, end: number] {
  const closing = text[start] === '"' ? /"/ : /["＂”]/;
  let value = '';
  for (let i = start + 1; i < text.length; i++) {
    const c = text[i]!;
    if (closing.test(c)) {
      if (text[i + 1] !== c) return [value, i + 1];
      i++;
    }
    value += c;
  }
  throw wrong('A text in the formula has no closing quotation mark.');
}

/** The tokens up to the first thing that can't be read, for a formula that is still being typed. */
export function tokensSoFar(text: string): Token[] {
  if (!isFormula(text)) return [];
  try {
    return tokenize(text);
  } catch {
    let end = text.length;
    // An open string is the usual reason. What stands before it still counts.
    while (end > 1) {
      end = Math.max(text.lastIndexOf('"', end - 1), text.lastIndexOf('“', end - 1), 1);
      try {
        return tokenize(text.slice(0, end));
      } catch {
        // Look before the quotation mark before that.
      }
    }
    return [];
  }
}

export function rangeOf({ from, to }: Reference): Range {
  return {
    top: Math.min(from.row, to.row),
    left: Math.min(from.col, to.col),
    bottom: Math.max(from.row, to.row),
    right: Math.max(from.col, to.col),
  };
}

export function inSheet({ from, to }: Reference): boolean {
  const ok = (c: Corner) => c.row >= 0 && c.col >= 0 && c.row < MAX_ROWS && c.col < MAX_COLUMNS;
  return ok(from) && ok(to);
}

export function writeReference({ shape, from, to }: Reference): string {
  const col = (c: Corner) => (c.colFixed ? '$' : '') + columnName(c.col);
  const row = (c: Corner) => (c.rowFixed ? '$' : '') + (c.row + 1);
  switch (shape) {
    case 'cell':
      return col(from) + row(from);
    case 'area':
      return `${col(from)}${row(from)}:${col(to)}${row(to)}`;
    case 'columns':
      return `${col(from)}:${col(to)}`;
    case 'rows':
      return `${row(from)}:${row(to)}`;
  }
}
