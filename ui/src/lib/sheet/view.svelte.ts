/** The sheet as it is on screen: what is selected, what is in view, and every change made to it. */
import type { DocNode } from '../types';
import { MAX_COLUMNS, MAX_ROWS, isCell, type Position, type Range } from './address';
import type { Shape } from './content';
import { todaySerial } from './dates';
import { Entry } from './entry.svelte';
import { HEAD, ROW, columnAt, edgesOf, headWidth, pinned } from './geometry';
import { drawLine, type Line } from './line';
import { textMeasure } from './measure';
import { at, edge, fitted, over, region, selected, step, within, type Direction, type Ground, type Selection } from './selection';
import { Sheet, type Draft } from './sheet';

/** Lines drawn beyond the window, so that scrolling doesn't show gaps. */
const AHEAD = { rows: 8, columns: 2 };
/** The sheet grows by this much when its end comes near. */
const GROWTH = { rows: 100, columns: 13 };

const list = (from: number, to: number) => Array.from({ length: Math.max(0, to - from + 1) }, (_, i) => from + i);

/** What only the text field over the cells can do. The component puts it in place. */
export interface Hands {
  /** Gives the keys to the grid. */
  focus: () => void;
  /** Copies or cuts as the keys would. */
  clip: (what: 'copy' | 'cut') => void;
}

export class SheetView {
  #sheet = $state.raw<Sheet>()!;
  /** The sheet itself isn't reactive. This number rises with each change to it. */
  revision = $state(0);
  selection = $state.raw<Selection>(at({ row: 0, col: 0 }));
  readonly = $state(false);
  /** Misspelled words are marked in the fields. */
  spelling = $state(false);
  /** The keys go to the grid. */
  focused = $state(false);
  /** Escape was pressed, so the next Tab leaves the sheet. */
  released = false;

  /** How far the grid is scrolled, and the size of the window onto it. */
  x = $state(0);
  y = $state(0);
  width = $state(1000);
  height = $state(700);
  #grown = $state.raw({ rows: 0, columns: 0 });

  /** Cells that move once they are pasted, and the mark they have on the clipboard. */
  cut = $state.raw<{ range: Range; id: string } | null>(null);
  /** How far the fill handle was pulled. */
  filling = $state.raw<Range | null>(null);
  /** A width that is still being dragged. */
  resizing = $state.raw<ReadonlyMap<number, number> | null>(null);

  readonly entry: Entry;
  hands: Hands = { focus: () => {}, clip: () => {} };
  /** Where Enter goes back to after moving on with Tab. */
  #home: number | null = null;
  #onedit: (read: () => DocNode) => void;

  constructor(content: DocNode, readonly: boolean, onedit: (read: () => DocNode) => void) {
    this.#sheet = new Sheet(content, todaySerial());
    this.readonly = readonly;
    this.#onedit = onedit;
    this.entry = new Entry(this);
  }

  get sheet(): Sheet {
    return this.#sheet;
  }

  /** Takes in what another device wrote. The place in the sheet stays. */
  load(content: DocNode): void {
    this.#sheet = new Sheet(content, todaySerial());
    this.revision++;
    this.cut = null;
    this.selection = fitted(this.selection, this);
  }

  readonly shape: Shape = $derived.by(() => {
    void this.revision;
    return this.#sheet.shape;
  });
  readonly rows = $derived(Math.max(this.shape.rows, this.#grown.rows));
  readonly columns = $derived(Math.max(this.shape.columns, this.#grown.columns));
  readonly edges = $derived(edgesOf(this.columns, this.resizing ?? this.shape.widths));
  /** Width of the row numbers. */
  readonly head = $derived(headWidth(this.rows));

  readonly pinnedRows = $derived(pinned(this.shape.frozenRows, this.height - HEAD, (count) => count * ROW));
  readonly pinnedColumns = $derived(pinned(this.shape.frozenColumns, this.width - this.head, (count) => this.edges[count] ?? Infinity));
  readonly pinnedHeight = $derived(this.pinnedRows * ROW);
  readonly pinnedWidth = $derived(this.edges[this.pinnedColumns]!);

  readonly #firstRow = $derived(this.pinnedRows + Math.floor(this.y / ROW));
  readonly #lastRow = $derived(Math.min(this.rows - 1, Math.floor((this.y + this.height - HEAD) / ROW)));
  readonly #firstCol = $derived(Math.max(this.pinnedColumns, columnAt(this.edges, this.x + this.pinnedWidth)));
  readonly #lastCol = $derived(columnAt(this.edges, this.x + this.width - this.head));

  /** What is drawn of the part that scrolls. */
  readonly drawnRows = $derived(list(Math.max(this.pinnedRows, this.#firstRow - AHEAD.rows), Math.min(this.rows - 1, this.#lastRow + AHEAD.rows)));
  readonly drawnColumns = $derived(
    list(Math.max(this.pinnedColumns, this.#firstCol - AHEAD.columns), Math.min(this.columns - 1, this.#lastCol + AHEAD.columns)),
  );
  readonly frozenRows = $derived(list(0, this.pinnedRows - 1));
  readonly frozenColumns = $derived(list(0, this.pinnedColumns - 1));

  /** Size of the whole grid with its names. */
  readonly fullWidth = $derived(this.head + this.edges[this.columns]!);
  readonly fullHeight = $derived(HEAD + this.rows * ROW);

  readonly range = $derived(selected(this.selection, this));
  readonly wholeRows = $derived(this.selection.whole === 'rows' || this.selection.whole === 'all');
  readonly wholeColumns = $derived(this.selection.whole === 'columns' || this.selection.whole === 'all');

  /** Reads the row again whenever the sheet, the fonts or the columns in view change. */
  line(row: number, cols: readonly number[]): Line {
    void this.revision;
    const start = cols[0] === 0 ? 0 : this.pinnedColumns;
    return drawLine(this.#sheet, row, cols, start, { edges: this.edges, measure: textMeasure() });
  }

  get ground(): Ground {
    return { rows: this.rows, columns: this.columns, filled: (row, col) => this.#sheet.text(row, col) !== '' };
  }

  /** Runs an edit. What it selects is part of it, for undoing and doing it again. */
  change(work: (draft: Draft) => void, after: Selection = this.selection): boolean {
    if (this.readonly) return false;
    const changed = this.#sheet.edit(work, this.selection, after);
    if (changed) this.#changed();
    return changed;
  }

  #changed(): void {
    this.newDay();
    this.revision++;
    this.cut = null;
    this.report();
  }

  /** Says that there is something to save, a text that is still being typed included. */
  report(): void {
    if (!this.readonly) this.#onedit(() => this.#sheet.write(this.entry.unsaved ?? undefined));
  }

  undo(): void {
    this.#restore(this.#sheet.undo());
  }

  redo(): void {
    this.#restore(this.#sheet.redo());
  }

  #restore(selection: Selection | null): void {
    if (!selection) return;
    this.#changed();
    this.select(fitted(selection, this));
  }

  /** Dates in formulas move on when the day does. */
  newDay(): void {
    if (this.#sheet.setToday(todaySerial())) this.revision++;
  }

  select(selection: Selection, show: Position = selection.head): void {
    this.mark(selection);
    this.reveal(show, selection.whole);
  }

  /** Selects without scrolling there. */
  mark(selection: Selection): void {
    this.selection = selection;
    this.released = false;
    this.#home = null;
  }

  go(direction: Direction, { extend = false, jump = false, count = 1 } = {}): void {
    const { active, anchor, head, whole } = this.selection;
    const moved = active.row !== anchor.row || active.col !== anchor.col;
    const from = extend && !moved ? head : active;
    this.#grow(from, count);
    const to = jump ? edge(from, direction, this.ground) : step(from, direction, this.ground, count);
    if (!extend) return this.select(at(to));
    this.select({ active, anchor: moved ? active : anchor, head: to, whole: moved ? null : whole });
  }

  goTo(position: Position, extend = false): void {
    this.select(extend ? { ...this.selection, head: position, whole: null } : at(position));
  }

  /** Goes to cells that were named. Says no if there are none or they lie outside every sheet. */
  goToName(range: Range | null): boolean {
    if (!range || range.top >= MAX_ROWS || range.left >= MAX_COLUMNS) return false;
    const whole = range.bottom === MAX_ROWS - 1 ? 'columns' : range.right === MAX_COLUMNS - 1 ? 'rows' : null;
    this.#grow(whole ? { row: range.top, col: range.left } : { row: range.bottom, col: range.right }, 1);
    this.select(fitted({ ...over(range), whole }, this), { row: range.top, col: range.left });
    return true;
  }

  /** Home and End: the ends of the row, or of everything with Ctrl. */
  goToEnd(end: boolean, all: boolean, extend: boolean): void {
    const { row } = extend ? this.selection.head : this.selection.active;
    const used = this.#sheet.used();
    if (!end) return this.goTo({ row: all ? 0 : row, col: 0 }, extend);
    if (all) return this.goTo({ row: used?.bottom ?? 0, col: used?.right ?? 0 }, extend);
    let col = used?.right ?? 0;
    while (col > 0 && !this.#sheet.text(row, col)) col--;
    this.goTo({ row, col }, extend);
  }

  page(direction: Direction, extend: boolean): void {
    const rows = Math.max(1, Math.floor((this.height - HEAD - this.pinnedHeight) / ROW) - 1);
    const columns = Math.max(1, this.#lastCol - this.#firstCol - 1);
    this.go(direction, { extend, count: direction === 'up' || direction === 'down' ? rows : columns });
  }

  /** Enter and Tab: on to the next cell, around inside a selection of several. */
  advance(by: 'row' | 'col', back = false): void {
    if (!isCell(this.range)) {
      this.selection = within(this.selection, this.range, by, back);
      return this.reveal(this.selection.active);
    }
    const { active } = this.selection;
    const home = this.#home ?? active.col;
    this.#grow(active, 1);
    if (by === 'col') {
      this.select(at(step(active, back ? 'left' : 'right', this.ground)));
      this.#home = home;
    } else {
      this.select(at({ ...step(active, back ? 'up' : 'down', this.ground), col: home }));
    }
  }

  /** The block of data around the cell first, and everything the second time. */
  selectAll(): void {
    const around = region(this.selection.active, this.ground);
    const { top, left, bottom, right } = this.range;
    const larger = around.top < top || around.left < left || around.bottom > bottom || around.right > right;
    const { active } = this.selection;
    if (larger) {
      this.selection = { active, anchor: { row: around.top, col: around.left }, head: { row: around.bottom, col: around.right }, whole: null };
    } else {
      this.selectWhole('all');
    }
  }

  /** Widens the selection to whole rows, whole columns or the sheet. */
  selectWhole(whole: 'rows' | 'columns' | 'all'): void {
    this.selection = { ...this.selection, whole };
  }

  /** The cell under a point of the window, or the nearest one. */
  cellAt(x: number, y: number): Position {
    const across = x - this.head;
    const down = y - HEAD;
    const left = across >= 0 && across < this.pinnedWidth ? across : across + this.x;
    const top = down >= 0 && down < this.pinnedHeight ? down : down + this.y;
    return { row: Math.max(0, Math.min(this.rows - 1, Math.floor(top / ROW))), col: columnAt(this.edges, Math.max(0, left)) };
  }

  /** Tells where the browser has scrolled to. */
  scrolled(x: number, y: number): void {
    this.x = x;
    this.y = y;
    // A short sheet in a large window has to grow more than once to fill it.
    for (let before = 0; before !== this.rows + this.columns; ) {
      before = this.rows + this.columns;
      this.#grow({ row: this.#lastRow, col: this.#lastCol }, 1);
    }
  }

  /** Scrolls there. The grid follows once it is drawn. */
  scrollTo(x: number, y: number): void {
    this.x = Math.max(0, Math.min(x, this.fullWidth - this.width));
    this.y = Math.max(0, Math.min(y, this.fullHeight - this.height));
  }

  /** Makes more of the sheet once a place comes near its end. The note itself grows when something is written there. */
  #grow({ row, col }: Position, ahead: number): void {
    const { rows, columns } = this;
    const more = { rows, columns };
    while (row + ahead > more.rows - 20 && more.rows < MAX_ROWS) more.rows = Math.min(MAX_ROWS, more.rows + GROWTH.rows);
    while (col + 3 > more.columns && more.columns < MAX_COLUMNS) more.columns = Math.min(MAX_COLUMNS, more.columns + GROWTH.columns);
    if (more.rows !== rows || more.columns !== columns) this.#grown = more;
  }

  /** Scrolls just far enough to show a cell. Whole rows are in view wherever the columns are, and the other way round. */
  reveal({ row, col }: Position, whole: Selection['whole'] = null): void {
    let { x, y } = this;
    if (row >= this.pinnedRows && (!whole || whole === 'rows')) {
      const start = row * ROW - this.pinnedHeight;
      const end = (row + 1) * ROW + HEAD - this.height;
      y = Math.min(start, Math.max(end, y));
    }
    if (col >= this.pinnedColumns && (!whole || whole === 'columns')) {
      const start = this.edges[col]! - this.pinnedWidth;
      const end = this.edges[col + 1]! + this.head - this.width;
      x = Math.min(start, Math.max(end, x));
    }
    if (x !== this.x || y !== this.y) this.scrollTo(x, y);
  }
}
