import { expect, it } from 'vitest';
import { describe as say, foremost, unmet } from './sync';
import type { SyncStatus } from './types';

const NOW = Date.UTC(2026, 11, 25, 12);

const place = (more: Partial<SyncStatus> = {}): SyncStatus => ({
  id: 1, kind: 'telegram', name: 'Mai', state: 'idle', message: null, progress: null,
  syncedAt: NOW, waiting: 0, stored: 12_300_000, other: null, ...more,
});

it('says in the settings how a place is getting on', () => {
  expect(say(place(), NOW)).toBe('Synced just now. Takes up 12.3 MB there.');
  expect(say(place({ syncedAt: null, stored: 0, waiting: 2 }), NOW)).toBe('Not synced yet, 2 changes waiting');
});

it('shows the place that is not finished among several', () => {
  const [done, busy] = [place({ id: 1 }), place({ id: 2, state: 'syncing' })];
  expect(foremost([done, busy])?.id).toBe(2);
  expect(foremost([busy, place({ id: 3, state: 'attention' })])?.id).toBe(3);
  expect(foremost([])).toBeUndefined();
});

it('points at notes of another computer only where this one can get them', () => {
  const other = { id: 'x', createdAt: NOW, older: true, apart: false };
  const [met, newer, apart, waiting] = [null, { ...other, older: false }, { ...other, apart: true }, other].map((other, id) => place({ id, other }));
  expect(unmet([met!, newer!, apart!])).toBeUndefined();
  expect(unmet([met!, newer!, waiting!])?.id).toBe(3);
});
