import { describe, expect, it } from 'vitest';
import { best, choose, parseSrcset } from '../src/page/choose.js';

describe('parseSrcset', () => {
  it('reads widths and densities', () => {
    expect(parseSrcset('a.jpg 400w, b.jpg 800w')).toEqual([{ url: 'a.jpg', width: 400 }, { url: 'b.jpg', width: 800 }]);
    expect(parseSrcset('a.jpg, b.jpg 1.5x,c.jpg 2x')).toEqual([{ url: 'a.jpg' }, { url: 'b.jpg', density: 1.5 }, { url: 'c.jpg', density: 2 }]);
  });
  it('keeps commas that belong to an address', () => {
    expect(parseSrcset('https://cdn.example.net/w_400,h_300/a.jpg 400w,\n  https://cdn.example.net/w_800,h_600/a.jpg 800w')).toEqual([
      { url: 'https://cdn.example.net/w_400,h_300/a.jpg', width: 400 },
      { url: 'https://cdn.example.net/w_800,h_600/a.jpg', width: 800 },
    ]);
    expect(parseSrcset('data:image/gif;base64,AAAA 1w')).toEqual([{ url: 'data:image/gif;base64,AAAA', width: 1 }]);
  });
  it('makes nothing of nothing', () => {
    expect(parseSrcset(null)).toEqual([]);
    expect(parseSrcset(' , ')).toEqual([]);
  });
});

describe('best', () => {
  const widths = (/** @type {number[]} */ ...all) => all.map((width) => ({ url: String(width), width }));
  it.each([
    [[300, 768, 1024, 1536, 2048], '1536'],
    [[400, 1200, 1920, 3840], '1920'],
    [[320, 640], '640'],
    [[4000, 2400, 3000], '2400'],
  ])('takes about 1600 pixels out of %j', (all, url) => {
    expect(best(widths(...all))?.url).toBe(url);
  });
  it('works out densities from the width on the page', () => {
    const set = [{ url: '1x' }, { url: '2x', density: 2 }, { url: '3x', density: 3 }];
    expect(best(set)?.url).toBe('2x');
    expect(best(set, 300)?.url).toBe('3x');
    expect(best(set, 1200)?.url).toBe('1x');
    expect(best([])).toBeNull();
  });
});

describe('choose', () => {
  const source = (/** @type {string} */ url, type = '', crop = false, width = 1600) => ({ type, crop, set: [{ url, width }] });
  it('prefers what the <img> has when it is as large', () => {
    expect(choose([{ url: 'a.jpg', width: 1600 }], [source('a.webp', 'image/webp')])).toBe('a.jpg');
    expect(choose([{ url: 'a.jpg', width: 800 }], [source('a.webp', 'image/webp')])).toBe('a.webp');
  });
  it('takes the cut that is on the page', () => {
    expect(choose([{ url: 'phone.jpg' }], [source('wide.jpg', '', true, 1200), source('tall.jpg', '', true, 1600)])).toBe('wide.jpg');
  });
  it('takes rare formats only if there is no other', () => {
    expect(choose([{ url: 'a.jpg', width: 400 }], [source('a.avif', 'image/avif')])).toBe('a.jpg');
    expect(choose([], [source('a.avif', 'image/avif')])).toBe('a.avif');
    expect(choose([], [])).toBeNull();
  });
});
