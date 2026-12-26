import { describe, expect, it } from 'vitest';
import { describe as say, foremost, unmet, uploading } from './sync';
import type { SyncStatus } from './types';

const NOW = Date.UTC(2026, 11, 25, 12);
const minutes = (n: number) => NOW - n * 60_000;

const place = (more: Partial<SyncStatus> = {}): SyncStatus => ({
  id: 1, kind: 'onedrive', name: 'mai@example.com', state: 'idle', message: null, progress: null,
  syncedAt: NOW, waiting: 0, stored: 12_300_000, uploading: { files: 0, bytes: 0, since: null }, other: null, ...more,
});
const underway = (since: number) => ({ files: 3, bytes: 1_200_000, since });

describe('what is still being uploaded', () => {
  it('is said as long as there is something', () => {
    expect(uploading(place({ uploading: underway(NOW) }), NOW)).toEqual({
      text: 'OneDrive is still uploading 3 files, 1.2 MB', long: false, late: false,
    });
    expect(uploading(place({ kind: 'folder', uploading: { files: 1, bytes: 900, since: NOW } }), NOW)?.text).toBe('Still uploading 1 file, 1 KB');
    expect(uploading(place(), NOW)).toBeNull();
    expect(uploading(place({ uploading: null }), NOW)).toBeNull();
  });

  it('stands back when something else is wrong', () => {
    expect(uploading(place({ state: 'offline', uploading: underway(NOW) }), NOW)).toBeNull();
  });

  it('gets louder after a minute, and gives advice after a quarter of an hour', () => {
    const after = (n: number) => uploading(place({ uploading: underway(minutes(n)) }), NOW)!;
    expect([after(0.5).long, after(2).long, after(2).late, after(16).late]).toEqual([false, true, false, true]);
    expect(say(place({ uploading: underway(minutes(2)) }), NOW)).toContain('Leave this computer on');
    expect(say(place({ uploading: underway(minutes(16)) }), NOW)).toContain('out of storage');
  });
});

describe('a place in the settings', () => {
  it('says when everything is uploaded, but only where that is known', () => {
    expect(say(place(), NOW)).toBe('Synced and uploaded just now. Takes up 12.3 MB there.');
    expect(say(place({ kind: 'telegram', uploading: null }), NOW)).toBe('Synced just now. Takes up 12.3 MB there.');
    expect(say(place({ syncedAt: null, stored: 0, waiting: 2 }), NOW)).toBe('Not synced yet, 2 changes waiting');
  });
});

it('shows the place that is not finished among several', () => {
  const [done, busy] = [place({ id: 1 }), place({ id: 2, uploading: underway(NOW) })];
  expect(foremost([done, busy])?.id).toBe(2);
  expect(foremost([busy, place({ id: 3, state: 'offline' })])?.id).toBe(3);
  expect(foremost([])).toBeUndefined();
});

it('points at notes of another computer only where this one can get them', () => {
  const other = { id: 'x', createdAt: NOW, older: true, apart: false };
  const [met, newer, apart, waiting] = [null, { ...other, older: false }, { ...other, apart: true }, other].map((other, id) => place({ id, other }));
  expect(unmet([met!, newer!, apart!])).toBeUndefined();
  expect(unmet([met!, newer!, waiting!])?.id).toBe(3);
});
