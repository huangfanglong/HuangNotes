import { describe, expect, it } from 'vitest';
import type { DocNode } from '../types';
import * as commands from './commands';
import type { Cell } from './content';
import { ROW } from './geometry';
import { menuFor } from './menus';
import { fillTarget } from './pointer';
import { copyCells, pasteFrom, pasteText } from './transfer';
import { readName } from './typing';
import { SheetView } from './view.svelte';

function open(cells: Record<string, string | Cell>, more: DocNode = {}) {
  const stored = Object.fromEntries(Object.entries(cells).map(([name, cell]) => [name, typeof cell === 'string' ? { v: cell } : cell]));
  const view = new SheetView({ cells: stored, ...more }, false, () => {});
  return {
    view,
    go: (name: string) => expect(view.goToName(readName(name))).toBe(true),
    cells: () => view.sheet.write().cells as Record<string, Cell>,
    column: (col: number, rows: number) => Array.from({ length: rows }, (_, row) => view.sheet.shown(row, col).text),
  };
}

/** Stands in for the clipboard of the system. */
function clipboard() {
  const data = new Map<string, string>();
  return { setData: (type: string, text: string) => void data.set(type, text), getData: (type: string) => data.get(type) ?? '' } as unknown as DataTransfer;
}

describe('looks', () => {
  it('turns bold, alignment and fill on and off', () => {
    const { view, go, cells } = open({ A1: 'x' });
    go('A1:B1');
    commands.toggleBold(view);
    commands.setAlign(view, 'center');
    commands.setFill(view, 2);
    expect(cells()).toEqual({ A1: { v: 'x', bold: true, align: 'center', fill: 2 }, B1: { bold: true, align: 'center', fill: 2 } });
    commands.toggleBold(view);
    commands.setAlign(view, 'center');
    commands.setFill(view, 2);
    expect(cells()).toEqual({ A1: { v: 'x' } });
  });

  it('counts decimals from what is shown', () => {
    const { view, column } = open({ A1: '1.5', A2: { v: '2', format: 'number' } });
    view.select({ ...view.selection, head: { row: 1, col: 0 } });
    commands.changeDecimals(view, 1);
    expect(column(0, 2)).toEqual(['1.50', '2.00']);
    commands.changeDecimals(view, -1);
    commands.changeDecimals(view, -1);
    expect(column(0, 2)).toEqual(['2', '2']);
    commands.setFormat(view, 'percent');
    expect(column(0, 2)).toEqual(['150%', '200%']);
  });

  it('formats a whole column without filling the largest sheet', () => {
    const { view, go, cells } = open({}, { rows: 9000 });
    go('B:B');
    commands.setFormat(view, 'percent');
    expect(Object.keys(cells())).toHaveLength(200);
  });
});

describe('lines', () => {
  it('adds as many as are selected and selects them', () => {
    const { view, go, column } = open({ A1: 'a', A2: 'b', A3: 'c' });
    go('2:3');
    commands.insert(view, 'row', 'before');
    expect(column(0, 5)).toEqual(['a', '', '', 'b', 'c']);
    expect([view.range.top, view.range.bottom, view.selection.whole]).toEqual([1, 2, 'rows']);
    commands.remove(view, 'row');
    expect(column(0, 3)).toEqual(['a', 'b', 'c']);
    view.undo();
    expect([view.range.top, view.range.bottom]).toEqual([1, 2]);
  });

  it('stays where it is scrolled when columns come and go', () => {
    const { view, go } = open({ A500: 'x' }, { rows: 900 });
    view.scrollTo(0, 5000);
    go('B:B');
    commands.insert(view, 'col', 'before');
    commands.remove(view, 'col');
    view.undo();
    expect(view.y).toBe(5000);
    // Rows that are shown but not stored can't be taken from the ones that are.
    view.scrolled(0, 890 * ROW);
    go('950:960');
    commands.remove(view, 'row');
    expect(view.sheet.shape.rows).toBe(900);
  });

  it('keeps a cell selected when the last lines go', () => {
    const { view, go } = open({ A1: 'a' }, { rows: 3 });
    go('A1:A3');
    commands.remove(view, 'row');
    expect(view.sheet.shape.rows).toBe(1);
    expect(view.selection.active).toEqual({ row: 0, col: 0 });
  });
});

describe('sorting', () => {
  const table = { A1: 'Chapter', B1: 'Words', A2: 'Two', B2: '30', A3: 'One', B3: '10', A4: 'Six', B4: '20', D9: 'apart' };

  it('takes the block around a cell and leaves its heading', () => {
    const { view, go, column } = open(table);
    go('B3');
    commands.sort(view, false);
    expect([column(0, 4), column(1, 4)]).toEqual([['Chapter', 'One', 'Six', 'Two'], ['Words', '10', '20', '30']]);
  });

  it('finds the heading from any column, and from bold type', () => {
    const { view, go, column } = open(table);
    go('A2');
    commands.sort(view, false);
    expect(column(0, 4)).toEqual(['Chapter', 'One', 'Six', 'Two']);
    const names = open({ A1: { v: 'Name', bold: true }, A2: 'Mai', A3: 'Lan' });
    names.go('A3');
    commands.sort(names.view, false);
    expect(names.column(0, 3)).toEqual(['Name', 'Lan', 'Mai']);
    commands.sort(names.view, true);
    expect(names.column(0, 3)).toEqual(['Name', 'Mai', 'Lan']);
  });

  it('leaves frozen rows, and sorts a selection as it is', () => {
    const { view, go, column } = open({ A1: '9', A2: '3', A3: '1', A4: '2' }, { frozenRows: 1 });
    go('A:A');
    commands.sort(view, false);
    expect(column(0, 4)).toEqual(['9', '1', '2', '3']);
    go('A3:A4');
    commands.sort(view, true);
    expect(column(0, 4)).toEqual(['9', '1', '3', '2']);
  });
});

describe('filling', () => {
  it('goes the way that is pulled further', () => {
    const source = { top: 2, left: 2, bottom: 3, right: 2 };
    expect(fillTarget(source, { row: 9, col: 3 })).toEqual({ ...source, bottom: 9 });
    expect(fillTarget(source, { row: 1, col: 2 })).toEqual({ ...source, top: 1 });
    expect(fillTarget(source, { row: 4, col: 6 })).toEqual({ ...source, right: 6 });
    expect(fillTarget(source, { row: 3, col: 2 })).toEqual(source);
  });

  it('fills down from the first row, along a neighbour, and as a series', () => {
    const { view, go, column } = open({ A1: '=ROUND(B1)', B1: '1', B2: '2', B3: '3', C1: 'Mon' });
    go('A1:A2');
    commands.fillFrom(view, 'row');
    expect(column(0, 3)).toEqual(['1', '2', '']);
    go('A3');
    commands.fillFrom(view, 'row');
    expect(column(0, 3)).toEqual(['1', '2', '3']);
    go('C1');
    commands.fillAlong(view);
    expect(column(2, 4)).toEqual(['Mon', 'Tue', 'Wed', '']);
    go('B3:B5');
    commands.continueSeries(view);
    expect(column(1, 5)).toEqual(['1', '2', '3', '4', '5']);
    go('C1');
    view.entry.begin('Fri', true);
    view.entry.commit();
    go('C1:E1');
    commands.continueSeries(view);
    expect([2, 3, 4].map((col) => view.sheet.text(0, col))).toEqual(['Fri', 'Sat', 'Sun']);
  });
});

describe('the clipboard', () => {
  it('carries formulas inside the app and values outside', () => {
    const { view, go, cells } = open({ A1: '2', B1: { v: '=A1*2', bold: true } });
    const data = clipboard();
    go('A1:B1');
    copyCells(view, data, false);
    expect(data.getData('text/plain')).toBe('2\t4');
    go('A2');
    pasteFrom(view, data);
    expect(cells().B2).toEqual({ v: '=A2*2', bold: true });
    expect(view.range).toEqual({ top: 1, left: 0, bottom: 1, right: 1 });
    // The menu reads only text and HTML back. Values alone come from plain text.
    go('A3');
    pasteText(view, data.getData('text/html'), '2\t4');
    go('A4');
    pasteText(view, '', '2\t4');
    expect([cells().B3!.v, cells().B4!.v]).toEqual(['=A3*2', '4']);
  });

  it('moves cells that were cut, once', () => {
    const { view, go, cells } = open({ A1: '2', C1: '=A1' });
    const data = clipboard();
    go('A1');
    copyCells(view, data, true);
    expect(view.cut?.range).toEqual({ top: 0, left: 0, bottom: 0, right: 0 });
    go('B5');
    pasteFrom(view, data);
    expect(cells()).toEqual({ B5: { v: '2' }, C1: { v: '=B5' } });
    pasteFrom(view, data);
    expect(cells()).toEqual({ B5: { v: '2' }, C1: { v: '=B5' } });
    go('B6');
    pasteFrom(view, data);
    expect(cells().B6).toEqual({ v: '2' });
  });

  it('pastes a copied column into a column once', () => {
    const { view, go, cells } = open({ A1: '1', A2: '2' });
    const data = clipboard();
    go('A:A');
    copyCells(view, data, false);
    go('C:C');
    pasteFrom(view, data);
    expect(cells()).toEqual({ A1: { v: '1' }, A2: { v: '2' }, C1: { v: '1' }, C2: { v: '2' } });
  });
});

it('offers what fits the selection', () => {
  const { view, go } = open({}, { frozenRows: 1 });
  const none = { clip: () => {}, paste: () => {}, askWidth: () => {} };
  const labels = () => menuFor(view, none).flatMap((entry) => (typeof entry === 'object' && 'label' in entry ? [entry.label] : []));
  go('2:3');
  expect(labels()).toEqual(expect.arrayContaining(['Insert 2 rows above', 'Delete 2 rows', 'Freeze rows 1 to 3', 'Unfreeze rows']));
  go('B:B');
  expect(labels()).toEqual(expect.arrayContaining(['Insert column to the left', 'Fit width to text', 'Freeze columns A to B']));
  view.readonly = true;
  expect(labels()).toEqual(['Copy']);
});
