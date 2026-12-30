import type { Editor } from '@tiptap/core';
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import type { Changes, DocNode, Note } from '../lib/types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../lib/api', async (original) => ({ ...(await original<typeof import('../lib/api')>()), call: core.call }));

import { CallError } from '../lib/api';
import { lockNotes } from '../lib/commands';
import { library } from '../lib/state/library.svelte';
import { sessions } from '../lib/state/session.svelte';
import { Tab, type Pane } from '../lib/state/workspace.svelte';
import PaneView from './Pane.svelte';

const doc = (text: string): DocNode => ({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text }] }] });
const textOf = (content: DocNode) => (content.content ?? []).map((p) => (p.content ?? []).map((t) => t.text).join('')).join('\n');

/** What the core holds. The panes only ever see copies of it. */
const notes = new Map<string, Note>();
const pages: Record<string, unknown>[] = [];

/** Until it is there again, nothing can be saved. */
let broken = false;
let locked = false;
function unlock(): void {
  locked = false;
  tell({ everything: true });
}

const answers: Record<string, (args: { id: string; parents: string[]; content: DocNode }) => unknown> = {
  'note.get': ({ id }) => {
    const note = structuredClone(notes.get(id)!);
    return note.protected && locked ? { ...note, title: '', locked, content: null } : note;
  },
  'protect.lock': () => {
    locked = true;
    tell({ everything: true });
  },
  'tree.open': ({ parents }) => Object.fromEntries(parents.map((id) => [id, []])),
  'book.outline': () => [],
  'note.save': ({ id, content }) => {
    if (broken) throw new CallError('io', 'The disk is full.');
    if (notes.get(id)!.protected && locked) throw new CallError('locked', 'Protected notes are locked.');
    const hash = `${notes.get(id)!.hash}+`;
    notes.set(id, { ...notes.get(id)!, content: structuredClone(content), hash });
    tell({ content: { [id]: hash } });
    return { hash, words: 0, chars: 0, editedAt: 1, merged: null, sent: null, conflict: false };
  },
};
const tell = (more: Partial<Changes>) =>
  void library.apply({ type: 'changes', notes: [], content: {}, parents: [], settings: [], everything: false, synced: false, ...more });

function add(id: string, text: string, more: Partial<Note> = {}): void {
  notes.set(id, {
    id, kind: 'text', title: id, meta: {}, content: doc(text), hash: id, places: [[]], createdAt: 1, editedAt: 1,
    words: 0, chars: 0, protected: false, locked: false, trashed: false, ...more,
  });
}

/** Opens a note in a pane of its own. */
async function open(id: string): Promise<Pane> {
  const tab = new Tab({ name: 'note', id });
  pages.push(mount(PaneView, { target: document.body, props: { tab, pane: tab.pane, index: 0, narrow: false } }));
  await vi.waitUntil(() => tab.pane.editor);
  return tab.pane;
}
const shown = (pane: Pane) => textOf(pane.editor!.getJSON() as DocNode);
const write = ({ editor }: { editor?: Editor }, words: string) =>
  editor!.view.dispatch(editor!.state.tr.insertText(words, editor!.state.doc.content.size - 1));

beforeAll(() => {
  HTMLElement.prototype.hidePopover ??= () => {};
  core.call.mockImplementation(async (command: string, args) => answers[command]?.(args) ?? null);
  sessions.start();
});
beforeEach(() => {
  notes.clear();
  [broken, locked] = [false, false];
});
afterEach(async () => {
  await Promise.all(pages.splice(0).map((page) => unmount(page)));
});

it('keeps what is not saved of a locked note when its last page goes', async () => {
  add('diary', 'Dear diary.', { protected: true });
  add('other', 'Something else.');
  const pane = await open('diary');
  broken = true;
  write(pane, ' Secret.');
  await vi.waitUntil(() => sessions.get('diary')!.failed);
  await lockNotes();
  await vi.waitUntil(() => document.body.textContent!.includes("What you wrote last isn't saved yet."));
  pane.go({ name: 'note', id: 'other' });
  await vi.waitUntil(() => pane.editor);
  // Closing the window would lose it.
  expect(window.dispatchEvent(new Event('beforeunload', { cancelable: true }))).toBe(false);
  broken = false;
  unlock();
  await vi.waitUntil(() => textOf(notes.get('diary')!.content!) === 'Dear diary. Secret.');
  // Once it is stored, nobody holds the note any more.
  await vi.waitUntil(() => !sessions.get('diary'));
  expect(shown(pane)).toBe('Something else.');
});

it('shows a note again with what is not saved of it', async () => {
  add('one', 'Text of one.');
  add('two', 'Text of two.');
  const pane = await open('one');
  broken = true;
  write(pane, ' More.');
  for (const id of ['two', 'one']) {
    pane.go({ name: 'note', id });
    flushSync();
    await vi.waitUntil(() => pane.editor);
  }
  expect(shown(pane)).toBe('Text of one. More.');
  // It is one and the same text. Two of them would each save theirs.
  write(pane, ' And more.');
  broken = false;
  await sessions.get('one')!.flush();
  expect(textOf(notes.get('one')!.content!)).toBe('Text of one. More. And more.');
});

it('lets nobody write into a note whose text is still underway', async () => {
  add('one', 'The whole chapter.');
  const whole = notes.get('one')!;
  notes.set('one', { ...whole, content: null, hash: null });
  const tab = new Tab({ name: 'note', id: 'one' });
  pages.push(mount(PaneView, { target: document.body, props: { tab, pane: tab.pane, index: 0, narrow: false } }));
  await vi.waitUntil(() => document.body.textContent!.includes("This note hasn't fully arrived yet"));
  expect(tab.pane.editor).toBeUndefined();
  notes.set('one', whole);
  tell({ content: { one: whole.hash! }, synced: true });
  await vi.waitUntil(() => tab.pane.editor);
  expect(shown(tab.pane)).toBe('The whole chapter.');
});

it('says in a book which text is still underway, until it comes', async () => {
  add('book', '', { kind: 'book', content: {} as DocNode });
  const part = { id: 'one', title: 'Chapter 1', level: 1, html: '<p><br></p>', footnotes: [], words: 0 };
  const book = { title: 'The Salt Road', subtitle: null, author: null, language: 'en', cover: null, sceneBreak: '* * *' };
  answers['book.read'] = () => ({ ...book, parts: [{ ...part, underway: 'Chapter 1' }] });
  const tab = new Tab({ name: 'read', id: 'book' });
  pages.push(mount(PaneView, { target: document.body, props: { tab, pane: tab.pane, index: 0, narrow: false } }));
  const gap = 'The text of “Chapter 1” is still on its way from your other device.';
  await vi.waitUntil(() => document.body.textContent!.includes(gap));
  answers['book.read'] = () => ({ ...book, parts: [{ ...part, html: '<p>The river was low.</p>' }] });
  tell({ content: { one: 'new' }, synced: true });
  await vi.waitUntil(() => document.body.textContent!.includes('The river was low.'));
  expect(document.body.textContent).not.toContain(gap);
});

it('shows and saves the note it goes to, also if that is open elsewhere', async () => {
  add('one', 'Text of one.');
  add('two', 'Text of two.');
  const [left, right] = [await open('one'), await open('two')];
  for (const way of [() => left.go({ name: 'note', id: 'two' }), () => left.step('back'), () => left.step('forward')]) {
    way();
    flushSync();
    const { id } = left.view as { id: string };
    await vi.waitUntil(() => left.editor);
    expect(shown(left)).toBe(`Text of ${id}.`);
  }
  write(left, ' More.');
  await vi.waitUntil(() => textOf(notes.get('two')!.content!) !== 'Text of two.');
  expect([...notes.values()].map((note) => textOf(note.content!))).toEqual(['Text of one.', 'Text of two. More.']);
  expect(shown(right)).toBe('Text of two. More.');
});
