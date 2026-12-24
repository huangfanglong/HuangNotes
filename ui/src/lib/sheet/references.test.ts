import { describe, expect, it } from 'vitest';
import { parseCell } from './address';
import { afterInsert, afterMove, afterRemove, shifted } from './references';

describe('copying a formula', () => {
  it.each([
    ['=A1+$A1+A$1+$A$1', 2, 1, '=B3+$A3+B$1+$A$1'],
    ['=sum( a1:B2 ; 3 )', 1, 0, '=sum( A2:B3 ; 3 )'],
    ['=SUM(A:B)*2', 5, 1, '=SUM(B:C)*2'],
    ['=SUM(1:$3)', 1, 1, '=SUM(2:$3)'],
    ['=A1', -1, 0, '=#REF!'],
    ['=B2&"A1 stays"', 1, 1, '=C3&"A1 stays"'],
    ['=LOG10(A1)', 1, 0, '=LOG10(A2)'],
    ['no formula A1', 1, 1, 'no formula A1'],
    ['="open A1', 1, 1, '="open A1'],
  ])('%s by %i, %i', (text, rows, cols, expected) => expect(shifted(text, rows, cols)).toBe(expected));
});

describe('inserting lines', () => {
  it.each([
    ['=A5', 'row', 2, 2, '=A7'],
    ['=A2', 'row', 2, 2, '=A2'],
    ['=$A$5', 'row', 0, 1, '=$A$6'],
    ['=SUM(A1:A5)', 'row', 3, 1, '=SUM(A1:A6)'],
    // Below its last row a range doesn't grow.
    ['=SUM(A1:A5)', 'row', 5, 1, '=SUM(A1:A5)'],
    ['=SUM(A5:A1)', 'row', 0, 1, '=SUM(A6:A2)'],
    ['=SUM(A:C)', 'row', 0, 1, '=SUM(A:C)'],
    ['=SUM(A:C)', 'col', 1, 1, '=SUM(A:D)'],
    ['=SUM(2:3)', 'row', 0, 1, '=SUM(3:4)'],
    ['=A100000', 'row', 0, 1, '=#REF!'],
  ] as const)('%s, %s %i', (text, axis, at, count, expected) => expect(afterInsert(text, axis, at, count)).toBe(expected));
});

describe('removing lines', () => {
  it.each([
    ['=A5', 'row', 1, 2, '=A3'],
    ['=A2', 'row', 1, 2, '=#REF!'],
    ['=A1+B9', 'row', 0, 1, '=#REF!+B8'],
    ['=SUM(A1:A5)', 'row', 1, 2, '=SUM(A1:A3)'],
    ['=SUM(A2:A5)', 'row', 0, 3, '=SUM(A1:A2)'],
    ['=SUM(A2:A5)', 'row', 3, 9, '=SUM(A2:A3)'],
    ['=SUM(A2:A3)', 'row', 1, 2, '=SUM(#REF!)'],
    ['=SUM(A:C)', 'col', 1, 1, '=SUM(A:B)'],
    ['=SUM(B:B)', 'col', 1, 1, '=SUM(#REF!)'],
    ['=SUM(D5:B2)', 'col', 1, 1, '=SUM(C5:B2)'],
  ] as const)('%s, %s %i', (text, axis, at, count, expected) => expect(afterRemove(text, axis, at, count)).toBe(expected));
});

it('follows cells that were moved', () => {
  const block = { ...rangeOf('B2'), bottom: 3, right: 2 };
  expect(afterMove('=B2+$C$4+A1+SUM(B2:C3)+SUM(A1:C3)', block, 10, 1)).toBe('=C12+$D$14+A1+SUM(C12:D13)+SUM(A1:C3)');
});

function rangeOf(name: string) {
  const { row, col } = parseCell(name)!;
  return { top: row, left: col, bottom: row, right: col };
}
