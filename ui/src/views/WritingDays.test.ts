import { describe, expect, it } from 'vitest';
import { bars, ceiling } from './WritingDays.svelte';

describe('bars', () => {
  it('fills the days without writing and adds up devices and books', () => {
    const day = (d: string, added: number, removed = 0) => ({ day: d, book: 'b', added, removed });
    const got = bars([day('2026-12-31', 500, 100), day('2026-12-31', 50), day('2027-01-02', 10, 90)], '2026-12-31', 3);
    expect(got.map((b) => [b.day, b.net])).toEqual([
      ['2026-12-31', 450],
      ['2027-01-01', 0],
      ['2027-01-02', 0],
    ]);
  });
});

describe('ceiling', () => {
  it.each([
    [0, 100],
    [87, 100],
    [100, 100],
    [1204, 1500],
    [2300, 2500],
  ])('%i', (value, top) => expect(ceiling(value)).toBe(top));
});
