import { describe, expect, it } from 'vitest';
import { matchesIn } from './find';

const find = (text: string, needle: string, options = {}) =>
  matchesIn(text, { text: needle, case: false, word: false, ...options }).length;

// Same cases as in crates/doc/src/find.rs.
describe('matchesIn', () => {
  it('ignores case unless asked', () => {
    expect(find('Ann met Joanne and ann again.', 'ann')).toBe(3);
    expect(find('Ann met Joanne and ann again.', 'ann', { case: true })).toBe(2);
  });
  it('finds whole words', () => {
    expect(find('Ann met Joanne and ann again.', 'ann', { word: true })).toBe(2);
    expect(find('小龙女看着龙', '龙', { word: true })).toBe(2);
  });
  it('finds nothing for nothing', () => {
    expect(find('text', '')).toBe(0);
  });
});
