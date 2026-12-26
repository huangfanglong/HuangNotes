import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../lib/api', async (original) => ({ ...(await original<typeof import('../lib/api')>()), call: core.call }));

import { library } from '../lib/state/library.svelte';
import type { SyncStatus, Trashed } from '../lib/types';
import TrashView from './TrashView.svelte';

const DAY = 86_400_000;
const thrown = (id: string, days: number): Trashed => ({
  id, title: `Note ${id}`, kind: 'text', locked: false, inside: 0, words: 12,
  trashedAt: Date.now() - days * DAY, goesAt: Date.now() + (15 - days) * DAY,
});

let page: Record<string, unknown>;
let notes: Trashed[];
beforeEach(() => {
  notes = [thrown('a', 2.5), thrown('b', 14.5), thrown('c', 20)];
  library.remotes = [];
  core.call.mockImplementation(async (command: string) => (command === 'trash.list' ? notes : undefined));
  page = mount(TrashView, { target: document.body });
});
afterEach(() => unmount(page));

const lefts = () => [...document.querySelectorAll('li .left')].map((e) => e.textContent);

it('says how long each note stays', async () => {
  await vi.waitFor(() => expect(lefts()).toEqual(['13 days left', '1 day left', 'Goes soon']));
  expect(document.body.textContent).toContain('Notes you delete stay here for 15 days.');
});

it('waits for the sync as long as another device may have taken a note out', async () => {
  library.remotes = [{ id: 1, kind: 'onedrive', state: 'offline' } as SyncStatus];
  flushSync();
  await vi.waitFor(() => expect(lefts().at(-1)).toBe('Goes after the next sync'));
});
