import { describe, expect, it } from 'vitest';
import { balance, isWide, wrap } from './wrap';

/** Ten for a letter, twenty for a Han character, nothing for an accent. */
const width = (text: string) => [...text].reduce((sum, c) => sum + (isWide(c) ? 20 : /\p{M}/u.test(c) ? 0 : 10), 0);

describe('wrap', () => {
  it('breaks at spaces and drops the space at the break', () => {
    expect(wrap('the rain fell on the harbour', 140, width)).toEqual(['the rain fell', 'on the harbour']);
  });

  it('keeps the lines the writer made', () => {
    expect(wrap('one\n\ntwo', 100, width)).toEqual(['one', '', 'two']);
  });

  it('breaks between Han characters but not before a comma or after a bracket', () => {
    expect(wrap('天亮了，雨停了。', 60, width)).toEqual(['天亮', '了，雨', '停了。']);
    expect(wrap('他说「再见」', 60, width)).toEqual(['他说', '「再', '见」']);
  });

  it('breaks between Latin words and Han characters', () => {
    expect(wrap('第3章 The end', 60, width)).toEqual(['第3章', 'The', 'end']);
  });

  it('breaks after a hyphen inside a word, not before a number', () => {
    expect(wrap('half-built', 60, width)).toEqual(['half-', 'built']);
    expect(wrap('at -5 now', 60, width)).toEqual(['at -5', 'now']);
  });

  it('cuts a word that is too long and keeps accents on their letters', () => {
    expect(wrap('abcdefgh', 30, width)).toEqual(['abc', 'def', 'gh']);
    const decomposed = 'nghiêng'.normalize('NFD');
    expect(wrap(decomposed, 50, width).map((l) => l.normalize('NFC'))).toEqual(['nghiê', 'ng']);
  });

  it('does not break at a no-break space', () => {
    expect(wrap('page\u00A012 is', 70, width)).toEqual(['page\u00A012', 'is']);
  });

  it('loses nothing', () => {
    const text = 'Mai Trần, người lái tàu – 船长 who-never-sleeps';
    expect(wrap(text, 70, width).join('').replace(/\s/g, '')).toBe(text.replace(/\s/g, ''));
  });
});

describe('balance', () => {
  it('evens out the lines without adding one', () => {
    expect(wrap('she never went back to it', 220, width)).toEqual(['she never went back to', 'it']);
    expect(balance('she never went back to it', 220, width)).toEqual(['she never went', 'back to it']);
  });

  it('never cuts a word to do so', () => {
    expect(balance('a incomprehensibilities b', 220, width)).toEqual(['a', 'incomprehensibilities', 'b']);
    expect(balance('on incomprehensibility', 220, width)).toEqual(['on incomprehensibility']);
  });
});
