import { describe, expect, it, vi } from 'vitest';
import type { DocNode } from '../types';
import { rangeName } from './address';
import { COLUMN, HEAD, ROW } from './geometry';
import { press } from './keys';
import { SheetView } from './view.svelte';

/** A sheet with a text field that behaves like the one on screen. */
function open(cells: Record<string, string> = {}, more: DocNode = {}, readonly = false) {
  const onedit = vi.fn<(read: () => DocNode) => void>();
  const content = { cells: Object.fromEntries(Object.entries(cells).map(([name, v]) => [name, { v }])), ...more };
  const view = new SheetView(content, readonly, onedit);
  const { entry } = view;
  const caret = { selectionStart: 0, selectionEnd: 0 };
  entry.field = caret;
  let placed: object | null = null;
  const settle = () => {
    if (!entry.caret || entry.caret === placed) return;
    placed = entry.caret;
    caret.selectionStart = caret.selectionEnd = entry.caret.at;
  };
  return {
    view,
    entry,
    onedit,
    caret,
    /** Presses keys such as `Ctrl+Shift+ArrowDown`. */
    keys(...names: string[]) {
      return names.map((name) => {
        const parts = name.split('+');
        const key = parts.pop()!;
        const handled = press(view, { key, ctrlKey: parts.includes('Ctrl'), metaKey: false, shiftKey: parts.includes('Shift'), altKey: parts.includes('Alt') });
        settle();
        return handled;
      });
    },
    type(text: string) {
      if (!entry.open && entry.begin('', true)) caret.selectionStart = caret.selectionEnd = 0;
      if (!entry.open) return;
      settle();
      const { selectionStart: start, selectionEnd: end } = caret;
      caret.selectionStart = caret.selectionEnd = start + text.length;
      entry.write(entry.text.slice(0, start) + text + entry.text.slice(end));
    },
    at: () => {
      const { row, col } = view.selection.active;
      return rangeName({ top: row, bottom: row, left: col, right: col });
    },
    range: () => rangeName(view.range),
    text: (row: number, col: number) => view.sheet.text(row, col),
    saved: () => Object.fromEntries(Object.entries(onedit.mock.lastCall![0]().cells as Record<string, { v: string }>).map(([name, { v }]) => [name, v])),
  };
}

const DATA = { A1: 'a', B1: 'b', A2: 'c', A3: 'd', A6: 'e', C6: 'f' };

describe('moving about', () => {
  it('goes with arrows, to edges and to ends', () => {
    const { keys, at, range } = open(DATA);
    const after = (...names: string[]) => (keys(...names), at());
    expect(after('ArrowDown', 'ArrowRight')).toBe('B2');
    expect(after('Ctrl+Home')).toBe('A1');
    expect(after('ArrowUp', 'ArrowLeft')).toBe('A1');
    expect(after('Ctrl+ArrowDown')).toBe('A3');
    expect(after('Ctrl+ArrowDown')).toBe('A6');
    expect(after('End')).toBe('C6');
    expect(after('Home')).toBe('A6');
    expect(after('Ctrl+End')).toBe('C6');
    expect(after('Ctrl+Home', 'Ctrl+ArrowRight', 'Ctrl+ArrowRight')).toBe('Z1');
    keys('Ctrl+Home', 'Ctrl+Shift+ArrowDown', 'Shift+ArrowRight');
    expect([at(), range()]).toEqual(['A1', 'A1:B3']);
    keys('Shift+ArrowUp', 'Shift+ArrowUp', 'Shift+ArrowUp');
    expect(range()).toBe('A1:B1');
  });

  it('pages by what is in view and grows at the end', () => {
    const { keys, view, at } = open({}, { rows: 60 });
    view.height = HEAD + 20 * ROW;
    keys('PageDown', 'PageDown');
    expect(at()).toBe('A39');
    keys('PageDown');
    expect(at()).toBe('A58');
    expect(view.rows).toBeGreaterThan(100);
    // Looking around isn't an edit.
    expect(view.sheet.shape.rows).toBe(60);
  });

  it('selects the block of data and then everything', () => {
    const { keys, range, view } = open(DATA);
    keys('Ctrl+a');
    expect(range()).toBe('A1:B3');
    keys('Ctrl+a');
    expect(view.selection.whole).toBe('all');
    keys('ArrowDown', 'Shift+ ');
    expect([range(), view.selection.whole]).toEqual(['A2:Z2', 'rows']);
  });

  it('returns with Enter to the column where Tab began', () => {
    const { type, keys, at } = open();
    keys('ArrowRight');
    type('1');
    keys('Tab');
    type('2');
    keys('Tab');
    type('3');
    keys('Enter');
    expect(at()).toBe('B2');
    keys('Tab', 'ArrowDown', 'Enter');
    expect(at()).toBe('C4');
  });

  it('walks around inside a selection', () => {
    const { view, keys, at, range } = open();
    view.select({ active: { row: 0, col: 0 }, anchor: { row: 0, col: 0 }, head: { row: 1, col: 1 }, whole: null });
    const seen = ['Tab', 'Tab', 'Tab', 'Tab', 'Enter', 'Enter', 'Shift+Enter', 'Shift+Tab'].map((key) => (keys(key), at()));
    expect(seen).toEqual(['B1', 'A2', 'B2', 'A1', 'A2', 'B1', 'A2', 'B1']);
    expect(range()).toBe('A1:B2');
  });

  it('scrolls just far enough, past what is frozen', () => {
    const { view, keys } = open({}, { frozenRows: 2, frozenColumns: 1 });
    view.height = HEAD + 10 * ROW;
    view.width = view.head + 5 * COLUMN;
    keys(...Array<string>(12).fill('ArrowDown'));
    expect(view.y).toBe(3 * ROW);
    keys(...Array<string>(8).fill('ArrowUp'));
    expect(view.y).toBe(2 * ROW);
    keys('ArrowUp', 'ArrowUp', 'ArrowUp');
    expect(view.y).toBe(0);
    keys(...Array<string>(6).fill('ArrowRight'));
    expect(view.x).toBe(2 * COLUMN);
    expect(view.cellAt(view.head + 10, HEAD + 10)).toEqual({ row: 0, col: 0 });
    expect(view.cellAt(view.head + COLUMN + 10, HEAD + 2 * ROW + 1)).toEqual({ row: 2, col: 3 });
  });

  it('draws only what is in view', () => {
    const { view } = open({}, { rows: 10_000, columns: 100 });
    view.scrolled(20 * COLUMN, 5000 * ROW);
    expect(view.drawnRows.length).toBeLessThan(60);
    expect(view.drawnRows).toContain(5000);
    expect(view.drawnColumns.length).toBeLessThan(20);
    expect(view.drawnColumns).toContain(20);
  });

  it('lets Tab leave after Escape', () => {
    const { keys } = open();
    expect(keys('Escape', 'Tab')).toEqual([false, false]);
    expect(keys('ArrowDown', 'Tab')).toEqual([true, true]);
  });
});

describe('typing', () => {
  it('replaces, keeps with Enter and gives up with Escape', () => {
    const { type, keys, text, entry, onedit, at } = open({ A1: 'old' });
    type('n');
    type('ew');
    keys('Enter');
    expect([text(0, 0), at()]).toEqual(['new', 'A2']);
    keys('ArrowUp');
    type('x');
    keys('Escape');
    expect([text(0, 0), entry.open]).toEqual(['new', false]);
    expect(onedit).toHaveBeenCalled();
  });

  it('begins an empty entry for an input method and keeps all it writes', () => {
    const { entry, text, keys } = open({ A1: 'old' });
    entry.begin('', true);
    for (const step of ['t', 'to', 'tô', 'tôi']) entry.write(step);
    keys('Enter');
    expect(text(0, 0)).toBe('tôi');
  });

  it('edits in place with F2, where arrows move the caret', () => {
    const { keys, entry, caret, type, text, at } = open({ A1: 'cat' });
    keys('F2');
    expect([entry.text, caret.selectionStart]).toEqual(['cat', 3]);
    expect(keys('ArrowLeft')).toEqual([false]);
    type('s');
    keys('Enter');
    expect([text(0, 0), at()]).toEqual(['cats', 'A2']);
    type('dog');
    expect(keys('ArrowRight')).toEqual([true]);
    expect([text(1, 0), at()]).toEqual(['dog', 'B2']);
  });

  it('offers half-written text for saving, but not half a formula', () => {
    const { type, keys, saved, onedit } = open({ A1: 'old' });
    type('A long');
    expect(saved()).toEqual({ A1: 'A long' });
    keys('Escape');
    expect(saved()).toEqual({ A1: 'old' });
    onedit.mockClear();
    type('=SUM(');
    expect(onedit).not.toHaveBeenCalled();
  });

  it('breaks lines with Alt+Enter and fills a selection with Ctrl+Enter', () => {
    const { type, keys, text, view } = open();
    type('one');
    keys('Alt+Enter');
    type('two');
    keys('Enter');
    expect(text(0, 0)).toBe('one\ntwo');
    keys('Shift+ArrowRight', 'Shift+ArrowDown');
    type('=A1');
    keys('Ctrl+Enter');
    expect([text(1, 0), text(1, 1), text(2, 0), text(2, 1)]).toEqual(['=A1', '=B1', '=A2', '=B2']);
    view.undo();
    expect(text(2, 1)).toBe('');
  });

  it('keeps an entry open while another device changes the sheet', () => {
    const { type, view, keys, text } = open({ A1: 'old' });
    keys('ArrowDown', 'ArrowDown');
    type('mine');
    view.load({ cells: { A1: { v: 'theirs' } } });
    keys('Enter');
    expect([text(0, 0), text(2, 0)]).toEqual(['theirs', 'mine']);
  });

  it('changes nothing in a sheet that is only for reading', () => {
    const { type, keys, text, entry, at } = open({ A1: 'x' }, {}, true);
    type('y');
    expect(keys('Delete', 'F2', 'Ctrl+b', 'ArrowDown')).toEqual([false, false, false, true]);
    expect([text(0, 0), entry.open, at()]).toEqual(['x', false, 'A2']);
  });
});

describe('pointing at cells', () => {
  const cell = (row: number, col: number) => ({ row, col });

  it('puts references where one can stand', () => {
    const { type, entry, keys, text, view } = open({ A1: '1', A2: '2', B2: '3' });
    keys('ArrowRight', 'ArrowRight');
    type('=');
    expect(entry.points).toBe(true);
    entry.point({ anchor: cell(0, 0), head: cell(0, 0), whole: null });
    expect(entry.text).toBe('=A1');
    // Dragging on makes a range of it.
    entry.point({ anchor: cell(0, 0), head: cell(1, 1), whole: null });
    expect(entry.text).toBe('=A1:B2');
    entry.point({ anchor: cell(1, 1), head: cell(1, 1), whole: null });
    keys('F4');
    expect(entry.text).toBe('=$B$2');
    expect(entry.points).toBe(false);
    type('*SUM(');
    entry.point({ anchor: cell(0, 0), head: cell(0, 1), whole: 'columns' });
    expect(entry.mentioned.map((range) => [range.left, range.right])).toEqual([[1, 1], [0, 1]]);
    keys('Enter');
    expect(text(0, 2)).toBe('=$B$2*SUM(A:B');
    expect(view.sheet.shown(0, 2).text).toBe('18');
  });

  it('points with the arrow keys', () => {
    const { type, entry, keys, text } = open({ A1: '1', A2: '2', A3: '3' });
    keys('ArrowDown', 'ArrowDown', 'ArrowDown');
    type('=SUM(');
    keys('ArrowUp', 'Ctrl+Shift+ArrowUp');
    expect(entry.text).toBe('=SUM(A1:A3');
    type(')');
    keys('ArrowRight');
    expect(text(3, 0)).toBe('=SUM(A1:A3)');
  });

  it('doesn’t point inside a text or behind a value', () => {
    const { type, entry } = open();
    type('="see ');
    expect(entry.points).toBe(false);
    type('" & 5');
    expect(entry.points).toBe(false);
    type(',');
    expect(entry.points).toBe(true);
  });
});
