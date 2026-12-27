import type { Editor } from '@tiptap/core';
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Changes, DocNode, Meta, Note } from '../lib/types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../lib/api', async (original) => ({ ...(await original<typeof import('../lib/api')>()), call: core.call }));

import { standIns } from '../lib/sketch/testing';
import { library } from '../lib/state/library.svelte';
import { sessions, type NoteSession } from '../lib/state/session.svelte';
import { Pane } from '../lib/state/workspace.svelte';
import NoteView from './NoteView.svelte';

const doc = (...lines: string[]): DocNode => ({
  type: 'doc',
  content: lines.map((text) => ({ type: 'paragraph', ...(text && { content: [{ type: 'text', text }] }) })),
});
const textOf = (content: DocNode) => (content.content ?? []).map((p) => (p.content ?? []).map((t) => t.text).join('')).join('\n');
const pause = (ms = 0) => new Promise((done) => setTimeout(done, ms));

/** What the core holds. The page only ever sees copies of it. */
let note: Note;
let session: NoteSession;
let pane: Pane;
let page: Record<string, unknown>;
/** How long the core takes for an answer, in milliseconds. */
let delay = 0;

/** Tells the interface what changed, as the core does after every change. */
const tell = (more: Partial<Changes>) =>
  void library.apply({ type: 'changes', notes: [], content: {}, parents: [], settings: [], everything: false, synced: false, ...more });

interface Args {
  parents: string[];
  title: string;
  changes: Meta;
  content: DocNode;
}
const answers: Record<string, (args: Args) => unknown> = {
  'note.get': () => structuredClone(note),
  'tree.open': ({ parents }) => Object.fromEntries(parents.map((id) => [id, []])),
  'note.rename': ({ title }) => {
    note = { ...note, title };
    tell({ notes: [note.id] });
  },
  'note.meta': ({ changes }) => {
    note = { ...note, meta: { ...note.meta, ...changes } };
    tell({ notes: [note.id] });
  },
  'note.save': ({ content }) => {
    note = { ...note, content: structuredClone(content), hash: `${note.hash}+` };
    tell({ content: { [note.id]: note.hash! } });
    return { hash: note.hash, words: 0, chars: 0, editedAt: 1, merged: null, conflict: false };
  },
};

beforeAll(() => {
  core.call.mockImplementation(async (command: string, args: Args) => {
    await pause(delay);
    return answers[command]?.(args) ?? null;
  });
  sessions.start();
});

/** Opens the page of a note and returns its editor, which has to stay the same one. */
async function open(title: string, content: DocNode, more: Partial<Note> = {}): Promise<Editor> {
  note = {
    id: 'n', kind: 'text', title, meta: {}, content, hash: 'h', places: [[]], createdAt: 1, editedAt: 1,
    words: 0, chars: 0, protected: false, locked: false, trashed: false, ...more,
  };
  session = sessions.use(note.id);
  await vi.waitUntil(() => session.note);
  pane = new Pane();
  page = mount(NoteView, { target: document.body, props: { session, pane, active: true } });
  flushSync();
  return pane.editor!;
}

const field = () => document.querySelector<HTMLTextAreaElement>('textarea.title')!;
const text = () => document.querySelector<HTMLElement>('.ProseMirror')!;
/** The caret comes to the text a moment after it was sent there. */
const inText = () => vi.waitUntil(() => document.activeElement === text(), { interval: 1 });

/** Keys go to whatever has the focus. If nothing has it, they are lost. */
async function type(words: string): Promise<void> {
  for (const letter of words) {
    const { editor } = pane;
    if (editor?.view.dom === document.activeElement) editor!.view.dispatch(editor!.state.tr.insertText(letter));
    await pause(2);
  }
}

beforeEach(() => {
  delay = 0;
  document.body.replaceChildren();
});
afterEach(async () => {
  await unmount(page);
  await sessions.release(session);
});

describe('what is typed stays', () => {
  it('right after the title of a new note', async () => {
    const editor = await open('', doc(''));
    // The title is saved, and the note read again, while the text is being typed.
    delay = 60;
    field().focus();
    field().value = 'A new title';
    field().dispatchEvent(new Event('input', { bubbles: true }));
    field().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await inText();
    await type('The first words');
    await vi.waitUntil(() => session.note!.title === 'A new title');
    await type(' are written at once.');

    expect(text().textContent).toBe('The first words are written at once.');
    expect(pane.editor).toBe(editor);
    await session.flush();
    expect(textOf(note.content!)).toBe('The first words are written at once.');
  });

  it('when a property of the note changes', async () => {
    const editor = await open('Harbour', doc('One line.'));
    editor.commands.focus('end');
    await inText();
    await type(' Typed before.');
    await session.set({ icon: 'house' });
    await type(' And after.');
    expect(text().textContent).toBe('One line. Typed before. And after.');
    await session.flush();
    expect(textOf(note.content!)).toBe('One line. Typed before. And after.');
    expect(note.meta.icon).toBe('house');

    // Everything can still be undone.
    expect(pane.editor).toBe(editor);
    while (editor.can().undo()) editor.commands.undo();
    expect(text().textContent).toBe('One line.');
  });

  it('when another device writes into the note', async () => {
    const editor = await open('Harbour', doc('One line.'));
    editor.commands.focus('end');
    await inText();

    note = { ...note, content: doc('One line.', 'From another device.'), hash: 'other' };
    tell({ content: { n: 'other' }, synced: true });
    await vi.waitUntil(() => text().textContent!.includes('From another device.'));
    await type(' Typed here.');
    await session.flush();
    expect(textOf(note.content!)).toBe('One line. Typed here.\nFrom another device.');
    expect(pane.editor).toBe(editor);
  });
});

describe('misspelled words', () => {
  beforeAll(standIns);
  const inBook = (spelling: boolean): Note['places'] => [
    [{ id: 'b', title: 'Book', kind: 'book', hasChildren: true, icon: null, color: null, outside: false, look: { spelling } }],
  ];
  /** Whether the fields for texts have them marked. */
  const marks = () => [...document.querySelectorAll('textarea:not(.title)')].map((one) => one.getAttribute('spellcheck'));

  it.each([
    ['sheet', 2],
    ['mindmap', 1],
    ['map', 1],
  ] as const)('are marked in a %s as its book wants it', async (kind, fields) => {
    const content = kind === 'map' ? { type: 'map', texts: [{ id: 't', text: 'Words', x: 0, y: 0 }] } : { type: kind };
    await open('A note', content as unknown as DocNode, { kind, places: inBook(false) });
    if (kind === 'map') {
      const words = await vi.waitUntil(() => document.querySelector('[data-item="t"]'));
      words.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    }
    await vi.waitUntil(() => marks().length === fields);
    expect(marks()).toEqual(Array(fields).fill('false'));
    note = { ...note, places: inBook(true) };
    await session.load();
    flushSync();
    expect(marks()).toEqual(Array(fields).fill('true'));
  });
});
