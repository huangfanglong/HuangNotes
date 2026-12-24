import { describe, expect, it } from 'vitest';
import { absolute, anchorOn, fileName, linkTarget } from '../src/page/address.js';

const page = 'https://example.org/blog/salt.html?p=1';

describe('absolute', () => {
  it.each([
    ['road.html', 'https://example.org/blog/road.html'],
    ['../map.png', 'https://example.org/map.png'],
    ['/map.png', 'https://example.org/map.png'],
    ['//cdn.example.net/a.png', 'https://cdn.example.net/a.png'],
    ['?p=2', 'https://example.org/blog/salt.html?p=2'],
    [' \n http://example.net/a b.png ', 'http://example.net/a%20b.png'],
    ['https://vi.example.org/wiki/Muối', 'https://vi.example.org/wiki/Mu%E1%BB%91i'],
  ])('completes %j', (address, whole) => {
    expect(absolute(address, page)).toBe(whole);
  });

  it.each(['', '   ', null, undefined, 'javascript:go()', ' java\nscript:go()', 'file:///C:/a.png', 'data:image/gif;base64,AA', 'http://', 'mailto:mai@example.org'])(
    'refuses %j',
    (address) => {
      expect(absolute(address, page)).toBeNull();
    },
  );
});

it('lets links lead to mail, but not to nothing', () => {
  expect(linkTarget('mailto:mai@example.org', page)).toBe('mailto:mai@example.org');
  expect(linkTarget('#notes', page)).toBe('https://example.org/blog/salt.html?p=1#notes');
  expect(linkTarget('#', page)).toBeNull();
  expect(linkTarget('javascript:void(0)', page)).toBeNull();
});

it('knows links to the page itself', () => {
  expect(anchorOn(`${page}#fn1`, `${page}#top`)).toBe('fn1');
  expect(anchorOn('https://example.org/blog/salt.html#fn1', page)).toBeNull();
  expect(anchorOn(`${page}#`, page)).toBeNull();
  expect(anchorOn(page, page)).toBeNull();
});

it('names files', () => {
  expect(fileName('https://example.org/x/b%E1%BA%BFn%20c%E1%BA%A3ng.mp4?t=1')).toBe('bến cảng.mp4');
  expect(fileName('https://example.org/100%.mp4')).toBe('100%.mp4');
  expect(fileName('https://example.org')).toBe('');
});
