import { expect, it } from 'vitest';
import { left } from './time';

it('counts the days that something stays', () => {
  const now = Date.UTC(2026, 11, 25, 12);
  const hours = (n: number) => left(now + n * 3_600_000, now);
  expect([15 * 24, 14 * 24 + 1, 24, 1].map(hours)).toEqual(['15 days left', '15 days left', '1 day left', '1 day left']);
  expect([0, -30].map(hours)).toEqual([null, null]);
});
