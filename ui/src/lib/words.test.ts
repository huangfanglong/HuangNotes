import { describe, expect, it } from 'vitest';
import { countWords } from './words';

// The same cases are in crates/doc/src/text.rs.
describe('countWords', () => {
  it.each([
    ['', 0],
    ['One two  three.', 3],
    ["Don’t stop, it's half-built", 4],
    ["rock 'n' roll", 3],
    ['wait—what', 2],
    ['a - b', 2],
    ['Chương một: Trời đã sáng', 5],
    ['e\u0301te\u0301', 1],
    ['黄芳龙写小说', 6],
    ['第3章 The end', 5],
    ['ひらがなとカタカナ', 9],
    ['3.14', 2],
  ])('%s', (text, words) => {
    expect(countWords(text).words).toBe(words);
  });

  it('counts characters without spaces', () => {
    expect(countWords('a b\nc').chars).toBe(3);
  });
});
