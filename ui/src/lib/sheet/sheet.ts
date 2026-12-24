/**
 * A sheet that can be edited: its cells, their values and the way back. Every
 * edit is a list of small steps that can be undone in reverse order.
 */
import type { DocNode } from '../types';
import type { Position, Range } from './address';
import { Calculator, readFormula, type Change, type Input } from './calculator';
import { isEmpty, readContent, writeContent, type Cell, type Contents, type Shape } from './content';
import { show, type Shown } from './format';
import { isFormula } from './lexer';
import type { Axis } from './references';
import type { Selection } from './selection';
import { readLiteral, type Value } from './values';

type Step =
  | { kind: 'cell'; row: number; col: number; before: Cell | undefined; after: Cell | undefined }
  /** Rows or columns pushed apart, or closed up again. */
  | { kind: 'gap'; axis: Axis; at: number; count: number; open: boolean }
  | { kind: 'shape'; before: Shape; after: Shape };

interface Edit {
  steps: Step[];
  before: Selection;
  after: Selection;
}

const MOST_EDITS = 300;
/** Bounds the memory that undoing a few huge edits takes. */
const MOST_STEPS = 1_500_000;

function inputOf(cell: Cell | undefined): Input {
  const text = cell?.v;
  if (!text) return null;
  if (cell.format === 'text') return text;
  return isFormula(text) ? readFormula(text) : readLiteral(text);
}

function sameCell(a: Cell | undefined, b: Cell | undefined): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  for (const name in a) if (a[name] !== b[name]) return false;
  for (const name in b) if (!(name in a)) return false;
  return true;
}

export class Sheet {
  #contents: Contents;
  #calculator: Calculator;
  #undo: Edit[] = [];
  #redo: Edit[] = [];

  constructor(content: DocNode, today: number) {
    this.#contents = readContent(content);
    const { rows, columns } = this.shape;
    this.#calculator = new Calculator(rows, columns, today);
    this.#calculator.load(this.#inputs());
  }

  get shape(): Shape {
    return this.#contents.shape;
  }

  cell(row: number, col: number): Cell | undefined {
    return this.#contents.cells[col]?.[row];
  }

  /** What was typed into a cell. */
  text(row: number, col: number): string {
    return this.cell(row, col)?.v ?? '';
  }

  value(row: number, col: number): Value {
    return this.#calculator.value(row, col);
  }

  shown(row: number, col: number): Shown {
    return show(this.cell(row, col), this.value(row, col));
  }

  setToday(today: number): boolean {
    return this.#calculator.setToday(today);
  }

  /** Visits the cells that hold anything, column by column. */
  each(visit: (cell: Cell, row: number, col: number) => void, within?: Range): void {
    const { cells } = this.#contents;
    const right = Math.min(within?.right ?? Infinity, cells.length - 1);
    for (let col = within?.left ?? 0; col <= right; col++) {
      const column = cells[col];
      if (!column) continue;
      const bottom = Math.min(within?.bottom ?? Infinity, column.length - 1);
      for (let row = within?.top ?? 0; row <= bottom; row++) {
        const cell = column[row];
        if (cell) visit(cell, row, col);
      }
    }
  }

  /** The block from A1 to the last cell with something in it. */
  used(): Range | null {
    let bottom = -1;
    let right = -1;
    this.each((cell, row, col) => {
      if (!cell.v) return;
      bottom = Math.max(bottom, row);
      right = Math.max(right, col);
    });
    return bottom < 0 ? null : { top: 0, left: 0, bottom, right };
  }

  /** `typing` is text that is still being typed into a cell. */
  write(typing?: Position & { text: string }): DocNode {
    if (!typing) return writeContent(this.#contents);
    const { row, col, text } = typing;
    const column = (this.#contents.cells[col] ??= []);
    const before = column[row];
    column[row] = { ...before, v: text };
    const content = writeContent(this.#contents);
    if (before) column[row] = before;
    else delete column[row];
    return content;
  }

  /** Runs an edit and says whether anything changed. */
  edit(work: (draft: Draft) => void, before: Selection, after = before): boolean {
    const steps: Step[] = [];
    work(new Draft(this, steps, (step) => this.#take(step, true)));
    if (!steps.length) return false;
    this.#recalculate(steps);
    this.#undo.push({ steps, before, after });
    this.#redo = [];
    let size = 0;
    const keep = this.#undo.findLastIndex((edit) => (size += edit.steps.length) > MOST_STEPS);
    // The newest edit can always be undone, however large.
    this.#undo.splice(0, Math.max(Math.min(keep + 1, this.#undo.length - 1), this.#undo.length - MOST_EDITS));
    return true;
  }

  /** Gives back what was selected before the edit. */
  undo(): Selection | null {
    const edit = this.#undo.pop();
    if (!edit) return null;
    for (const step of edit.steps.toReversed()) this.#take(step, false);
    this.#recalculate(edit.steps);
    this.#redo.push(edit);
    return edit.before;
  }

  redo(): Selection | null {
    const edit = this.#redo.pop();
    if (!edit) return null;
    for (const step of edit.steps) this.#take(step, true);
    this.#recalculate(edit.steps);
    this.#undo.push(edit);
    return edit.after;
  }

  #take(step: Step, forward: boolean): void {
    const { cells } = this.#contents;
    switch (step.kind) {
      case 'cell': {
        const cell = forward ? step.after : step.before;
        if (cell) (cells[step.col] ??= [])[step.row] = cell;
        else delete cells[step.col]?.[step.row];
        break;
      }
      case 'gap':
        this.#contents.cells = gap(cells, step.axis, step.at, step.count, step.open === forward);
        break;
      case 'shape':
        this.#contents.shape = forward ? step.after : step.before;
        break;
    }
  }

  #recalculate(steps: Step[]): void {
    const calculator = this.#calculator;
    calculator.rows = this.shape.rows;
    calculator.columns = this.shape.columns;
    if (steps.some((step) => step.kind === 'gap')) {
      calculator.load(this.#inputs());
      return;
    }
    const changes = new Map<string, Change>();
    for (const step of steps) {
      if (step.kind !== 'cell') continue;
      const { row, col, before, after } = step;
      // Bold or a colour changes nothing about the value.
      if (before?.v === after?.v && (before?.format === 'text') === (after?.format === 'text')) continue;
      changes.set(`${row},${col}`, { row, col, input: inputOf(this.cell(row, col)) });
    }
    calculator.update([...changes.values()]);
  }

  #inputs(): Change[] {
    const out: Change[] = [];
    this.each((cell, row, col) => void (cell.v && out.push({ row, col, input: inputOf(cell) })));
    return out;
  }
}

function gap(cells: Contents['cells'], axis: Axis, at: number, count: number, open: boolean): Contents['cells'] {
  const change = <T>(list: T[]): T[] => {
    if (list.length <= at) return list;
    // Holes stay holes this way. `toSpliced` would fill them.
    return list.slice(0, at).concat(open ? new Array<T>(count) : [], list.slice(open ? at : at + count));
  };
  if (axis === 'col') return change(cells);
  return cells.map((column) => column && change(column));
}

/** What an edit works with. Changes show at once, values only once the edit is done. */
export class Draft {
  readonly sheet: Sheet;
  #steps: Step[];
  #take: (step: Step) => void;

  constructor(sheet: Sheet, steps: Step[], take: (step: Step) => void) {
    this.sheet = sheet;
    this.#steps = steps;
    this.#take = take;
  }

  #add(step: Step): void {
    this.#steps.push(step);
    this.#take(step);
  }

  set(row: number, col: number, cell: Cell | undefined): void {
    const before = this.sheet.cell(row, col);
    const after = isEmpty(cell) ? undefined : cell;
    if (sameCell(before, after)) return;
    this.#add({ kind: 'cell', row, col, before, after });
    const { rows, columns } = this.sheet.shape;
    if (row >= rows || col >= columns) this.shape({ rows: Math.max(rows, row + 1), columns: Math.max(columns, col + 1) });
  }

  /** Changes some entries of a cell. Undefined takes one away. */
  patch(row: number, col: number, changes: Partial<Cell>): void {
    const next: Record<string, unknown> = { ...this.sheet.cell(row, col), ...changes };
    for (const name in next) if (next[name] === undefined) delete next[name];
    this.set(row, col, next);
  }

  gap(axis: Axis, at: number, count: number, open: boolean): void {
    this.#add({ kind: 'gap', axis, at, count, open });
  }

  shape(changes: Partial<Shape>): void {
    const before = this.sheet.shape;
    const after = { ...before, ...changes };
    if (Object.keys(changes).every((name) => after[name as keyof Shape] === before[name as keyof Shape])) return;
    this.#add({ kind: 'shape', before, after });
  }
}
