/**
 * Counts words the way the library does (crates/doc/src/text.rs). A Han,
 * Hiragana or Katakana character is a word; otherwise a word is a run of
 * letters and digits that apostrophes and hyphens inside it don't split.
 */
const CJK =
  '\\u3005-\\u3007\\u3021-\\u3029\\u3041-\\u3096\\u309D-\\u309F\\u30A1-\\u30FA\\u30FC-\\u30FF\\u31F0-\\u31FF\\u3400-\\u4DBF\\u4E00-\\u9FFF\\uF900-\\uFAFF\\uFF66-\\uFF9F\\u{20000}-\\u{3FFFF}';
const LETTER = `(?:(?![${CJK}])[\\p{Alphabetic}\\p{N}\\u0300-\\u036F\\u1AB0-\\u1AFF\\u1DC0-\\u1DFF])`;
const WORD = new RegExp(`[${CJK}]|${LETTER}+(?:['\\u2019\\-\\u2010\\u2011]${LETTER}+)*`, 'gu');

export interface Count {
  words: number;
  /** Characters other than white space. */
  chars: number;
}

export function countWords(text: string): Count {
  let words = 0;
  WORD.lastIndex = 0;
  while (WORD.test(text)) words++;
  let chars = 0;
  for (const c of text) if (!/\s/u.test(c)) chars++;
  return { words, chars };
}

const whole = new Intl.NumberFormat();

export function number(n: number): string {
  return whole.format(n);
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${whole.format(n)} ${n === 1 ? one : many}`;
}

/** The size of files, as short as it is still useful. */
export function bytes(n: number): string {
  if (n < 1e6) return `${Math.ceil(n / 1e3)} KB`;
  return n < 1e9 ? `${(n / 1e6).toFixed(1)} MB` : `${(n / 1e9).toFixed(2)} GB`;
}

/** Printed pages, at the 250 words publishers count to a page. */
export function pages(words: number): number {
  return Math.ceil(words / 250);
}
