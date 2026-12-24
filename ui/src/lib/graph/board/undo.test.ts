import { describe, expect, it } from 'vitest';
import { Undo } from './undo.svelte';

/** A number that remembers how it got there. */
function counter() {
  const undo = new Undo();
  const state = { n: 0 };
  const set = (n: number) => {
    const before = state.n;
    state.n = n;
    undo.push({ undo: () => (state.n = before), redo: () => (state.n = n) });
  };
  return { undo, state, set };
}

describe('Undo', () => {
  it('goes back and forth', () => {
    const { undo, state, set } = counter();
    set(1);
    set(2);
    void undo.undo();
    expect(state.n).toBe(1);
    void undo.undo();
    expect([state.n, undo.canUndo, undo.canRedo]).toEqual([0, false, true]);
    void undo.redo();
    void undo.redo();
    expect([state.n, undo.canUndo, undo.canRedo]).toEqual([2, true, false]);
  });

  it('forgets what was undone once something else is done', () => {
    const { undo, state, set } = counter();
    set(1);
    void undo.undo();
    set(5);
    expect(undo.canRedo).toBe(false);
    void undo.undo();
    expect(state.n).toBe(0);
  });

  it('joins a step with the one before', () => {
    const { undo, state, set } = counter();
    set(1);
    state.n = 9;
    undo.extend(() => (state.n = 9));
    void undo.undo();
    expect([state.n, undo.canUndo]).toEqual([0, false]);
    void undo.redo();
    expect(state.n).toBe(9);
  });

  it('drops a step for good', () => {
    const { undo, state, set } = counter();
    set(1);
    set(2);
    undo.drop();
    expect([state.n, undo.canUndo, undo.canRedo]).toEqual([1, true, false]);
  });

  it('waits for a slow step', async () => {
    const undo = new Undo();
    const seen: string[] = [];
    let finish = () => {};
    undo.push({ undo: () => seen.push('first'), redo: () => {} });
    undo.push({ undo: () => new Promise<void>((done) => (finish = done)).then(() => seen.push('second')), redo: () => {} });
    const slow = undo.undo();
    await undo.undo();
    expect(seen).toEqual([]);
    finish();
    await slow;
    await undo.undo();
    expect(seen).toEqual(['second', 'first']);
  });

  it('drops a step that fails', async () => {
    const undo = new Undo();
    undo.push({ undo: () => Promise.reject(new Error('gone')), redo: () => {} });
    await expect(undo.undo()).rejects.toThrow('gone');
    expect([undo.canUndo, undo.canRedo]).toEqual([false, false]);
  });
});
