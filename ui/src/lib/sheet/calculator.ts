/**
 * Keeps the values of a sheet. After a change it works out the formulas that
 * depend on it and no others, each once and after everything it reads. Nothing
 * here recurses from cell to cell, so a chain can be as long as the sheet.
 */
import type { Range } from './address';
import { calculate, parseFormula, type Formula, type Scope } from './formula';
import { Users, colOf, keyOf, rowOf } from './users';
import { CIRCLE, CellError, Day, type Value } from './values';

/** What a cell says: a formula, or a value that is there already. */
export type Input = Formula | Value;

export interface Change {
  row: number;
  col: number;
  input: Input;
}

function isFormulaInput(input: Input): input is Formula {
  return typeof input === 'object' && input !== null && 'root' in input;
}

/** Formulas repeat a lot when a sheet is loaded again after rows were inserted. */
const parsed = new Map<string, Formula>();

export function readFormula(text: string): Formula {
  let formula = parsed.get(text);
  if (!formula) {
    if (parsed.size > 50_000) parsed.clear();
    formula = parseFormula(text);
    parsed.set(text, formula);
  }
  return formula;
}

export class Calculator implements Scope {
  rows: number;
  columns: number;
  today: number;
  /** By column and then row, which makes adding up a column a walk along an array. */
  #values: Value[][] = [];
  #formulas = new Map<number, Formula>();
  #users = new Users();

  constructor(rows: number, columns: number, today: number) {
    this.rows = rows;
    this.columns = columns;
    this.today = today;
  }

  value(row: number, col: number): Value {
    return this.#values[col]?.[row] ?? null;
  }

  each(range: Range, visit: (value: Exclude<Value, null>, row: number, col: number) => void): void {
    const right = Math.min(range.right, this.#values.length - 1);
    if (range.left === right) {
      const column = this.#values[right];
      if (!column) return;
      const bottom = Math.min(range.bottom, column.length - 1);
      for (let row = range.top; row <= bottom; row++) {
        const value = column[row];
        if (value !== undefined && value !== null) visit(value, row, right);
      }
      return;
    }
    let bottom = -1;
    for (let col = range.left; col <= right; col++) bottom = Math.max(bottom, (this.#values[col]?.length ?? 0) - 1);
    bottom = Math.min(bottom, range.bottom);
    for (let row = range.top; row <= bottom; row++) {
      for (let col = range.left; col <= right; col++) {
        const value = this.#values[col]?.[row];
        if (value !== undefined && value !== null) visit(value, row, col);
      }
    }
  }

  /** Starts over with these cells. */
  load(cells: Iterable<Change>): void {
    this.#values = [];
    this.#formulas = new Map();
    this.#users = new Users();
    for (const change of cells) this.#put(change);
    this.#settle([...this.#formulas.keys()]);
  }

  update(changes: readonly Change[]): void {
    for (const change of changes) this.#put(change);
    this.#settle(changes.map(({ row, col }) => keyOf(row, col)));
  }

  /** Sheets stay open past midnight. */
  setToday(today: number): boolean {
    if (today === this.today) return false;
    this.today = today;
    const daily = [...this.#formulas].filter(([, formula]) => formula.daily).map(([key]) => key);
    this.#settle(daily);
    return daily.length > 0;
  }

  #put({ row, col, input }: Change): void {
    const key = keyOf(row, col);
    const before = this.#formulas.get(key);
    if (before) {
      this.#users.remove(key, before.inputs);
      this.#formulas.delete(key);
    }
    if (isFormulaInput(input)) {
      this.#formulas.set(key, input);
      this.#users.add(key, input.inputs);
    } else {
      this.#set(row, col, input);
    }
  }

  #set(row: number, col: number, value: Value): void {
    let column = this.#values[col];
    if (!column) {
      if (value === null) return;
      column = this.#values[col] = [];
    }
    if (value !== null || row < column.length) column[row] = value;
  }

  #settle(changed: readonly number[]): void {
    // How many of its inputs each affected cell still waits for.
    const waiting = new Map<number, number>();
    const reached = [...new Set(changed)];
    for (const key of reached) waiting.set(key, 0);
    for (let i = 0; i < reached.length; i++) {
      for (const user of this.#users.of(reached[i]!)) {
        const before = waiting.get(user);
        if (before === undefined) reached.push(user);
        waiting.set(user, (before ?? 0) + 1);
      }
    }
    // Only what reads a cell whose value came out different needs work.
    const stale = new Set(changed);
    const ready = reached.filter((key) => waiting.get(key) === 0);
    this.#run(ready, waiting, stale);
    if (waiting.size) {
      const circles = this.#circles(waiting);
      const freed: number[] = [];
      for (const key of circles) {
        waiting.set(key, 0);
        freed.push(key);
      }
      this.#run(freed, waiting, stale, circles);
    }
  }

  #run(ready: number[], waiting: Map<number, number>, stale: Set<number>, circles?: ReadonlySet<number>): void {
    for (let key; (key = ready.pop()) !== undefined; ) {
      waiting.delete(key);
      const formula = this.#formulas.get(key);
      let changed = stale.has(key);
      if (formula && (changed || circles?.has(key))) {
        const row = rowOf(key);
        const col = colOf(key);
        const value = circles?.has(key) ? CIRCLE : calculate(formula, this);
        changed = !same(value, this.value(row, col));
        this.#set(row, col, value);
      }
      for (const user of this.#users.of(key)) {
        if (changed) stale.add(user);
        const left = waiting.get(user);
        if (left === undefined || circles?.has(user)) continue;
        waiting.set(user, left - 1);
        if (left === 1) ready.push(user);
      }
    }
  }

  /**
   * The cells that depend on themselves, among those still waiting. The rest
   * only read such cells and may well catch the error (Tarjan's algorithm,
   * with its own stack).
   */
  #circles(waiting: ReadonlyMap<number, number>): Set<number> {
    const order = new Map<number, number>();
    const low = new Map<number, number>();
    const open: number[] = [];
    const isOpen = new Set<number>();
    const circles = new Set<number>();
    const work: { key: number; users: number[]; next: number }[] = [];
    const enter = (key: number) => {
      order.set(key, order.size);
      low.set(key, order.get(key)!);
      open.push(key);
      isOpen.add(key);
      work.push({ key, users: this.#users.of(key).filter((user) => waiting.has(user)), next: 0 });
    };
    for (const root of waiting.keys()) {
      if (order.has(root)) continue;
      enter(root);
      for (let frame; (frame = work.at(-1)); ) {
        const { key, users } = frame;
        const user = users[frame.next++];
        if (user !== undefined) {
          if (!order.has(user)) enter(user);
          else if (isOpen.has(user)) low.set(key, Math.min(low.get(key)!, order.get(user)!));
          continue;
        }
        work.pop();
        const parent = work.at(-1)?.key;
        if (parent !== undefined) low.set(parent, Math.min(low.get(parent)!, low.get(key)!));
        if (low.get(key) !== order.get(key)) continue;
        const group = open.splice(open.lastIndexOf(key));
        for (const member of group) isOpen.delete(member);
        if (group.length > 1 || users.includes(key)) for (const member of group) circles.add(member);
      }
    }
    return circles;
  }
}

function same(a: Value, b: Value): boolean {
  if (a instanceof Day) return b instanceof Day && a.serial === b.serial;
  if (a instanceof CellError) return b instanceof CellError && a.code === b.code && a.reason === b.reason;
  return a === b;
}
