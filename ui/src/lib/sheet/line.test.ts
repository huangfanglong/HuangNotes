import { describe, expect, it } from 'vitest';
import type { Cell } from './content';
import { COLUMN, HEAD, PAD, ROW, boxOf, columnAt, edgesOf, pinned } from './geometry';
import { drawLine, fitWidth } from './line';
import { Sheet } from './sheet';

/** Every character is 10 wide. */
const measure = (text: string) => text.length * 10;
const edges = edgesOf(26, new Map([[1, 60]]));

function line(cells: Record<string, Cell>, from = 0, to = 5) {
  const cols = Array.from({ length: to - from + 1 }, (_, i) => from + i);
  return drawLine(new Sheet({ cells }, 0), 0, cols, 0, { edges, measure });
}
const looks = (cells: Record<string, Cell>, from?: number) => line(cells, from).cells.map((cell) => cell.look);

describe('one row', () => {
  it('aligns by value and shows the chosen look', () => {
    const cells = { A1: { v: '5' }, B1: { v: 'x' }, C1: { v: '=1/0' }, D1: { v: '5', align: 'left', bold: true, fill: 3 }, E1: { v: 'true' } } as const;
    expect(looks(cells)).toEqual(['right', '', 'center error', 'bold fill-3', 'center', '']);
  });

  it('runs long text over empty cells and hides the lines between', () => {
    // 20 characters need 214 pixels: 104 in A, 60 in B and 50 in C.
    const { cells } = line({ A1: { v: 'x'.repeat(20) } });
    expect(cells[0]!.over).toBe(200 + 2 * PAD - COLUMN);
    expect(cells.map((cell) => cell.look)).toEqual(['runs open', 'open', '', '', '', '']);
  });

  it('stops at a cell that holds something or has a colour', () => {
    expect(line({ A1: { v: 'x'.repeat(40) }, C1: { v: 'y' } }).cells[0]).toMatchObject({ over: 60, look: 'runs open' });
    expect(line({ A1: { v: 'x'.repeat(40) }, B1: { fill: 1 } }).cells[0]!.over).toBe(0);
    expect(line({ A1: { v: 'x'.repeat(40), align: 'right' } }).cells[0]!.over).toBe(0);
  });

  it('draws text that begins before the first column in view', () => {
    const cells = { A1: { v: 'x'.repeat(40), bold: true } };
    expect(line(cells, 2).tail).toEqual({ col: 0, text: 'x'.repeat(40), look: 'bold', width: 400 + 2 * PAD });
    expect(looks(cells, 2)).toEqual(['open', 'open', '', '']);
    expect(line({ A1: { v: 'short' } }, 2).tail).toBeNull();
    expect(line({ A1: { v: 'x'.repeat(40) }, B1: { v: '1' } }, 2).tail).toBeNull();
  });

  it('shows signs in place of a number that doesn’t fit', () => {
    expect(line({ B1: { v: '1234567' } }).cells[1]!.text).toBe('####');
    expect(line({ B1: { v: '1234' } }).cells[1]!.text).toBe('1234');
    expect(line({ B1: { v: '=2/3' } }).cells[1]!.text).toBe('0.67');
    expect(line({ B1: { v: '=2/3', decimals: 5 } }).cells[1]!.text).toBe('####');
  });

  it('fits a column to its text', () => {
    const sheet = new Sheet({ cells: { A1: { v: 'abc' }, A9: { v: 'abcdef' }, B1: { v: 'x'.repeat(100) } } }, 0);
    expect(fitWidth(sheet, 0, measure, 480)).toBe(60 + 2 * PAD + 2);
    expect(fitWidth(sheet, 1, measure, 480)).toBe(480);
    expect(fitWidth(sheet, 2, measure, 480)).toBe(COLUMN);
  });
});

describe('places', () => {
  it('finds the column at a point', () => {
    expect([0, 103, 104, 163, 164, 99_999].map((x) => columnAt(edges, x))).toEqual([0, 0, 1, 1, 2, 25]);
  });

  it('outlines the part of a range in a pane and leaves out the side that goes on', () => {
    const range = { top: 0, left: 0, bottom: 4, right: 1 };
    const body = { top: 2, left: 0, bottom: 99, right: 25 };
    expect(boxOf(range, body, edges, 40)).toEqual({ left: 40, top: HEAD + 2 * ROW - 1, width: 164, height: 3 * ROW + 1, open: 'top' });
    expect(boxOf({ ...range, bottom: 1 }, body, edges, 40)).toBeNull();
  });

  it('freezes no more than leaves room to scroll', () => {
    expect(pinned(3, 1000, (count) => count * 26)).toBe(3);
    expect(pinned(100, 260, (count) => count * 26)).toBe(7);
  });
});
