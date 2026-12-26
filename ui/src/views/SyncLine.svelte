<script lang="ts">
  import { call } from '../lib/api';
  import { library } from '../lib/state/library.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import { foremost, unmet, uploading } from '../lib/sync';
  import { ago } from '../lib/time';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { tip } from '../lib/ui/tip.svelte';

  /** `small` is only the icon. The line appears when there is something to read. */
  let { small = false }: { small?: boolean } = $props();

  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  const worst = $derived(foremost(library.remotes));
  const going = $derived(worst && uploading(worst, now));
  /** Everything may be in sync, and still not show what another computer has. */
  const apart = $derived(!!unmet(library.remotes) && worst?.state !== 'attention');

  const text = $derived.by(() => {
    if (!worst) return 'On this device only';
    if (apart) return 'Another computer’s notes are waiting';
    const { state, progress, syncedAt } = worst;
    if (state === 'attention') return 'Sync needs your attention';
    if (state === 'offline') return 'Offline. Changes will wait';
    if (state === 'paused') return 'Sync is paused';
    if (state === 'syncing' && progress && progress.total > 1) {
      const verb = { receiving: 'Receiving', sending: 'Sending', sendingFiles: 'Sending files', receivingFiles: 'Receiving files' }[progress.step];
      return `${verb} ${progress.done} of ${progress.total}`;
    }
    if (state === 'syncing') return 'Syncing';
    if (going) return going.text;
    const synced = worst.uploading ? 'Synced and uploaded' : 'Synced';
    return syncedAt ? `${synced} ${ago(syncedAt, Math.max(now, syncedAt))}` : 'Not synced yet';
  });

  // The check mark comes when everything is uploaded, so that it is safe to go.
  const icon = $derived(
    !worst ? 'desktop' : apart || going ? 'cloud' : ({ attention: 'warning', offline: 'cloud-slash', paused: 'pause', syncing: 'arrows-clockwise', idle: 'cloud-check' } as const)[worst.state],
  );

  const loud = $derived(
    apart || worst?.state === 'attention' || worst?.state === 'offline' || (worst?.state === 'syncing' && (worst.progress?.total ?? 0) > 1) || going?.long,
  );
  const does = $derived(
    apart ? 'It stored them separately. Bring them together in the settings' : (worst?.message ?? (worst ? 'Sync now' : 'Set up sync with your other devices')),
  );

  function press() {
    if (!worst || apart || worst.state === 'attention' || worst.state === 'paused') workspace.visit({ name: 'settings', section: 'sync' });
    else void attempt(() => call('sync.now'));
  }
</script>

{#if small}
  <span class={worst?.state}><IconButton {icon} label={`${text}\n${does}`} size={20} side="right" onclick={press} /></span>
{:else if loud}
  <button type="button" onclick={press} {@attach tip(does)}><Icon name={icon} size={16} /><span class="text">{text}</span></button>
{/if}

<style>
  .attention :global(button) {
    color: var(--warn);
  }
  button {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    height: 32px;
    margin: 0 8px 8px;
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
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
