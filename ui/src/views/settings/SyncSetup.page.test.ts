import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../../lib/api', async (original) => ({
  ...(await original<typeof import('../../lib/api')>()),
  call: core.call,
}));

import SyncSetup from './SyncSetup.svelte';

let page: Record<string, unknown>;
beforeEach(() => {
  page = mount(SyncSetup, { target: document.body, props: { onconnected: () => {}, onclose: () => {}, cancel: false } });
});
afterEach(() => unmount(page));

const text = () => document.body.textContent.replace(/\s+/g, ' ');
async function press(name: string): Promise<void> {
  const button = () => [...document.querySelectorAll('button')].find((b) => b.textContent.includes(name));
  (await vi.waitUntil(button)).click();
  flushSync();
}
const shows = (words: string) => vi.waitFor(() => expect(text()).toContain(words));

describe('syncing through the server itself', () => {
  it('asks for a new passphrase if nothing is there', async () => {
    core.call.mockResolvedValue({ libraries: [], known: false });
    await press('This server');
    expect(core.call).toHaveBeenLastCalledWith('sync.prepare', { kind: 'hub' });
    await shows('Choose a passphrase.');
    await shows('Type it again');
  });

  it('asks for the passphrase of a library that is there', async () => {
    core.call.mockResolvedValue({ libraries: [Date.now()], known: false });
    await press('This server');
    await shows('There is a HuangNotes library here, stored since today.');
    expect(text()).not.toContain('Type it again');
  });

  it('says what is wrong, and leads back', async () => {
    core.call.mockRejectedValue(new Error('This is connected already.'));
    await press('This server');
    await shows('This is connected already.');
    await press('Back');
    await shows('Choose where your notes meet.');
  });
});
