/** Continues a row or column of cells: 1, 2, 3; Mon, Tue; Chapter 1, Chapter 2. */
import type { Cell } from './content';
import { addMonths, dateLike, fromSerial, parseDate, sameCase } from './dates';
import { decimalsOf, grouped } from './format';
import { isFormula } from './lexer';
import { shifted, type Axis } from './references';
import { numberText, parseNumber, scale } from './values';

/** `auto` repeats a single number and continues everything else; `flip` does the opposite. */
export type Mode = 'auto' | 'flip' | 'copy' | 'series';

const numbered = (count: number, write: (n: number) => string) => Array.from({ length: count }, (_, i) => write(i + 1));

const LISTS = [
  ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'],
  ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'],
  ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
  ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],
  ['Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy', 'Chủ Nhật'],
  ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'],
  numbered(12, (n) => `Tháng ${n}`),
  numbered(12, (n) => `${n}月`),
  [...'一二三四五六日'].map((day) => `星期${day}`),
  [...'一二三四五六日'].map((day) => `周${day}`),
  ['一月', '二月', '三月', '四月', '五月', '六月', '七月', '八月', '九月', '十月', '十一月', '十二月'],
];

type Reading =
  | { kind: 'number' | 'date' | 'other'; text: string; n: number }
  /** “May” is in two lists. Its neighbours tell which one is meant. */
  | { kind: 'list'; text: string; n: number; lists: string[][] }
  | { kind: 'count'; text: string; n: number; before: string; digits: string; after: string };

/** Cells next to each other that belong to one series. */
interface Run {
  start: number;
  cells: Reading[];
  lists: string[][];
}

function read(cell: Cell | undefined): Reading {
  const text = cell?.v ?? '';
  const t = text.trim();
  if (!t || isFormula(text)) return { kind: 'other', text, n: 0 };
  if (cell?.format !== 'text') {
    const n = parseNumber(t);
    if (n !== null) return { kind: 'number', text: t, n };
    const date = parseDate(t);
    if (date !== null) return { kind: 'date', text: t, n: date };
  }
  const word = t.normalize('NFC').toLowerCase();
  const place = (list: string[]) => list.findIndex((entry) => entry.toLowerCase() === word);
  const lists = LISTS.filter((list) => place(list) >= 0);
  if (lists.length) return { kind: 'list', text: t, n: place(lists[0]!), lists };
  // “Scene 7”, and 第7章 with its counting word behind the number.
  const m = /^(.*?)(\d{1,9})(\p{Script=Han}{0,2})$/su.exec(text);
  if (m) return { kind: 'count', text, n: Number(m[2]), before: m[1]!, digits: m[2]!, after: m[3]! };
  return { kind: 'other', text, n: 0 };
}

function runs(cells: Reading[]): Run[] {
  const out: Run[] = [];
  cells.forEach((cell, start) => {
    const run = out.at(-1);
    const last = run?.cells.at(-1);
    let lists = cell.kind === 'list' ? cell.lists : [];
    let joins = last?.kind === cell.kind && cell.kind !== 'other';
    if (last?.kind === 'count' && cell.kind === 'count') joins = last.before === cell.before && last.after === cell.after;
    if (run && joins && cell.kind === 'list') {
      lists = run.lists.filter((list) => cell.lists.includes(list));
      joins = lists.length > 0;
    }
    if (run && joins) {
      run.cells.push(cell);
      run.lists = lists;
    } else {
      out.push({ start, cells: [cell], lists: cell.kind === 'list' ? cell.lists : [] });
    }
  });
  return out;
}

/** The step from each number to the next, if it is always the same one. */
function evenStep(numbers: number[]): number | null {
  // Rounding takes away what 0.3 - 0.2 lacks to 0.1.
  const step = scale(Math.round(scale(numbers[1]! - numbers[0]!, 10)), -10);
  return numbers.every((n, i) => i === 0 || Math.abs(n - numbers[i - 1]! - step) < 1e-9) ? step : null;
}

/** The straight line through uneven numbers, which is how Excel continues them. */
function trend(numbers: number[], place: number): number {
  const middle = (numbers.length - 1) / 2;
  const mean = numbers.reduce((sum, n) => sum + n, 0) / numbers.length;
  let up = 0;
  let across = 0;
  numbers.forEach((n, i) => {
    up += (i - middle) * (n - mean);
    across += (i - middle) ** 2;
  });
  return Number((mean + (up / across) * (place - middle)).toPrecision(12));
}

function numberLike(samples: Reading[], n: number): string {
  const percent = samples.every((sample) => sample.text.endsWith('%'));
  const value = percent ? scale(n, 2) : n;
  const decimals = Math.max(...samples.map((sample) => decimalsOf(sample.text)));
  let text = numberText(value);
  if (decimals > decimalsOf(text)) text = value.toFixed(decimals);
  if (samples.some((sample) => sample.text.includes(','))) text = grouped(text);
  return percent ? `${text}%` : text;
}

function continueDates(serials: number[], place: number): number {
  if (serials.length === 1) return serials[0]! + place;
  const days = serials.map(fromSerial);
  const months = evenStep(days.map(({ year, month }) => year * 12 + month));
  if (months) {
    // 31 January, 28 February and 31 March count as the same day of the month.
    const longest = days.reduce((best, { day }, i) => (day > days[best]!.day ? i : best), 0);
    const at = (i: number) => addMonths(serials[longest]!, months * (i - longest));
    if (serials.every((serial, i) => at(i) === serial)) return at(place);
  }
  const step = evenStep(serials) ?? Math.round((serials.at(-1)! - serials[0]!) / (serials.length - 1));
  return serials[0]! + step * place;
}

/** What stands at a place of a run that goes on in both directions. Place 0 is its first cell. */
function continued({ cells, lists }: Run, place: number, repeat: boolean): string {
  const first = cells[0]!;
  const count = cells.length;
  const own = cells[((place % count) + count) % count]!;
  if (repeat) return own.text;
  const numbers = cells.map((cell) => cell.n);
  const step = count === 1 ? 1 : evenStep(numbers);
  switch (first.kind) {
    case 'number':
      return numberLike(cells, step === null ? trend(numbers, place) : Number((first.n + step * place).toPrecision(15)));
    case 'date':
      return dateLike(first.text, continueDates(numbers, place));
    case 'count': {
      if (step === null) return own.text;
      const n = String(Math.max(0, first.n + step * place));
      return first.before + (first.digits.startsWith('0') ? n.padStart(first.digits.length, '0') : n) + first.after;
    }
    case 'list': {
      const list = lists[0]!;
      const wrap = (n: number) => ((n % list.length) + list.length) % list.length;
      const stride = count === 1 ? 1 : wrap(numbers[1]! - numbers[0]!);
      const even = numbers.every((n, i) => i === 0 || wrap(n - numbers[i - 1]!) === stride);
      return even ? sameCase(first.text, list[wrap(first.n + stride * place)]!) : own.text;
    }
    case 'other':
      return own.text;
  }
}

/**
 * Continues a line of cells. The answer gives the cell at any place counted
 * from the start of the line, also before it.
 */
export function continueLine(cells: (Cell | undefined)[], axis: Axis, mode: Mode): (place: number) => Cell | undefined {
  const series = runs(cells.map(read));
  const single = cells.length === 1 && series[0]!.cells[0]!.kind === 'number';
  const repeat = { copy: true, series: false, auto: single, flip: !single }[mode];
  return (place) => {
    const rounds = Math.floor(place / cells.length);
    const own = place - rounds * cells.length;
    const cell = cells[own];
    if (!cell?.v) return cell;
    if (isFormula(cell.v) && cell.format !== 'text') {
      const away = place - own;
      return { ...cell, v: axis === 'row' ? shifted(cell.v, away, 0) : shifted(cell.v, 0, away) };
    }
    const run = series.findLast((r) => r.start <= own)!;
    return { ...cell, v: continued(run, rounds * run.cells.length + own - run.start, repeat) };
  };
}
