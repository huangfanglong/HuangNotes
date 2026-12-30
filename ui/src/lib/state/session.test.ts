import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Changes, DocNode, Note, Saved } from '../types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), call: core.call }));

import { CallError } from '../api';
import { NoteSession } from './session.svelte';

const doc = (text: string): DocNode => ({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text }] }] });
const changes = (more: Partial<Changes>): Changes => ({
  type: 'changes', notes: [], content: {}, parents: [], settings: [], everything: false, synced: false, ...more,
});

/** A core that holds one note and can be told to fail or to merge. */
function library(text = 'Old.') {
  const state = { content: doc(text), hash: 'h0', saves: [] as { content: DocNode; base: string | null }[], fail: false, merge: null as DocNode | null };
  core.call.mockImplementation(async (command: string, args: { content: DocNode; base: string | null }) => {
    if (command === 'note.get') {
      return { id: 'n', kind: 'text', title: 'One', meta: {}, words: 1, chars: 4, places: [[]], locked: false, trashed: false, content: state.content, hash: state.hash } as unknown as Note;
    }
    if (command !== 'note.save') return null;
    if (state.fail) throw new CallError('offline', 'The server can’t be reached.');
    state.saves.push({ content: args.content, base: args.base });
    state.content = state.merge ?? args.content;
    state.hash = `h${state.saves.length}`;
    return { hash: state.hash, words: 2, chars: 8, editedAt: 1, merged: state.merge, sent: state.merge && `sent${state.saves.length}`, conflict: false } satisfies Saved;
  });
  return state;
}

beforeEach(() => {
  vi.useFakeTimers();
  const kept = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => kept.set(key, value),
    removeItem: (key: string) => kept.delete(key),
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function opened(text?: string) {
  const state = library(text);
  const session = new NoteSession('n');
  await session.load();
  return { state, session };
}

describe('NoteSession', () => {
  it('saves a moment after the last keystroke, from the version it started with', async () => {
    const { state, session } = await opened();
    session.edit(() => doc('N'));
    await vi.advanceTimersByTimeAsync(400);
    session.edit(() => doc('New.'));
    await vi.advanceTimersByTimeAsync(400);
    expect(state.saves).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(400);
    expect(state.saves).toEqual([{ content: doc('New.'), base: 'h0' }]);
    expect(session.dirty).toBe(false);
  });

  it('does not wait for a pause for ever', async () => {
    const { state, session } = await opened();
    for (let i = 0; i < 20; i++) {
      session.edit(() => doc(`Word ${i}`));
      await vi.advanceTimersByTimeAsync(250);
    }
    expect(state.saves.length).toBeGreaterThan(0);
  });

  it('keeps what could not be saved, tries again, and survives a closed window', async () => {
    const { state, session } = await opened();
    state.fail = true;
    session.edit(() => doc('Precious.'));
    await session.flush();
    expect(session.dirty).toBe(true);
    expect(session.failed).toContain('reached');

    // The window closes and opens again with the server back.
    state.fail = false;
    const again = new NoteSession('n');
    await again.load();
    expect(state.saves).toEqual([{ content: doc('Precious.'), base: 'h0' }]);
    expect(again.content).toEqual(doc('Precious.'));

    // The first window, had it stayed open, would have tried again by itself.
    await vi.advanceTimersByTimeAsync(5000);
    expect(session.dirty).toBe(false);
  });

  it('leaves no plain copy of a protected note behind', async () => {
    const { state, session } = await opened();
    session.note = { ...session.note!, protected: true };
    state.fail = true;
    session.edit(() => doc('Secret.'));
    await session.flush();
    expect(session.dirty).toBe(true);
    expect(localStorage.getItem('huangnotes draft n')).toBeNull();
  });

  it('shows the merged text when another device wrote meanwhile', async () => {
    const { state, session } = await opened();
    const before = session.version;
    state.merge = doc('Both.');
    session.edit(() => doc('Mine.'));
    await session.flush();
    expect(session.content).toEqual(doc('Both.'));
    expect(session.version).toBe(before + 1);
  });

  it('saves what was written during a merge on top of what was sent', async () => {
    const { state, session } = await opened();
    state.merge = doc('Both.');
    session.edit(() => doc('Mine.'));
    const saving = session.flush();
    session.edit(() => doc('Mine, and more.'));
    await saving;
    await session.flush();
    expect(state.saves.map((save) => save.base)).toEqual(['h0', 'sent1']);
  });

  it('does not go back to an older draft when the connection is there again', async () => {
    const { state, session } = await opened();
    state.fail = true;
    session.edit(() => doc('First.'));
    await session.flush();
    session.edit(() => doc('First. And much more.'));
    state.fail = false;
    await session.follow(changes({ everything: true, synced: true }));
    expect(session.content).toEqual(doc('First. And much more.'));
    await vi.advanceTimersByTimeAsync(5000);
    expect(state.content).toEqual(doc('First. And much more.'));
    expect(localStorage.getItem('huangnotes draft n')).toBeNull();
  });

  it('gives what is written on one page to the others', async () => {
    const { session } = await opened();
    const [left, right] = [{}, {}];
    session.join(left);
    session.edit(() => doc('Left.'), left);
    const alone = session.version;
    // One that is opened now begins with that, although it isn't saved.
    session.join(right);
    expect([session.content, session.version]).toEqual([doc('Left.'), alone]);
    const mine = doc('Left. Right.');
    session.edit(() => mine, right);
    expect([session.content, session.version, session.writer]).toEqual([mine, alone + 1, right]);
    // Not the same object, which its editor may go on changing.
    expect(session.content).not.toBe(mine);
    session.part(right);
    session.edit(() => doc('Alone again.'), left);
    expect(session.version).toBe(alone + 1);
  });

  it('ignores the echo of its own save and takes in the edits of others', async () => {
    const { state, session } = await opened();
    session.edit(() => doc('Mine.'));
    await session.flush();
    const version = session.version;
    await session.follow(changes({ content: { n: 'h1' } }));
    expect(session.version).toBe(version);

    state.content = doc('Theirs.');
    state.hash = 'x9';
    await session.follow(changes({ content: { n: 'x9' }, synced: true }));
    expect(session.content).toEqual(doc('Theirs.'));
    expect(session.version).toBe(version + 1);
  });

  it('never throws away typing for an edit from elsewhere', async () => {
    const { state, session } = await opened();
    session.edit(() => doc('Half a sent'));
    state.content = doc('Theirs.');
    state.hash = 'x9';
    await session.follow(changes({ content: { n: 'x9' }, synced: true }));
    // It saves on top of what it started from, and the core merges the two.
    expect(state.saves).toEqual([{ content: doc('Half a sent'), base: 'h0' }]);
  });
});
