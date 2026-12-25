import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Changes, Note, Row } from '../types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), call: core.call }));
// The pictures are files that only Vite can find.
vi.mock('../icons', () => ({ noteIcon: (note: { icon?: string | null }) => note.icon ?? null }));

import { library } from './library.svelte';
import { settings } from './settings.svelte';
import { where, workspace } from './workspace.svelte';

const crumb = (id: string, kind = 'text') => ({ id, title: id, kind, hasChildren: true, icon: null, color: null, outside: false });
const note = (id: string, more: Partial<Note> = {}) =>
  ({ id, title: `Note ${id}`, kind: 'text', meta: {}, places: [[]], locked: false, trashed: false, ...more }) as unknown as Note;
const row = (id: string, parent = 'root', more: Partial<Row> = {}) =>
  ({ id, parent, title: id, kind: 'text', hasChildren: false, places: 1, protected: false, locked: false, icon: null, ...more }) as Row;
const changes = (more: Partial<Changes>): Changes => ({
  type: 'changes', notes: [], content: {}, parents: [], settings: [], everything: false, synced: false, ...more,
});

let notes: Record<string, Note>;
let tree: Record<string, Row[]>;

beforeEach(() => {
  notes = Object.fromEntries('abcdef'.split('').map((id) => [id, note(id)]));
  tree = { root: 'abcdef'.split('').map((id) => row(id)) };
  core.call.mockImplementation(async (command: string, args: { id: string; parents: string[] }) => {
    if (command === 'note.get') {
      if (!notes[args.id]) throw new Error('missing');
      return notes[args.id];
    }
    if (command === 'tree.open') return Object.fromEntries(args.parents.map((id) => [id, tree[id] ?? []]));
    if (command === 'note.remove') return { trashed: true, inside: 0 };
    return null;
  });
  while (workspace.tabs.length > 1 || workspace.noteId) workspace.shut();
});

const shown = () => workspace.tabs.map((tab) => tab.noteId);

describe('tabs', () => {
  it('open a note here, in front or behind, as the keys of a browser do', () => {
    const click = (keys: object) => where({ ctrlKey: false, metaKey: false, shiftKey: false, button: 0, ...keys } as MouseEvent);
    expect([click({}), click({ ctrlKey: true }), click({ ctrlKey: true, shiftKey: true }), click({ button: 1 })]).toEqual(['here', 'behind', 'tab', 'behind']);

    workspace.open('a');
    expect(shown()).toEqual(['a']);
    // One after the other, in the order they were opened, and the page stays.
    workspace.open('b', { where: 'behind' });
    workspace.open('c', { where: 'behind' });
    expect(shown()).toEqual(['a', 'b', 'c']);
    expect(workspace.noteId).toBe('a');
    workspace.open('d', { where: 'tab' });
    expect(workspace.noteId).toBe('d');
  });

  it('build a page only when it is looked at', () => {
    workspace.open('a');
    workspace.open('b', { where: 'behind' });
    expect(workspace.tabs.map((tab) => tab.seen)).toEqual([true, false]);
    workspace.cycle(1);
    expect(workspace.tabs.map((tab) => tab.seen)).toEqual([true, true]);
    workspace.cycle(1);
    expect(workspace.noteId).toBe('a');
  });

  it('close, leaving an empty one at the end, and come back in turn', () => {
    workspace.open('a');
    workspace.open('b', { where: 'tab' });
    workspace.open('c', { where: 'tab' });
    workspace.go(workspace.tabs[1]!);
    workspace.shut();
    expect(workspace.noteId).toBe('c');
    workspace.shut();
    expect(workspace.noteId).toBe('a');
    workspace.shut();
    expect(shown()).toEqual([null]);
    workspace.reopen();
    expect(workspace.noteId).toBe('a');
    workspace.reopen();
    expect(workspace.noteId).toBe('c');
  });

  it('keep the way back to themselves', () => {
    workspace.open('a');
    workspace.open('b');
    workspace.open('c', { where: 'tab' });
    workspace.pane.step('back');
    expect(workspace.noteId).toBe('c');
    workspace.cycle(-1);
    workspace.pane.step('back');
    expect(workspace.noteId).toBe('a');
  });

  it('show settings beside the note, once', () => {
    workspace.open('a');
    workspace.visit({ name: 'settings' });
    workspace.visit({ name: 'settings', section: 'sync' });
    expect(workspace.tabs).toHaveLength(2);
    expect(workspace.pane.view).toEqual({ name: 'settings', section: 'sync' });
    expect(workspace.tabs[0]!.noteId).toBe('a');
  });

  it('move to another place', () => {
    workspace.open('a');
    workspace.open('b', { where: 'behind' });
    workspace.open('c', { where: 'behind' });
    workspace.move(workspace.tabs[0]!, 2);
    expect(shown()).toEqual(['b', 'c', 'a']);
    expect(workspace.noteId).toBe('a');
  });

  it('open again without the notes that are gone', async () => {
    notes.b!.trashed = true;
    delete notes.e;
    await workspace.restore(['a', 'b', 'c', 'e'], 2);
    expect(shown()).toEqual(['a', 'c']);
    expect(workspace.noteId).toBe('c');
    expect(workspace.tabs[0]!.pane.title).toBe('Note a');
  });

  it('follow the title of a note whose page was never built', async () => {
    workspace.open('a');
    workspace.open('b', { where: 'behind' });
    notes.b = note('b', { title: 'New name' });
    await library.apply(changes({ notes: ['b'] }));
    await vi.waitFor(() => expect(workspace.tabs[1]!.pane.title).toBe('New name'));
  });

  it('let go of a note in the trash', async () => {
    workspace.open('a');
    workspace.open('b');
    workspace.open('b', { where: 'behind' });
    await workspace.remove({ id: 'b', parent: 'root' });
    expect(shown()).toEqual(['a']);
    await workspace.remove({ id: 'a', parent: 'root' });
    expect(workspace.pane.view).toEqual({ name: 'recent' });
  });

  it('remember which line of the tree each page came from', () => {
    workspace.open('a', { key: 'root/x/a' });
    workspace.open('a', { key: 'root/y/a', where: 'tab' });
    expect(workspace.selected).toBe('root/y/a');
    workspace.cycle(1);
    expect(workspace.selected).toBe('root/x/a');
  });
});

describe('the narrowed tree', () => {
  it('holds what is inside one note, and opens for a note elsewhere', async () => {
    notes.a = note('a', { places: [[]] });
    notes.b = note('b', { places: [[crumb('a')]] } as Partial<Note>);
    tree.a = [row('b', 'a')];
    await library.narrow('a');
    expect([library.shelf, settings.all.shelf]).toEqual(['a', 'a']);
    workspace.open('b');
    await workspace.locate(notes.b);
    expect([library.shelf, workspace.selected]).toEqual(['a', 'a/b']);
    workspace.open('c');
    await workspace.locate(notes.c!);
    expect([library.shelf, workspace.selected]).toEqual(['root', 'root/c']);
  });

  it('opens again once its note is in the trash', async () => {
    await library.narrow('a');
    notes.a = note('a', { trashed: true });
    await library.apply(changes({ notes: ['a'] }));
    expect(library.shelf).toBe('root');
  });

  it('knows what is in a book, even above it', async () => {
    tree.root!.push(row('book', 'root', { kind: 'book', hasChildren: true }));
    tree.book = [row('d', 'book', { hasChildren: true })];
    await library.load(['root', 'book']);
    expect([library.inBook('root/book/d'), library.inBook('root/book'), library.inBook('root/a')]).toEqual([true, false, false]);
    notes.d = note('d', { places: [[crumb('book', 'book')]] } as Partial<Note>);
    await library.narrow('d');
    expect(library.inBook('d/e')).toBe(true);
    await library.narrow('root');
  });
});
