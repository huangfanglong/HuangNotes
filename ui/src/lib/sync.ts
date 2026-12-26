/** What the sync places say about themselves. */
import { ago } from './time';
import type { SyncStatus } from './types';
import { bytes, plural } from './words';

const MINUTE = 60_000;

/**
 * What another program still has to upload. A sync puts files into its folder;
 * only then does it begin. Nothing while something more important is to be said.
 */
export function uploading(remote: SyncStatus, now = Date.now()): { text: string; long: boolean; late: boolean } | null {
  const { files = 0, bytes: left = 0, since } = remote.uploading ?? {};
  if (!files || remote.state !== 'idle') return null;
  const text = remote.kind === 'onedrive' ? 'OneDrive is still uploading' : 'Still uploading';
  const waited = since ? now - since : 0;
  // Every pause in writing brings something new, which is gone in seconds.
  return { text: `${text} ${plural(files, 'file')}, ${bytes(left)}`, long: waited > MINUTE, late: waited > 15 * MINUTE };
}

const ORDER: SyncStatus['state'][] = ['attention', 'syncing', 'offline', 'idle', 'paused'];

/** The one place worth showing when there are several. */
export function foremost(remotes: SyncStatus[]): SyncStatus | undefined {
  const rank = (remote: SyncStatus) => ORDER.indexOf(remote.state) - (uploading(remote) ? 0.5 : 0);
  return [...remotes].sort((a, b) => rank(a) - rank(b))[0];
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
  const going = uploading(remote, now);
  if (going) {
    const advice = going.late
      ? 'That takes longer than usual. Its icon beside the clock tells whether it is busy, paused or out of storage.'
      : 'Leave this computer on until that is done.';
    return `${synced}. ${going.text}. ${advice}`;
  }
  const everywhere = remote.uploading && remote.syncedAt ? ' and uploaded' : '';
  const stored = remote.stored ? `. Takes up ${bytes(remote.stored)} there.` : '';
  return `${synced.replace('Synced', `Synced${everywhere}`)}${stored}`;
}
