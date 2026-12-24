/** What the pointer does on the grid: selecting, pointing at cells for a formula, filling, resizing. */
import { drag } from '../graph/board/drag';
import { contains, type Position, type Range } from './address';
import { alike, fillTo, setWidths } from './commands';
import { NARROWEST, WIDEST } from './content';
import { COLUMN, HEAD, ROW } from './geometry';
import type { Selection } from './selection';
import type { SheetView } from './view.svelte';

type Whole = Selection['whole'];

function pointIn(scroller: HTMLElement, event: MouseEvent): { x: number; y: number } {
  const box = scroller.getBoundingClientRect();
  return { x: event.clientX - box.left, y: event.clientY - box.top };
}

/** Names of rows and columns stand for all their cells. */
function wholeAt(view: SheetView, x: number, y: number): Whole {
  if (y < HEAD) return x < view.head ? 'all' : 'columns';
  return x < view.head ? 'rows' : null;
}

/** How far a point lies outside, in steps for scrolling. */
function beyond(value: number, start: number, end: number): number {
  const by = value < start ? value - start : value > end ? value - end : 0;
  return Math.max(-60, Math.min(60, by * 0.25));
}

interface Following {
  over: (cell: Position, event: PointerEvent) => void;
  end?: (kept: boolean) => void;
  click?: () => void;
}

/** Follows the pointer from cell to cell, and scrolls on while it is held outside. */
function follow(view: SheetView, scroller: HTMLElement, press: PointerEvent, whole: Whole, on: Following): void {
  let frame = 0;
  let event = press;
  const look = () => {
    frame = 0;
    const { x, y } = pointIn(scroller, event);
    const start = { x: view.head + (view.x ? view.pinnedWidth : 0), y: HEAD + (view.y ? view.pinnedHeight : 0) };
    const across = whole === 'rows' ? 0 : beyond(x, start.x, view.width);
    const down = whole === 'columns' ? 0 : beyond(y, start.y, view.height);
    const before = [view.x, view.y];
    if (across || down) view.scrollTo(view.x + across, view.y + down);
    const cell = view.cellAt(
      Math.max(across ? start.x : view.head, Math.min(x, view.width - 1)),
      Math.max(down ? start.y : HEAD, Math.min(y, view.height - 1)),
    );
    on.over(cell, event);
    if (view.x !== before[0] || view.y !== before[1]) frame = requestAnimationFrame(look);
  };
  drag(press, {
    move: (now) => {
      event = now;
      if (!frame) look();
    },
    end: (kept) => {
      cancelAnimationFrame(frame);
      on.end?.(kept);
    },
    click: on.click,
  });
}

function covers(view: SheetView, whole: Whole, { row, col }: Position): boolean {
  const { selection, range } = view;
  if (whole === 'rows') return ['rows', 'all'].includes(selection.whole ?? '') && row >= range.top && row <= range.bottom;
  if (whole === 'columns') return ['columns', 'all'].includes(selection.whole ?? '') && col >= range.left && col <= range.right;
  return whole === 'all' ? selection.whole === 'all' : contains(range, row, col);
}

/** Whether an event is about the cells, and not about names or scrollbars. */
export function onCells(view: SheetView, scroller: HTMLElement, event: MouseEvent): boolean {
  const { x, y } = pointIn(scroller, event);
  return wholeAt(view, x, y) === null && x < view.width && y < view.height;
}

/** Where a selection begins that a press on a cell or a name starts. */
function startOf(whole: Whole, { row, col }: Position): Position {
  if (!whole) return { row, col };
  return { row: whole === 'rows' ? row : 0, col: whole === 'columns' ? col : 0 };
}

/** Selects what a menu was opened on, unless it is selected already. */
export function aim(view: SheetView, scroller: HTMLElement, event: MouseEvent): void {
  const { x, y } = pointIn(scroller, event);
  const whole = wholeAt(view, x, y);
  const cell = view.cellAt(x, y);
  if (covers(view, whole, cell)) return;
  const first = startOf(whole, cell);
  view.mark({ active: first, anchor: first, head: first, whole });
}

export function pressGrid(view: SheetView, scroller: HTMLElement, event: PointerEvent): void {
  const { x, y } = pointIn(scroller, event);
  // The scrollbars lie beyond.
  if (event.button !== 0 || x >= view.width || y >= view.height) return;
  const { entry } = view;
  const whole = wholeAt(view, x, y);
  const touch = event.pointerType === 'touch';
  const cell = view.cellAt(x, y);

  if (!touch && whole !== 'all' && entry.points) {
    const { pointed } = entry;
    const anchor = event.shiftKey && pointed ? pointed.anchor : cell;
    entry.point({ anchor, head: cell, whole });
    follow(view, scroller, event, whole, {
      over: (head) => {
        if (head.row !== entry.pointed?.head.row || head.col !== entry.pointed.head.col) entry.point({ anchor, head, whole });
      },
    });
    return;
  }

  entry.finish();
  if (!touch) view.hands.focus();
  const first = startOf(whole, cell);
  const further = event.shiftKey && whole === view.selection.whole;
  const { active, anchor } = further ? view.selection : { active: first, anchor: first };
  const select = (head: Position) => {
    if (head.row === view.selection.head.row && head.col === view.selection.head.col && view.selection.anchor === anchor) return;
    view.mark({ active, anchor, head, whole });
  };
  if (touch) {
    // A finger that moves scrolls the grid.
    drag(event, { move: () => {}, end: () => {}, click: () => select(whole ? first : cell) });
    return;
  }
  select(further ? cell : first);
  follow(view, scroller, event, whole, { over: select, click: () => !whole && view.reveal(cell) });
}

/** The selection and the cells that filling reaches: down or across, whichever is further. */
export function fillTarget(source: Range, { row, col }: Position): Range {
  const down = row > source.bottom ? row - source.bottom : Math.min(0, row - source.top);
  const across = col > source.right ? col - source.right : Math.min(0, col - source.left);
  if (!down && !across) return source;
  if (Math.abs(down) * ROW >= Math.abs(across) * COLUMN) return { ...source, ...(down > 0 ? { bottom: row } : { top: row }) };
  return { ...source, ...(across > 0 ? { right: col } : { left: col }) };
}

export function pressHandle(view: SheetView, scroller: HTMLElement, event: PointerEvent): void {
  if (event.button !== 0) return;
  let flip = false;
  follow(view, scroller, event, null, {
    over: (cell, now) => {
      flip = now.ctrlKey || now.metaKey;
      view.filling = fillTarget(view.range, cell);
    },
    end: (kept) => {
      const target = view.filling;
      view.filling = null;
      if (kept && target) fillTo(view, target, flip ? 'flip' : 'auto');
    },
  });
}

export function pressGrip(view: SheetView, event: PointerEvent, col: number): void {
  if (event.button !== 0) return;
  const cols = alike(view, col);
  const before = view.edges[col + 1]! - view.edges[col]!;
  let size = before;
  drag(event, {
    move: (now) => {
      size = Math.max(NARROWEST, Math.min(WIDEST, Math.round(before + now.clientX - event.clientX)));
      const widths = new Map(view.sheet.shape.widths);
      for (const each of cols) widths.set(each, size);
      view.resizing = widths;
    },
    end: (kept) => {
      view.resizing = null;
      if (kept) setWidths(view, cols.map((each) => [each, size]));
    },
  });
}
