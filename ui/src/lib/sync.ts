/** What the sync places say about themselves. */
import { ago } from './time';
import type { SyncStatus } from './types';
import { bytes, plural } from './words';

const ORDER: SyncStatus['state'][] = ['attention', 'syncing', 'offline', 'idle', 'paused'];

/** The one place worth showing when there are several. */
export function foremost(remotes: SyncStatus[]): SyncStatus | undefined {
  return [...remotes].sort((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state))[0];
}

/** Where another computer's notes lie that this one could show and doesn't. */
export function unmet(remotes: SyncStatus[]): SyncStatus | undefined {
  return remotes.find(({ other }) => other?.older && !other.apart);
}

/** A place in the settings. */
export function describe(remote: SyncStatus, now = Date.now()): string {
  if (remote.message) return remote.message;
  if (remote.state === 'paused') return 'Paused';
  if (remote.state === 'syncing') return 'Syncing now';
  const waiting = remote.waiting ? `, ${plural(remote.waiting, 'change')} waiting` : '';
  const synced = remote.syncedAt ? `Synced ${ago(remote.syncedAt, Math.max(now, remote.syncedAt))}${waiting}` : `Not synced yet${waiting}`;
  return remote.stored ? `${synced}. Takes up ${bytes(remote.stored)} there.` : synced;
}
