import { expect, it } from 'vitest';
import { sheetPreview, sheetToCsv } from './preview';

const content = {
  type: 'sheet',
  cells: {
    A1: { v: 'Chapter' },
    B1: { v: 'Words, so far' },
    A2: { v: 'One "first"' },
    B2: { v: '1,200' },
    B3: { v: '=B2*2', format: 'number', decimals: 1 },
    D3: { v: '2026-12-24' },
    K40: { v: 'beyond', fill: 1 },
  },
};

it('shows the top left part', () => {
  expect(sheetPreview(content, 3, 4)).toEqual([
    ['Chapter', 'Words, so far', '', ''],
    ['One "first"', '1,200', '', ''],
    ['', '2,400.0', '', '2026-12-24'],
  ]);
  expect(sheetPreview(content)).toHaveLength(20);
  expect(sheetPreview({})).toEqual([]);
});

it('writes CSV that other programs read', () => {
  const { K40: _, ...cells } = content.cells;
  expect(sheetToCsv({ cells })).toBe('Chapter,"Words, so far",,\r\n"One ""first""",1200,,\r\n,2400.0,,2026-12-24\r\n');
  expect(sheetToCsv({})).toBe('');
});
