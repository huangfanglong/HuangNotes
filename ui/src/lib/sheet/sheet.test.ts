import { describe, expect, it } from 'vitest';
import type { DocNode } from '../types';
import { parseCell, type Range } from './address';
import type { Cell } from './content';
import { clearText, fillCells, formatCells, insertLines, landing, moveCells, pasteCells, removeLines, sortRows, typeText } from './edits';
import { readName } from './typing';
import { at } from './selection';
import { Sheet, type Draft } from './sheet';

const HOME = at({ row: 0, col: 0 });

function open(cells: Record<string, string | Cell>, more: DocNode = {}) {
  const sheet = new Sheet({ cells: Object.fromEntries(Object.entries(cells).map(([name, cell]) => [name, typeof cell === 'string' ? { v: cell } : cell])), ...more }, 46380);
  const place = (name: string) => parseCell(name)!;
  return {
    sheet,
    edit: (work: (draft: Draft) => void) => sheet.edit(work, HOME),
    type: (name: string, text: string) => sheet.edit((draft) => typeText(draft, area(name), text, place(name)), HOME),
    shown: (...names: string[]) => names.map((name) => sheet.shown(place(name).row, place(name).col).text),
    text: (...names: string[]) => names.map((name) => sheet.text(place(name).row, place(name).col)),
    stored: () => sheet.write().cells as Record<string, Cell>,
  };
}

const area = (name: string): Range => readName(name)!;

describe('storing', () => {
  it('starts from nothing', () => {
    expect(open({}).sheet.write()).toEqual({ type: 'sheet', cells: {}, widths: {}, rows: 200, columns: 26, frozenRows: 0, frozenColumns: 0 });
    expect(new Sheet({}, 0).shape.rows).toBe(200);
  });

  it('keeps what it doesn’t know, and never stores results', () => {
    const content: DocNode = {
      type: 'sheet',
      cells: { B2: { v: '=SUM(A1:A9)', bold: true, format: 'number', decimals: 2, note: { by: 'later version' } }, ZZZZ9: { v: 'far' }, A1: { v: '4' } },
      widths: { A: 160 },
      rows: 300,
      columns: 26,
      frozenRows: 1,
      frozenColumns: 0,
      files: ['abc'],
      future: 1,
    };
    const sheet = new Sheet(structuredClone(content), 0);
    expect(sheet.shown(1, 1).text).toBe('4.00');
    expect(sheet.write()).toEqual(content);
  });

  it('includes what is still being typed without changing the sheet', () => {
    const { sheet } = open({ A1: { v: 'old', bold: true } });
    const cells = (typing?: { row: number; col: number; text: string }) => sheet.write(typing).cells;
    expect(cells({ row: 0, col: 0, text: 'new' })).toEqual({ A1: { v: 'new', bold: true } });
    expect(cells({ row: 7, col: 2, text: 'more' })).toEqual({ A1: { v: 'old', bold: true }, C8: { v: 'more' } });
    expect(cells()).toEqual({ A1: { v: 'old', bold: true } });
  });

  it('grows to hold what is stored or typed', () => {
    const { sheet, type } = open({ AB500: 'x' });
    expect([sheet.shape.rows, sheet.shape.columns]).toEqual([500, 28]);
    type('A600', 'y');
    expect(sheet.shape.rows).toBe(600);
    sheet.undo();
    expect(sheet.shape.rows).toBe(500);
  });
});

describe('typing', () => {
  it('shows a plain value as it was typed and its result in formulas', () => {
    const { shown } = open({ A1: '1,200', A2: '12.50%', A3: '24 Dec 1923', A4: '007', A5: "'5", A6: '=A1+A4', A7: '=A3+1', A8: '=1/3', A9: '=A5&"!"' });
    expect(shown('A1', 'A2', 'A3', 'A4', 'A5', 'A6', 'A7', 'A8', 'A9')).toEqual(['1,200', '12.50%', '24 Dec 1923', '007', '5', '1207', '1923-12-25', '0.3333333333', '5!']);
  });

  it('writes numbers in the chosen format', () => {
    const { shown } = open({
      A1: { v: '1234.5', format: 'number' },
      A2: { v: '1234.5', format: 'number', decimals: 2 },
      A3: { v: '-1234567.891', format: 'number', decimals: 0 },
      A4: { v: '0.1234', format: 'percent' },
      A5: { v: '0.1234', format: 'percent', decimals: 0 },
      A6: { v: '46380', format: 'date' },
      A7: { v: '=1+1', format: 'text' },
      A8: { v: '2', decimals: 2 },
      A9: { v: 'word', format: 'number' },
    });
    expect(shown('A1', 'A2', 'A3', 'A4', 'A5', 'A6', 'A7', 'A8', 'A9')).toEqual(['1,234.5', '1,234.50', '-1,234,568', '12.34%', '12%', '2026-12-24', '=1+1', '2.00', 'word']);
  });

  it('takes a bare number in a percent cell as percent', () => {
    const { type, text, shown } = open({ A1: { format: 'percent' }, A2: { v: '0.5', format: 'percent' } });
    type('A1', '50');
    type('A2', '0.6');
    expect(text('A1', 'A2')).toEqual(['50%', '0.6']);
    expect(shown('A1', 'A2')).toEqual(['50%', '60%']);
  });

  it('works out a cell again when it becomes text', () => {
    const { edit, shown } = open({ A1: '5', B1: '=SUM(A1)' });
    edit((draft) => formatCells(draft, area('A1'), { format: 'text' }));
    expect(shown('B1')).toEqual(['0']);
  });
});

describe('rows and columns', () => {
  const cells = { A1: 'n', A2: '1', A3: '2', A4: '3', B4: '=SUM(A2:A4)', C1: '=A4*2', C4: { v: '9', bold: true, format: 'percent' as const } };

  it('inserts rows, with references and looks', () => {
    const { edit, sheet, text, shown, stored } = open(cells, { frozenRows: 1 });
    edit((draft) => void insertLines(draft, 'row', 3, 2, 3));
    expect(text('A6', 'B6', 'C1')).toEqual(['3', '=SUM(A2:A6)', '=A6*2']);
    expect(shown('B6', 'C1')).toEqual(['6', '6']);
    expect(stored().C4).toEqual({ bold: true, format: 'percent' });
    expect([sheet.shape.rows, sheet.shape.frozenRows]).toEqual([202, 1]);
    sheet.undo();
    expect(stored()).toEqual(open(cells).stored());
    expect(shown('B4')).toEqual(['6']);
    sheet.redo();
    expect(shown('B6')).toEqual(['6']);
  });

  it('deletes rows', () => {
    const { edit, sheet, text, shown, stored } = open(cells);
    edit((draft) => removeLines(draft, 'row', 2, 2));
    expect(text('C1')).toEqual(['=#REF!*2']);
    expect(shown('C1')).toEqual(['#REF!']);
    expect(sheet.shape.rows).toBe(198);
    sheet.undo();
    expect(stored()).toEqual(open(cells).stored());
    edit((draft) => removeLines(draft, 'row', 1, 1));
    expect(text('B3')).toEqual(['=SUM(A2:A3)']);
    expect(shown('B3')).toEqual(['5']);
  });

  it('moves widths and frozen columns along', () => {
    const { edit, sheet } = open({ C1: 'x' }, { widths: { A: 50, C: 160 }, frozenColumns: 2 });
    edit((draft) => void insertLines(draft, 'col', 1, 2, 0));
    expect(sheet.write().widths).toEqual({ A: 50, B: 50, C: 50, E: 160 });
    expect(sheet.shape.frozenColumns).toBe(4);
    edit((draft) => removeLines(draft, 'col', 0, 3));
    expect(sheet.write().widths).toEqual({ B: 160 });
    expect(sheet.shape.frozenColumns).toBe(1);
    sheet.undo();
    sheet.undo();
    expect(sheet.write().widths).toEqual({ A: 50, C: 160 });
  });

  it('refuses to push cells off the largest sheet', () => {
    const { edit } = open({ A100000: 'last' });
    expect(edit((draft) => void insertLines(draft, 'row', 0, 1, 0))).toBe(false);
  });
});

describe('moving and pasting', () => {
  it('lets formulas follow cells that were cut', () => {
    const { edit, text, shown, sheet } = open({ A1: '1', A2: '2', B1: '=SUM(A1:A2)', C1: '=B1+A1' });
    edit((draft) => moveCells(draft, area('A1:B2'), { row: 1, col: 0 }));
    expect(text('A1', 'A2', 'A3', 'B2', 'C1')).toEqual(['', '1', '2', '=SUM(A2:A3)', '=B2+A2']);
    expect(shown('C1')).toEqual(['4']);
    sheet.undo();
    expect(text('A1', 'B1', 'C1')).toEqual(['1', '=SUM(A1:A2)', '=B1+A1']);
  });

  it('shifts copied formulas and repeats a block', () => {
    const { edit, text } = open({ A1: '1', A2: '2', A3: '3' });
    const block = { rows: [[{ v: '=A1*$A$1', bold: true }]], from: { row: 0, col: 1 } };
    const range = landing(block, area('B1:B3'));
    edit((draft) => pasteCells(draft, block, range));
    expect(text('B1', 'B2', 'B3')).toEqual(['=A1*$A$1', '=A2*$A$1', '=A3*$A$1']);
    const pair = { rows: [[{ v: 'x' }, { v: 'y' }]] };
    expect(landing(pair, area('D1:D3'))).toEqual(area('D1:E3'));
    expect(landing(pair, area('D1:F1'))).toEqual(area('D1:E1'));
  });

  it('gives pasted text the look of the cells it lands in', () => {
    const { edit, stored } = open({ A1: { v: 'old', fill: 2 }, B1: 'gone' });
    edit((draft) => pasteCells(draft, { rows: [[{ v: 'new' }, {}]] }, area('A1:B1')));
    expect(stored()).toEqual({ A1: { v: 'new', fill: 2 } });
  });

  it('fills a formula down', () => {
    const { edit, text, shown } = open({ A1: '1', A2: '2', A3: '3', B1: '=A1*10', C1: '1', C2: '2' });
    edit((draft) => fillCells(draft, area('B1'), area('B1:B3'), 'auto'));
    edit((draft) => fillCells(draft, area('C1:C2'), area('C1:C4'), 'auto'));
    expect(text('B3', 'C4')).toEqual(['=A3*10', '4']);
    expect(shown('B3')).toEqual(['30']);
  });
});

describe('sorting', () => {
  it('sorts numbers, texts and blanks, and formulas keep to their row', () => {
    const cells = { A1: 'Chapter 10', B1: '3', C1: '=B1*2', A2: 'Chapter 9', B2: '1', C2: '=B2*2', B3: '2', C3: '=B3*2', A4: 'chapter 1', B4: '4', C4: '=B4*2' };
    const { edit, text, shown, sheet } = open(cells);
    edit((draft) => sortRows(draft, area('A1:C4'), 0, false));
    expect(text('A1', 'A2', 'A3', 'A4')).toEqual(['chapter 1', 'Chapter 9', 'Chapter 10', '']);
    expect(shown('C1', 'C2', 'C3', 'C4')).toEqual(['8', '2', '6', '4']);
    expect(text('C1')).toEqual(['=B1*2']);
    edit((draft) => sortRows(draft, area('A1:C4'), 1, true));
    expect(text('B1', 'B2', 'B3', 'B4')).toEqual(['4', '3', '2', '1']);
    edit((draft) => sortRows(draft, area('A1:C4'), 0, true));
    expect(text('A1', 'A4')).toEqual(['Chapter 10', '']);
    sheet.undo();
    sheet.undo();
    sheet.undo();
    expect(text('A1', 'B3', 'C3')).toEqual(['Chapter 10', '2', '=B3*2']);
  });
});

describe('undo', () => {
  it('goes back and forth step by step', () => {
    const { sheet, type, edit, shown } = open({ A1: '1', B1: '=A1' });
    type('A1', '2');
    type('A1', '3');
    edit((draft) => clearText(draft, area('A1:B1')));
    expect(shown('A1', 'B1')).toEqual(['', '']);
    sheet.undo();
    expect(shown('A1', 'B1')).toEqual(['3', '3']);
    sheet.undo();
    expect(shown('B1')).toEqual(['2']);
    sheet.redo();
    expect(shown('B1')).toEqual(['3']);
    type('A1', '9');
    expect(sheet.redo()).toBeNull();
    sheet.undo();
    sheet.undo();
    sheet.undo();
    expect(shown('B1')).toEqual(['1']);
    expect(sheet.undo()).toBeNull();
  });

  it('has no step for an edit that changes nothing', () => {
    const { type, sheet } = open({ A1: 'x' });
    expect(type('A1', 'x')).toBe(false);
    expect(sheet.undo()).toBeNull();
  });
});
