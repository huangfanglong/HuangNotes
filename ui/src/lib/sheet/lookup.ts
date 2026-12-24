/** Functions that look for cells: conditions such as ">=10", and lookups. */
import { MAX_COLUMNS, MAX_ROWS, height, isCell, width, type Range } from './address';
import { evaluate, sound, type Node, type Run, type Scope } from './evaluate';
import {
  CellError,
  Day,
  NOTHING,
  ZERO,
  compare,
  finite,
  isNumeric,
  readLiteral,
  sameKind,
  sameText,
  toBoolean,
  toNumber,
  toText,
  wrong,
  type Plain,
  type Value,
} from './values';

type Test = (value: Value) => boolean;

export function range(node: Node | undefined): Range {
  if (node?.kind !== 'range') throw wrong('The function needs a range such as A1:A9 here.');
  return node.range;
}

/** Whole rows and columns end where the sheet does. */
export function clip(r: Range, scope: Scope): Range {
  return {
    ...r,
    bottom: r.bottom === MAX_ROWS - 1 ? Math.max(r.top, scope.rows - 1) : r.bottom,
    right: r.right === MAX_COLUMNS - 1 ? Math.max(r.left, scope.columns - 1) : r.right,
  };
}

/** `*` stands for any text, `?` for one character, and `~` takes that meaning away. */
function wildcard(text: string): Test | null {
  if (!/[*?~]/.test(text)) return null;
  const chars = [...text.normalize('NFC')];
  let source = '';
  for (let i = 0; i < chars.length; i++) {
    let c = chars[i]!;
    if (c === '*' || c === '?') {
      source += c === '*' ? '.*' : '.';
      continue;
    }
    if (c === '~' && /[*?~]/.test(chars[i + 1] ?? '')) c = chars[++i]!;
    source += c.replace(/[\\^$.*+?()[\]{}|/]/, '\\$&');
  }
  const pattern = new RegExp(`^${source}$`, 'isu');
  return (value) => typeof value === 'string' && pattern.test(value.normalize('NFC'));
}

function equals(wanted: Plain, wildcards: boolean): Test {
  if (typeof wanted === 'string') {
    return (wildcards && wildcard(wanted)) || ((value) => typeof value === 'string' && sameText(value, wanted));
  }
  return (value) => !(value instanceof CellError) && sameKind(value, wanted) && compare(value, wanted) === 0;
}

const isBlank: Test = (value) => value === null || value === '';

/** Reads the condition of COUNTIF and its relatives. */
function condition(wanted: Plain): Test {
  if (typeof wanted !== 'string') return equals(wanted ?? 0, false);
  const [, op, rest] = /^(<=|>=|<>|<|>|=)?([\s\S]*)$/.exec(wanted) as unknown as [string, string | undefined, string];
  const operand = readLiteral(rest);
  if (op === undefined || op === '=' || op === '<>') {
    const same = operand === null ? isBlank : equals(operand, true);
    return op === '<>' ? (value) => !same(value) : same;
  }
  return (value) => {
    if (value instanceof CellError || !sameKind(value, operand)) return false;
    const order = compare(value, operand);
    return op === '<' ? order < 0 : op === '>' ? order > 0 : op === '<=' ? order <= 0 : order >= 0;
  };
}

export const countIf: Run = (args, scope) => {
  const area = clip(range(args[0]), scope);
  const test = condition(evaluate(args[1]!, scope));
  let seen = 0;
  let count = 0;
  scope.each(area, (value) => {
    seen++;
    if (test(value)) count++;
  });
  return test(null) ? count + height(area) * width(area) - seen : count;
};

/** Adds what stands beside the cells that meet the condition. */
function matching(args: Node[], scope: Scope): { sum: number; count: number; dates: number } {
  const tested = clip(range(args[0]), scope);
  const test = condition(evaluate(args[1]!, scope));
  const added = args[2] ? range(args[2]) : tested;
  const total = { sum: 0, count: 0, dates: 0 };
  scope.each(added, (value, row, col) => {
    if (!isNumeric(value) && !(value instanceof CellError)) return;
    if (!test(scope.value(tested.top + row - added.top, tested.left + col - added.left))) return;
    total.sum += toNumber(sound(value));
    total.count++;
    if (value instanceof Day) total.dates++;
  });
  return total;
}

export const sumIf: Run = (args, scope) => finite(matching(args, scope).sum);

export const averageIf: Run = (args, scope) => {
  const { sum, count, dates } = matching(args, scope);
  if (!count) throw ZERO;
  return dates === count ? new Day(sum / count) : finite(sum / count);
};

/** A single row or column. */
interface Line {
  length: number;
  at(i: number): Value;
}

function line(area: Range, scope: Scope): Line {
  const { top, left, bottom, right } = clip(area, scope);
  if (left === right) return { length: bottom - top + 1, at: (i) => scope.value(top + i, left) };
  if (top === bottom) return { length: right - left + 1, at: (i) => scope.value(top, left + i) };
  throw wrong('The lookup needs a single row or column to look in.');
}

function find({ length, at }: Line, test: Test, backwards = false): number {
  if (backwards) {
    for (let i = length - 1; i >= 0; i--) if (test(at(i))) return i;
  } else {
    for (let i = 0; i < length; i++) if (test(at(i))) return i;
  }
  return -1;
}

/** The largest value that isn't above the wanted one, or the smallest that isn't below. */
function nearest({ length, at }: Line, wanted: Plain, side: 'below' | 'above', backwards = false): number {
  const sign = side === 'below' ? 1 : -1;
  let found = -1;
  let best: Plain = null;
  for (let n = 0; n < length; n++) {
    const i = backwards ? length - 1 - n : n;
    const value = at(i);
    if (value instanceof CellError || !sameKind(value, wanted) || compare(value, wanted) * sign > 0) continue;
    if (found < 0 || compare(value, best) * sign > 0) {
      found = i;
      best = value;
    }
  }
  return found;
}

function found(i: number): number {
  if (i < 0) throw NOTHING;
  return i;
}

export const vlookup: Run = (args, scope) => {
  const wanted = evaluate(args[0]!, scope);
  const table = range(args[1]);
  const col = Math.trunc(toNumber(evaluate(args[2]!, scope)));
  if (col < 1) throw wrong('Columns of the table count from 1.');
  if (col > width(table)) throw new CellError('#REF!', 'The table has fewer columns than the formula asks for.');
  const near = args[3] ? toBoolean(evaluate(args[3], scope)) : true;
  const first = line({ ...table, right: table.left }, scope);
  const row = found(near ? nearest(first, wanted, 'below', true) : find(first, equals(wanted, true)));
  return sound(scope.value(table.top + row, table.left + col - 1));
};

export const xlookup: Run = (args, scope) => {
  const wanted = evaluate(args[0]!, scope);
  const inside = clip(range(args[1]), scope);
  const results = clip(range(args[2]), scope);
  const mode = args[4] ? toNumber(evaluate(args[4], scope)) : 0;
  const backwards = args[5] ? toNumber(evaluate(args[5], scope)) < 0 : false;
  const down = inside.left === inside.right;
  if (down ? height(results) !== height(inside) : width(results) !== width(inside)) {
    throw wrong('The two ranges of the lookup differ in length.');
  }
  const cells = line(inside, scope);
  let i: number;
  if (mode === -1 || mode === 1) i = nearest(cells, wanted, mode < 0 ? 'below' : 'above', backwards);
  else i = find(cells, equals(wanted, mode === 2), backwards);
  if (i < 0) {
    if (args[3]) return evaluate(args[3], scope);
    throw NOTHING;
  }
  return sound(scope.value(results.top + (down ? i : 0), results.left + (down ? 0 : i)));
};

export const match: Run = (args, scope) => {
  const wanted = evaluate(args[0]!, scope);
  const cells = line(range(args[1]), scope);
  const mode = args[2] ? toNumber(evaluate(args[2], scope)) : 1;
  if (mode === 0) return found(find(cells, equals(wanted, true))) + 1;
  return found(nearest(cells, wanted, mode > 0 ? 'below' : 'above', mode > 0)) + 1;
};

export const index: Run = (args, scope) => {
  const area = range(args[0]);
  const number = (node: Node) => Math.trunc(toNumber(evaluate(node, scope)));
  let row = number(args[1]!);
  let col = 1;
  if (args[2]) col = number(args[2]);
  else if (area.top === area.bottom && !isCell(area)) [row, col] = [1, row];
  else if (area.left !== area.right) throw wrong('The range has several columns. Say which one.');
  if (row < 1 || col < 1) throw wrong('Positions count from 1.');
  if (row > height(area) || col > width(area)) {
    throw new CellError('#REF!', 'The position lies outside the range.');
  }
  return sound(scope.value(area.top + row - 1, area.left + col - 1));
};

/** Texts of all cells, in reading order. */
export function texts(args: Node[], scope: Scope, blanks: boolean): string[] {
  const out: string[] = [];
  for (const arg of args) {
    if (arg.kind !== 'range') {
      out.push(toText(evaluate(arg, scope)));
    } else if (blanks) {
      const { top, left, bottom, right } = clip(arg.range, scope);
      for (let r = top; r <= bottom; r++) for (let c = left; c <= right; c++) out.push(toText(sound(scope.value(r, c))));
    } else {
      scope.each(arg.range, (value) => out.push(toText(sound(value))));
    }
  }
  return out;
}
