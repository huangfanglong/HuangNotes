/** The functions a formula can call, by name. */
import { addMonths, fromSerial, isDay, toSerial } from './dates';
import { bounded, evaluate, type Node, type Run, type Scope } from './evaluate';
import { averageIf, countIf, index, match, sumIf, texts, vlookup, xlookup } from './lookup';
import {
  CellError,
  Day,
  NOTHING,
  ZERO,
  finite,
  isNumeric,
  readLiteral,
  scale,
  toBoolean,
  toNumber,
  toText,
  wrong,
  type Plain,
} from './values';

export interface Definition {
  min: number;
  max: number;
  run: Run;
}

const number = (node: Node | undefined, scope: Scope, otherwise = 0) =>
  node ? toNumber(evaluate(node, scope)) : otherwise;
const whole = (node: Node | undefined, scope: Scope, otherwise = 0) => Math.trunc(number(node, scope, otherwise));
const text = (node: Node | undefined, scope: Scope) => (node ? toText(evaluate(node, scope)) : '');
/** Characters as a reader counts them; splitting by code unit would cut rarer Chinese ones in half. */
const characters = (node: Node | undefined, scope: Scope) => [...text(node, scope)];

function day(node: Node | undefined, scope: Scope): number {
  const serial = Math.floor(number(node, scope));
  if (!isDay(serial)) throw wrong("That isn't a date between the years 1 and 9999.");
  return serial;
}

function date(serial: number): Day {
  if (!isDay(serial)) throw wrong('The date falls outside the years 1 to 9999.');
  return new Day(serial);
}

/**
 * Goes through the numbers in the arguments. In a range, text and TRUE are
 * passed over; written into the formula itself they have to be numbers. The
 * answer tells whether all of them were dates.
 */
function numbers(args: Node[], scope: Scope, visit: (n: number) => void): boolean {
  let dates = 0;
  let others = 0;
  const take = (value: number | Day) => {
    if (value instanceof Day) dates++;
    else others++;
    visit(toNumber(value));
  };
  for (const arg of args) {
    if (arg.kind === 'range') {
      scope.each(arg.range, (value) => {
        if (value instanceof CellError) throw value;
        if (isNumeric(value)) take(value);
      });
    } else {
      const value = evaluate(arg, scope);
      take(value instanceof Day ? value : toNumber(value));
    }
  }
  return dates > 0 && others === 0;
}

const like = (dates: boolean, n: number) => (dates ? new Day(n) : finite(n));

const sum: Run = (args, scope) => {
  let total = 0;
  numbers(args, scope, (n) => (total += n));
  return finite(total);
};

const average: Run = (args, scope) => {
  let total = 0;
  let count = 0;
  const dates = numbers(args, scope, (n) => {
    total += n;
    count++;
  });
  if (!count) throw ZERO;
  return like(dates, total / count);
};

const extreme =
  (pick: (a: number, b: number) => number): Run =>
  (args, scope) => {
    let best: number | null = null;
    const dates = numbers(args, scope, (n) => (best = best === null ? n : pick(best, n)));
    return like(dates, best ?? 0);
  };

const median: Run = (args, scope) => {
  const all: number[] = [];
  const dates = numbers(args, scope, (n) => all.push(n));
  if (!all.length) throw wrong('There are no numbers to take the median of.');
  all.sort((a, b) => a - b);
  const middle = all.length >> 1;
  return like(dates, all.length % 2 ? all[middle]! : (all[middle - 1]! + all[middle]!) / 2);
};

function attempt(node: Node, scope: Scope): Plain | CellError {
  try {
    return evaluate(node, scope);
  } catch (e) {
    if (e instanceof CellError) return e;
    throw e;
  }
}

const count: Run = (args, scope) => {
  let n = 0;
  for (const arg of args) {
    if (arg.kind === 'range') {
      scope.each(arg.range, (value) => void (isNumeric(value) && n++));
    } else {
      const value = attempt(arg, scope);
      const read = typeof value === 'string' ? readLiteral(value) : value;
      if (isNumeric(read) || typeof value === 'boolean') n++;
    }
  }
  return n;
};

const countAll: Run = (args, scope) => {
  let n = 0;
  for (const arg of args) {
    if (arg.kind === 'range') scope.each(arg.range, () => void n++);
    else n++;
  }
  return n;
};

const rounded =
  (how: (n: number) => number): Run =>
  (args, scope) => {
    const n = number(args[0], scope);
    const places = Math.max(-20, Math.min(20, whole(args[1], scope)));
    // 15 digits, so that 0.1 + 0.2 isn't rounded up to 0.4.
    const shifted = Number(scale(Math.abs(n), places).toPrecision(15));
    return finite(Math.sign(n) * scale(how(shifted), -places));
  };

const power: Run = (args, scope) => {
  const base = number(args[0], scope);
  const exponent = number(args[1], scope);
  if (base === 0 && exponent < 0) throw ZERO;
  return finite(base ** exponent);
};

const mod: Run = (args, scope) => {
  const n = number(args[0], scope);
  const divisor = number(args[1], scope);
  if (divisor === 0) throw ZERO;
  return finite(n - divisor * Math.floor(n / divisor));
};

const sqrt: Run = (args, scope) => {
  const n = number(args[0], scope);
  if (n < 0) throw wrong('A negative number has no square root.');
  return Math.sqrt(n);
};

const choose: Run = (args, scope) => {
  if (toBoolean(evaluate(args[0]!, scope))) return evaluate(args[1]!, scope);
  return args[2] ? evaluate(args[2], scope) : false;
};

const firstTrue: Run = (args, scope) => {
  if (args.length % 2) throw wrong('IFS takes pairs of a condition and a result.');
  for (let i = 0; i < args.length; i += 2) {
    if (toBoolean(evaluate(args[i]!, scope))) return evaluate(args[i + 1]!, scope);
  }
  throw NOTHING;
};

const ifError: Run = (args, scope) => {
  const value = attempt(args[0]!, scope);
  if (!(value instanceof CellError)) return value;
  return args[1] ? evaluate(args[1], scope) : '';
};

function truths(args: Node[], scope: Scope): boolean[] {
  const out: boolean[] = [];
  for (const arg of args) {
    if (arg.kind === 'range') {
      scope.each(arg.range, (value) => {
        if (value instanceof CellError) throw value;
        if (typeof value !== 'string') out.push(toBoolean(value));
      });
    } else {
      out.push(toBoolean(evaluate(arg, scope)));
    }
  }
  if (!out.length) throw wrong('There is nothing here that is TRUE or FALSE.');
  return out;
}

const textJoin: Run = (args, scope) => {
  const skip = toBoolean(evaluate(args[1]!, scope));
  const all = texts(args.slice(2), scope, !skip);
  return bounded((skip ? all.filter(Boolean) : all).join(text(args[0], scope)));
};

function length(node: Node | undefined, scope: Scope, otherwise = 1): number {
  const n = whole(node, scope, otherwise);
  if (n < 0) throw wrong("A number of characters can't be negative.");
  return n;
}

const right: Run = (args, scope) => {
  const all = characters(args[0], scope);
  return all.slice(Math.max(0, all.length - length(args[1], scope))).join('');
};

const middle: Run = (args, scope) => {
  const start = whole(args[1], scope);
  if (start < 1) throw wrong('Characters count from 1.');
  return characters(args[0], scope)
    .slice(start - 1, start - 1 + length(args[2], scope))
    .join('');
};

const findText: Run = (args, scope) => {
  const wanted = text(args[0], scope);
  const inside = characters(args[1], scope);
  const start = whole(args[2], scope, 1);
  if (start < 1) throw wrong('Characters count from 1.');
  const before = inside.slice(0, start - 1).join('').length;
  const all = inside.join('');
  const at = all.indexOf(wanted, before);
  if (at < 0 || start > inside.length + 1) throw wrong("The text doesn't contain what FIND looks for.");
  return [...all.slice(0, at)].length + 1;
};

const substitute: Run = (args, scope) => {
  const all = text(args[0], scope);
  const old = text(args[1], scope);
  const next = text(args[2], scope);
  if (!old) return all;
  const parts = all.split(old);
  if (!args[3]) return bounded(parts.join(next));
  const which = whole(args[3], scope);
  if (which < 1) throw wrong('Occurrences count from 1.');
  if (which >= parts.length) return all;
  return bounded(parts.slice(0, which).join(old) + next + parts.slice(which).join(old));
};

const weekday: Run = (args, scope) => {
  const type = whole(args[1], scope, 1);
  // Day 0 was a Saturday. `first` is the day that counts as 1, Sunday being 0.
  const first = type === 1 ? 0 : type === 2 || type === 3 ? 1 : type >= 11 && type <= 17 ? (type - 10) % 7 : -1;
  if (first < 0) throw wrong('WEEKDAY knows the types 1, 2, 3 and 11 to 17.');
  const place = (((day(args[0], scope) - 1 - first) % 7) + 7) % 7;
  return type === 3 ? place : place + 1;
};

const calendar =
  (part: 'year' | 'month' | 'day'): Run =>
  (args, scope) =>
    fromSerial(day(args[0], scope))[part];

const define = (min: number, max: number, run: Run): Definition => ({ min, max, run });
const ANY = 255;

const concat: Definition = define(1, ANY, (args, scope) => bounded(texts(args, scope, false).join('')));

export const FUNCTIONS: ReadonlyMap<string, Definition> = new Map(
  Object.entries({
    SUM: define(1, ANY, sum),
    AVERAGE: define(1, ANY, average),
    MIN: define(1, ANY, extreme(Math.min)),
    MAX: define(1, ANY, extreme(Math.max)),
    MEDIAN: define(1, ANY, median),
    COUNT: define(1, ANY, count),
    COUNTA: define(1, ANY, countAll),
    COUNTIF: define(2, 2, countIf),
    SUMIF: define(2, 3, sumIf),
    AVERAGEIF: define(2, 3, averageIf),

    ROUND: define(1, 2, rounded(Math.round)),
    ROUNDUP: define(1, 2, rounded(Math.ceil)),
    ROUNDDOWN: define(1, 2, rounded(Math.floor)),
    INT: define(1, 1, (args, scope) => Math.floor(number(args[0], scope))),
    ABS: define(1, 1, (args, scope) => Math.abs(number(args[0], scope))),
    MOD: define(2, 2, mod),
    SQRT: define(1, 1, sqrt),
    POWER: define(2, 2, power),

    IF: define(2, 3, choose),
    IFS: define(2, ANY, firstTrue),
    IFERROR: define(1, 2, ifError),
    AND: define(1, ANY, (args, scope) => truths(args, scope).every(Boolean)),
    OR: define(1, ANY, (args, scope) => truths(args, scope).some(Boolean)),
    NOT: define(1, 1, (args, scope) => !toBoolean(evaluate(args[0]!, scope))),

    CONCAT: concat,
    CONCATENATE: concat,
    TEXTJOIN: define(3, ANY, textJoin),
    LEN: define(1, 1, (args, scope) => characters(args[0], scope).length),
    LEFT: define(1, 2, (args, scope) => characters(args[0], scope).slice(0, length(args[1], scope)).join('')),
    RIGHT: define(1, 2, right),
    MID: define(3, 3, middle),
    UPPER: define(1, 1, (args, scope) => text(args[0], scope).toUpperCase()),
    LOWER: define(1, 1, (args, scope) => text(args[0], scope).toLowerCase()),
    TRIM: define(1, 1, (args, scope) => text(args[0], scope).trim().replace(/ {2,}/g, ' ')),
    FIND: define(2, 3, findText),
    SUBSTITUTE: define(3, 4, substitute),

    VLOOKUP: define(3, 4, vlookup),
    XLOOKUP: define(3, 6, xlookup),
    INDEX: define(2, 3, index),
    MATCH: define(2, 3, match),

    DATE: define(3, 3, (args, scope) =>
      date(toSerial(whole(args[0], scope), whole(args[1], scope), whole(args[2], scope))),
    ),
    TODAY: define(0, 0, (_, scope) => new Day(scope.today)),
    DAYS: define(2, 2, (args, scope) => day(args[0], scope) - day(args[1], scope)),
    YEAR: define(1, 1, calendar('year')),
    MONTH: define(1, 1, calendar('month')),
    DAY: define(1, 1, calendar('day')),
    WEEKDAY: define(1, 2, weekday),
    EDATE: define(2, 2, (args, scope) => date(addMonths(day(args[0], scope), whole(args[1], scope)))),
  }),
);
