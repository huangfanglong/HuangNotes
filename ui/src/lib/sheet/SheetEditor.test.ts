import { render } from 'svelte/server';
import { expect, it, vi } from 'vitest';

// The interface expects a window. Without one it draws the sheet once and that is all.
vi.hoisted(() => Object.assign(globalThis, { window: globalThis }));

import SheetEditor from './SheetEditor.svelte';

const content = {
  cells: { A1: { v: 'Chapter', bold: true }, B2: { v: '=1/0' }, C3: { v: '1200', format: 'number', fill: 2 }, C900: { v: 'far below' } },
  frozenRows: 1,
  frozenColumns: 1,
};
const draw = (props: object) => render(SheetEditor, { props: { content, version: 1, readonly: false, spelling: true, onedit: () => {}, ...props } }).body;

it('draws the grid with its roles', () => {
  const html = draw({});
  expect(html).toMatch(/role="grid"[^>]*aria-rowcount="900" aria-colcount="26"/);
  const active = /aria-activedescendant="([^"]+)"/.exec(html)![1];
  expect(html.split(`id="${active}"`)).toHaveLength(2);
  expect(html).toContain('1,200');
  expect(html).toContain('#DIV/0!');
  expect(html).not.toContain('far below');
  // Every row stands there once, frozen or not.
  const rows = [...html.matchAll(/role="row" aria-rowindex="(\d+)"/g)].map((m) => Number(m[1]));
  expect(new Set(rows).size).toBe(rows.length);
  expect(rows[0]).toBe(1);
});

it('has no tools in a sheet that is only for reading', () => {
  expect(draw({})).toContain('role="toolbar"');
  expect(draw({ readonly: true })).not.toContain('role="toolbar"');
});

it('opens an empty note', () => {
  expect(draw({ content: {} })).toContain('aria-rowcount="200"');
});
