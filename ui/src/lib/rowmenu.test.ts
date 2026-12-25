import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Note, Row } from './types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), call: core.call }));
// The pictures are files that only Vite can find.
vi.mock('./icons', () => ({ noteIcon: () => null }));

import { addMenu, insideMenu, rowMenu } from './rowmenu';
import { library } from './state/library.svelte';
import type { MenuEntry, MenuItem } from './ui/menu.svelte';

const row = (id: string, more: Partial<Row> = {}) =>
  ({ id, parent: 'root', title: id, kind: 'text', hasChildren: false, places: 1, protected: false, locked: false, icon: null, color: null, status: null, outside: false, words: 0, ...more }) as Row;
const labels = (entries: MenuEntry[]) => entries.map((entry) => (entry === 'line' ? '-' : 'heading' in entry ? `[${entry.heading}]` : entry.label));
const KINDS = ['Note', 'Spreadsheet', 'Mind map', 'Sketch', 'Relation map'];

beforeEach(() => {
  library.top = null;
  library.children = new Map([['root', [row('Recipes'), row('Novel', { kind: 'book' })]], ['Novel', [row('Chapter', { parent: 'Novel' })]]]);
  core.call.mockReset();
  core.call.mockResolvedValue('new');
});

describe('the menus of the tree', () => {
  it('offer every kind of note where nothing is', () => {
    expect(labels(addMenu())).toEqual(['[New]', ...KINDS, 'Book', '-', 'Import']);
    library.top = { id: 'Recipes', title: 'Recipes', kind: 'text', places: [[]] } as unknown as Note;
    expect(labels(addMenu())[0]).toBe('[New in “Recipes”]');
  });

  it('offer no book inside a book', () => {
    expect(labels(insideMenu(row('Recipes'), 'root/Recipes'))).toEqual([...KINDS, 'Book']);
    expect(labels(insideMenu(row('Novel', { kind: 'book' }), 'root/Novel'))).toEqual(KINDS);
    expect(labels(insideMenu(row('Chapter', { parent: 'Novel' }), 'root/Novel/Chapter'))).toEqual(KINDS);
  });

  it('put a new note inside the one that was asked', async () => {
    await (insideMenu(row('Recipes'), 'root/Recipes')[1] as MenuItem).run!();
    expect(core.call).toHaveBeenCalledWith('note.create', { note: { parent: 'Recipes', kind: 'sheet', title: 'Untitled sheet', place: 'last', meta: {} } });
  });

  it('begin with what can be added', () => {
    expect(labels(rowMenu(row('Recipes'), 'root/Recipes', () => {})).slice(0, 3)).toEqual(['New inside', 'New below', '-']);
  });
});
