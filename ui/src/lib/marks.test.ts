import { describe, expect, it } from 'vitest';
import { MARKS, nearestMark } from './marks';

const name = (color: number) => {
  const number = nearestMark(color >> 16, (color >> 8) & 255, color & 255);
  return number && MARKS[Number(number) - 1];
};

describe('the nearest marker', () => {
  it('knows the markers of Word', () => {
    expect([0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000].map(name)).toEqual(['Sand', 'Green', 'Blue', 'Blue', 'Rose', 'Rose']);
  });

  it('knows its own colours again', () => {
    expect([0xc9ddd0, 0xc8d9e6, 0xecd0d4, 0xead6bf].map(name)).toEqual([...MARKS]);
  });

  it('ignores the background of a page', () => {
    expect([0xffffff, 0x000000, 0x1f2023, 0xf5f5f5].map(name)).toEqual([null, null, null, null]);
  });
});
