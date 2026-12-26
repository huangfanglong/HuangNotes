import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../../lib/api', async (original) => ({
  ...(await original<typeof import('../../lib/api')>()),
  call: core.call,
  desktop: true,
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

describe('syncing with OneDrive', () => {
  it('asks which one to use if there are two', async () => {
    const accounts = [
      { name: 'mai@example.com', path: 'C:\\OneDrive' },
      { name: 'C:\\OneDrive - Contoso', path: 'C:\\OneDrive - Contoso' },
    ];
    const answer = { libraries: [], known: false, folder: 'C:\\OneDrive\\HuangNotes', waits: "OneDrive isn't running." };
    core.call.mockImplementation(async (_: string, { path }: { path?: string }) => (path ? answer : { accounts }));
    await press('The OneDrive folder of this computer');
    await shows('Which OneDrive should your notes go to?');
    await press('mai@example.com');
    expect(core.call).toHaveBeenLastCalledWith('sync.prepare', { kind: 'onedrive', path: 'C:\\OneDrive' });
    await shows('Your notes will be stored in C:\\OneDrive\\HuangNotes.');
    await shows('There is nothing from HuangNotes there yet.');
    await shows("OneDrive isn't running.");
  });

  it('says so if there is none, and leads back', async () => {
    core.call.mockRejectedValue(new Error("OneDrive isn't set up on this computer."));
    await press('The OneDrive folder of this computer');
    await shows("OneDrive isn't set up on this computer.");
    await press('Back');
    await shows('Choose where your notes meet.');
  });
});
