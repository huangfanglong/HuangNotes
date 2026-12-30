import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../lib/api', async (original) => ({ ...(await original<typeof import('../lib/api')>()), call: core.call }));

import { library } from '../lib/state/library.svelte';
import { workspace } from '../lib/state/workspace.svelte';
import { ask, dialogs } from '../lib/ui/dialogs.svelte';
import { question } from '../lib/ui/ask.svelte';
import Dialogs from './Dialogs.svelte';

const answers: Record<string, unknown> = {
  'search.titles': [{ id: 'harbour', kind: 'text', title: 'Harbour', path: [] }],
  'protect.unlock': 'unlocked',
};

let host: Record<string, unknown>;
beforeEach(() => {
  core.call.mockImplementation(async (command: string) => answers[command] ?? null);
  host = mount(Dialogs, { target: document.body });
});
afterEach(async () => {
  await unmount(host);
  dialogs.open = null;
});

/** Presses what has this name or begins with these words, once it is there. */
async function press(name: string): Promise<void> {
  const named = () =>
    [...document.querySelectorAll<HTMLElement>('dialog :is(button, [role="option"])')].find(
      (one) => one.getAttribute('aria-label') === name || one.textContent.trim().startsWith(name),
    );
  (await vi.waitUntil(named)).click();
  flushSync();
}

describe('what was chosen in a dialog arrives, and the dialog closes', () => {
  afterEach(() => expect(document.querySelector('dialog')).toBeNull());

  it('an icon', async () => {
    const done = vi.fn();
    ask.icon(null, done);
    await press('castle turret');
    expect(done.mock.calls).toEqual([['castle-turret']]);
  });

  it('no icon', async () => {
    const done = vi.fn();
    ask.icon('house', done);
    await press('No icon');
    expect(done.mock.calls).toEqual([[null]]);
  });

  it('a note to move something into, or to relate to', async () => {
    const done = vi.fn();
    ask.pick('Move “Storm”', 'Move here', ['storm'], done);
    await press('Harbour');
    expect(done.mock.calls).toEqual([['harbour']]);
  });

  it('what waited for the password', async () => {
    const then = vi.fn();
    library.protection = 'locked';
    ask.unlock(then);
    flushSync();
    const field = document.querySelector<HTMLInputElement>('dialog input')!;
    field.value = 'a password';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await press('Unlock');
    await vi.waitUntil(() => library.protection === 'unlocked');
    flushSync();
    expect(then).toHaveBeenCalledOnce();
  });

  it('the reading view, for a PDF', async () => {
    ask.exportNote('storm');
    await press('PDF or paper');
    await vi.waitUntil(() => !dialogs.open);
    flushSync();
    expect(workspace.pane.view).toEqual({ name: 'read', id: 'storm' });
  });

  it('an export, once it is clear that a text is missing', async () => {
    answers['book.underway'] = ['Storm'];
    const fetched = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response('words'));
    URL.createObjectURL ??= () => 'blob:';
    ask.exportNote('storm');
    for (const sure of [false, true]) {
      await press('Plain text');
      const asked = await vi.waitUntil(() => question.now);
      expect(asked.title).toBe('Export without the text of “Storm”?');
      expect(fetched).not.toHaveBeenCalled();
      question.now = null;
      asked.resolve(sure ? '' : null);
      // It is still there for whoever thinks better of it.
      if (!sure) await vi.waitUntil(() => !document.querySelector('dialog [aria-busy="true"]'));
    }
    await vi.waitUntil(() => !dialogs.open);
    flushSync();
    expect(fetched).toHaveBeenCalledOnce();
    delete answers['book.underway'];
    fetched.mockRestore();
  });

  it('one dialog that opens the next', async () => {
    const done = vi.fn();
    ask.pick('Move “Storm”', 'Move here', ['storm'], () => ask.icon(null, done));
    await press('Harbour');
    await press('house');
    expect(done.mock.calls).toEqual([['house']]);
  });
});
