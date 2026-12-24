<script lang="ts">
  import { call } from '../lib/api';
  import { library } from '../lib/state/library.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { SyncStatus } from '../lib/types';
  import { ago } from '../lib/time';
  import Icon from '../lib/ui/Icon.svelte';
  import { tip } from '../lib/ui/tip.svelte';

  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  /** The one state worth showing when there are several places. */
  const order: SyncStatus['state'][] = ['attention', 'syncing', 'offline', 'idle', 'paused'];
  const worst = $derived([...library.remotes].sort((a, b) => order.indexOf(a.state) - order.indexOf(b.state))[0]);

  const text = $derived.by(() => {
    if (!worst) return 'On this device only';
    const { state, progress, syncedAt } = worst;
    if (state === 'attention') return 'Sync needs your attention';
    if (state === 'offline') return 'Offline. Changes will wait';
    if (state === 'paused') return 'Sync is paused';
    if (state === 'syncing' && progress && progress.total > 1) {
      const verb = { receiving: 'Receiving', sending: 'Sending', sendingFiles: 'Sending files', receivingFiles: 'Receiving files' }[progress.step];
      return `${verb} ${progress.done} of ${progress.total}`;
    }
    if (state === 'syncing') return 'Syncing';
    return syncedAt ? `Synced ${ago(syncedAt, Math.max(now, syncedAt))}` : 'Not synced yet';
  });

  const icon = $derived(
    !worst ? 'desktop' : ({ attention: 'warning', offline: 'cloud-slash', paused: 'pause', syncing: 'arrows-clockwise', idle: 'cloud-check' } as const)[worst.state],
  );

  function press() {
    if (!worst || worst.state === 'attention' || worst.state === 'paused') workspace.show({ name: 'settings', section: 'sync' });
    else void attempt(() => call('sync.now'));
  }
</script>

<button
  type="button"
  onclick={press}
  {@attach tip(worst?.message ?? (worst ? 'Sync now' : 'Set up sync with your other devices'))}
>
  <Icon name={icon} size={16} /><span>{text}</span>
</button>

<style>
  button {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    color: var(--ink-2);
    text-align: left;
  }
  button:hover {
    background: var(--side-over);
    color: var(--ink);
  }
  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
