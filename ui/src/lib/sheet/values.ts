/** What a cell can hold once it is worked out, and how one kind turns into another. */
import { isDay, parseDate, showDate } from './dates';

export type ErrorCode = '#REF!' | '#NAME?' | '#VALUE!' | '#DIV/0!' | '#N/A' | '#CYCLE!';

/** Not an `Error`: it is thrown inside formulas, and a stack trace for each would be slow. */
export class CellError {
  constructor(
    readonly code: ErrorCode,
    readonly reason: string,
  ) {}
}

/** A date is a number that remembers it is one, so sums of days show as dates. */
export class Day {
  constructor(readonly serial: number) {}
}

/** An empty cell is null. */
export type Plain = number | string | boolean | Day | null;
export type Value = Plain | CellError;

export const DELETED = new CellError('#REF!', 'The formula points at a cell that is gone.');
export const CIRCLE = new CellError('#CYCLE!', 'The formula depends on its own result.');
export const ZERO = new CellError('#DIV/0!', 'The formula divides by zero or by an empty cell.');
export const NOTHING = new CellError('#N/A', 'Nothing matches what the formula looks for.');

export function wrong(reason: string): CellError {
  return new CellError('#VALUE!', reason);
}

/** Moves the decimal point without the error that multiplying by 0.01 brings. */
export function scale(n: number, places: number): number {
  const [digits, exponent] = n.toExponential().split('e') as [string, string];
  return Number(`${digits}e${Number(exponent) + places}`);
}

const NUMBER = /^[+-]?(?:(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?\s*%?$/i;

export function parseNumber(text: string): number | null {
  const t = text.trim();
  if (!NUMBER.test(t)) return null;
  const n = Number(t.replace(/[,%\s]/g, ''));
  if (!Number.isFinite(n)) return null;
  // Adding 0 turns -0 into 0.
  return (t.endsWith('%') ? scale(n, -2) : n) + 0;
}

/** What a typed text that isn't a formula stands for. */
export function readLiteral(text: string): Plain {
  if (text === '') return null;
  // As in Excel, a leading apostrophe keeps the rest as text.
  if (text.startsWith("'")) return text.slice(1);
  const t = text.trim();
  // Longer texts are prose. They are the bulk of a writer's sheet.
  if (t.length > 40) return text;
  const n = parseNumber(t);
  if (n !== null) return n;
  const date = parseDate(t);
  if (date !== null) return new Day(date);
  const word = t.toLowerCase();
  return word === 'true' ? true : word === 'false' ? false : text;
}

export function toNumber(value: Plain): number {
  if (typeof value === 'number') return value;
  if (value === null) return 0;
  if (value instanceof Day) return value.serial;
  if (typeof value === 'boolean') return value ? 1 : 0;
  const read = readLiteral(value);
  if (typeof read === 'number') return read;
  if (read instanceof Day) return read.serial;
  throw wrong(`“${value.length > 40 ? `${value.slice(0, 40)}…` : value}” is text where a number is needed.`);
}

/** Excel keeps 15 digits, which hides that 0.1 + 0.2 isn't quite 0.3. */
export function numberText(n: number): string {
  return String(Number(n.toPrecision(15))).replace('e', 'E');
}

export function toText(value: Plain): string {
  if (typeof value === 'string') return value;
  if (value === null) return '';
  if (typeof value === 'number') return numberText(value);
  if (value instanceof Day) return dayText(value);
  return value ? 'TRUE' : 'FALSE';
}

export function dayText(day: Day): string {
  return isDay(day.serial) ? showDate(day.serial) : numberText(day.serial);
}

export function toBoolean(value: Plain): boolean {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'string') {
    const word = value.trim().toLowerCase();
    if (word === 'true') return true;
    if (word === 'false') return false;
    throw wrong('Text stands where TRUE or FALSE is needed.');
  }
  return toNumber(value) !== 0;
}

export function finite(n: number): number {
  if (Number.isFinite(n)) return n + 0;
  throw wrong("The result is too large or isn't a number.");
}

/**
 * Ignores case but not accents. The language is fixed: the same sheet has to
 * give the same results on every device.
 */
const collator = new Intl.Collator('en', { sensitivity: 'accent' });

export function sameText(a: string, b: string): boolean {
  return a === b || collator.compare(a, b) === 0;
}

function rank(value: Exclude<Plain, null>): number {
  return typeof value === 'string' ? 1 : typeof value === 'boolean' ? 2 : 0;
}

function blankAs(other: Plain): Exclude<Plain, null> {
  return typeof other === 'string' ? '' : typeof other === 'boolean' ? false : 0;
}

/** Numbers come before text and text before TRUE and FALSE. */
export function compare(a: Plain, b: Plain): number {
  const x = a ?? blankAs(b);
  const y = b ?? blankAs(a);
  const order = rank(x) - rank(y);
  if (order) return order;
  if (typeof x === 'string') return collator.compare(x, y as string);
  return toNumber(x) - toNumber(y);
}

export function sameKind(a: Plain, b: Plain): boolean {
  return a !== null && b !== null && rank(a) === rank(b);
}

export function isNumeric(value: Value): value is number | Day {
  return typeof value === 'number' || value instanceof Day;
}
