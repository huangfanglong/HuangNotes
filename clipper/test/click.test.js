import { expect, it } from 'vitest';
import { fromClick } from '../src/lib/click.js';

const tab = { title: 'Salt', url: 'https://example.org/salt.pdf' };

it('saves what the browser tells where a page is closed', () => {
  expect(fromClick({ menuItemId: 'selection', selectionText: 'a < b\n\n c & d ' }, tab)).toEqual({
    title: 'Salt', url: tab.url, html: '<p>a &#60; b</p><p>c &#38; d </p>', pictures: [],
  });
  expect(fromClick({ menuItemId: 'image', srcUrl: 'https://example.org/"a".png' }, tab)).toMatchObject({
    html: '<img src="https://example.org/&#34;a&#34;.png">', pictures: [{ url: 'https://example.org/"a".png' }],
  });
  expect(fromClick({ menuItemId: 'link', linkUrl: 'https://example.org/map', linkText: 'The map' }, tab)).toMatchObject({
    title: 'The map', url: 'https://example.org/map', html: '<p><a href="https://example.org/map">The map</a></p>',
  });
  expect(fromClick({ menuItemId: 'page' }, tab).html).toBe('<p><a href="https://example.org/salt.pdf">Salt</a></p>');
});

it('keeps addresses of this computer to itself', () => {
  expect(fromClick({ menuItemId: 'page' }, { title: 'Draft', url: 'file:///C:/Users/mai/draft.pdf' })).toEqual({ title: 'Draft', url: '', html: '', pictures: [] });
});
