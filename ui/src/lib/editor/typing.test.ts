import { describe, expect, it } from 'vitest';
import { printed, printedAll, type Quotes } from './typing';

/** Types a text character by character. */
function type(text: string, quotes: Quotes = 'curly', dashes = true): string {
  let out = '';
  for (const c of text) {
    const better = printed(c, out, quotes, dashes);
    out = better ? out.slice(0, out.length - better.back) + better.text : out + c;
  }
  return out;
}

describe('printed', () => {
  it('curls quotes', () => {
    expect(type(`"Don't," she said, "it's 'fine'."`)).toBe('“Don’t,” she said, “it’s ‘fine’.”');
    expect(type('He said--"No"')).toBe('He said—“No”');
    expect(type('("quoted")')).toBe('(“quoted”)');
    expect(type('"But I--" She stopped.')).toBe('“But I—” She stopped.');
  });

  it('follows other customs', () => {
    expect(type('"Nein"', 'german')).toBe('„Nein“');
    expect(type('"再见"', 'cjk')).toBe('「再见」');
    expect(type('"Oui"', 'french')).toBe('«\u202fOui\u202f»');
    expect(type(`l'été`, 'french')).toBe('l’été');
    expect(type(`"don't"`, 'straight')).toBe(`"don't"`);
  });

  it('makes dashes and ellipses', () => {
    expect(type('wait--what...')).toBe('wait—what…');
    expect(type('wait--what...', 'curly', false)).toBe('wait--what...');
    expect(type('well....')).toBe('well….');
  });

  it('leaves hyphens for a scene break alone', () => {
    expect(type('---')).toBe('---');
  });
});

describe('printedAll', () => {
  it('treats a phrase like its characters', () => {
    expect(printedAll('"Couldn\'t you--" she said...', '', 'curly', true)).toEqual({ text: '“Couldn’t you—” she said…', back: 0 });
    expect(printedAll('- no', 'wait-', 'curly', true)).toEqual({ text: '— no', back: 1 });
    expect(printedAll('plain words', 'x', 'curly', true)).toBeNull();
  });
});
