import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../../lib/api', async (original) => ({ ...(await original<typeof import('../../lib/api')>()), call: core.call }));

import { library } from '../../lib/state/library.svelte';
import type { SyncStatus } from '../../lib/types';
import { question } from '../../lib/ui/ask.svelte';
import SyncSettings from './SyncSettings.svelte';

const place = (other: Partial<NonNullable<SyncStatus['other']>>): SyncStatus => ({
  id: 7, kind: 'onedrive', name: 'mai@example.com', state: 'idle', message: null, progress: null, syncedAt: Date.now(), waiting: 0,
  stored: 1000, uploading: null, other: { id: 'x', createdAt: Date.now(), older: true, apart: false, ...other },
});

let page: Record<string, unknown>;
beforeEach(() => {
  core.call.mockReset().mockResolvedValue(null);
  page = mount(SyncSettings, { target: document.body });
});
afterEach(() => unmount(page));

const show = (other: Partial<NonNullable<SyncStatus['other']>>) => {
  library.remotes = [place(other)];
  flushSync();
};
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === name);

it('brings the notes of two computers together', async () => {
  show({});
  expect(document.body.textContent).toContain('Another computer has stored notes here since today, but separately.');
  button('Bring them together')!.click();
  await vi.waitFor(() => expect(question.now?.secret).toBe(true));
  question.now!.resolve('a few scratch words');
  await vi.waitFor(() => expect(core.call).toHaveBeenCalledWith('sync.join', { id: 7, passphrase: 'a few scratch words' }));
});

it('leaves them apart on request, and can still change that', () => {
  show({});
  button('Keep them apart')!.click();
  expect(core.call).toHaveBeenLastCalledWith('sync.apart', { id: 7 });
  show({ apart: true });
  expect(button('Keep them apart')).toBeUndefined();
  expect(button('Bring them together')).toBeDefined();
});

it('sends to the other computer if that one has to move', () => {
  show({ older: false });
  expect(document.body.textContent).toContain('To bring them together, open the sync settings there.');
  expect(button('Bring them together')).toBeUndefined();
});
