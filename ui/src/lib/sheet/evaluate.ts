/**
 * Works out a parsed formula. Inside, an error is thrown and travels up until
 * something like IFERROR catches it, so functions only deal with sound values.
 */
import { isCell, type Range } from './address';
import {
  CellError,
  Day,
  ZERO,
  compare,
  finite,
  readLiteral,
  scale,
  toNumber,
  toText,
  wrong,
  type Plain,
  type Value,
} from './values';

export type Operator = '+' | '-' | '*' | '/' | '^' | '&' | '=' | '<>' | '<' | '>' | '<=' | '>=';

/** A run of operators of the same strength is one node, so a long sum doesn't nest. */
export type Node =
  | { kind: 'value'; value: Value }
  | { kind: 'range'; range: Range }
  | { kind: 'negate'; of: Node }
  | { kind: 'percent'; of: Node; times: number }
  | { kind: 'chain'; first: Node; rest: { op: Operator; node: Node }[] }
  | { kind: 'call'; run: Run; args: Node[] };

export type Run = (args: Node[], scope: Scope) => Plain;

/** The sheet as a formula sees it. */
export interface Scope {
  /** They bound references to whole columns and rows. */
  readonly rows: number;
  readonly columns: number;
  readonly today: number;
  value(row: number, col: number): Value;
  /** Visits the cells that aren't empty, row by row. */
  each(range: Range, visit: (value: Exclude<Value, null>, row: number, col: number) => void): void;
}

const LONGEST_TEXT = 100_000;

export function sound(value: Value): Plain {
  if (value instanceof CellError) throw value;
  return value;
}

/** Cells that double each other's text would fill the memory within a few rows. */
export function bounded(text: string): string {
  if (text.length > LONGEST_TEXT) throw wrong('The text is too long for a cell.');
  return text;
}

export function evaluate(node: Node, scope: Scope): Plain {
  switch (node.kind) {
    case 'value':
      return sound(node.value);
    case 'range':
      if (!isCell(node.range)) throw wrong('A range stands where a single value is needed.');
      return sound(scope.value(node.range.top, node.range.left));
    case 'negate':
      return 0 - toNumber(evaluate(node.of, scope));
    case 'percent':
      return scale(toNumber(evaluate(node.of, scope)), -2 * node.times);
    case 'chain': {
      let value = evaluate(node.first, scope);
      for (const link of node.rest) value = operate(link.op, value, evaluate(link.node, scope));
      return value;
    }
    case 'call':
      return node.run(node.args, scope);
  }
}

function operate(op: Operator, a: Plain, b: Plain): Plain {
  switch (op) {
    case '&':
      return bounded(toText(a) + toText(b));
    case '=':
      return compare(a, b) === 0;
    case '<>':
      return compare(a, b) !== 0;
    case '<':
      return compare(a, b) < 0;
    case '>':
      return compare(a, b) > 0;
    case '<=':
      return compare(a, b) <= 0;
    case '>=':
      return compare(a, b) >= 0;
    default:
      return calculate(op, dated(a), dated(b));
  }
}

function dated(value: Plain): number | Day {
  const read = typeof value === 'string' ? readLiteral(value) : value;
  return read instanceof Day ? read : toNumber(read === null ? value : read);
}

function calculate(op: '+' | '-' | '*' | '/' | '^', a: number | Day, b: number | Day): number | Day {
  const x = toNumber(a);
  const y = toNumber(b);
  switch (op) {
    case '+':
      // A date and a number of days make a date.
      return a instanceof Day !== b instanceof Day ? new Day(x + y) : finite(x + y);
    case '-':
      return a instanceof Day && !(b instanceof Day) ? new Day(x - y) : finite(x - y);
    case '*':
      return finite(x * y);
    case '/':
      if (y === 0) throw ZERO;
      return finite(x / y);
    case '^':
      if (x === 0 && y < 0) throw ZERO;
      return finite(x ** y);
  }
}
