<script lang="ts">
  import { call } from '../../lib/api';
  import { library } from '../../lib/state/library.svelte';
  import { attempt, toasts } from '../../lib/state/toasts.svelte';
  import { ago } from '../../lib/time';
  import type { SyncStatus } from '../../lib/types';
  import { askText, confirm } from '../../lib/ui/ask.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import { plural } from '../../lib/words';
  import SyncSetup, { PLACES } from './SyncSetup.svelte';

  let adding = $state(false);
  let fetchFiles = $state('small');

  $effect(() => {
    void call<string | null>('local.get', { key: 'fetchFiles' }).then((value) => (fetchFiles = value ?? 'small'), () => {});
  });

  const placeName = (remote: SyncStatus) => PLACES.find((p) => p.kind === remote.kind)?.label ?? remote.kind;

  function describe(remote: SyncStatus): string {
    if (remote.message) return remote.message;
    if (remote.state === 'paused') return 'Paused';
    if (remote.state === 'syncing') return 'Syncing now';
    const waiting = remote.waiting ? `, ${plural(remote.waiting, 'change')} waiting` : '';
    return remote.syncedAt ? `Synced ${ago(remote.syncedAt)}${waiting}` : `Not synced yet${waiting}`;
  }

  async function disconnect(remote: SyncStatus) {
    const sure = await confirm({
      title: `Disconnect ${placeName(remote)}?`,
      text: 'This device stops syncing with it. Your notes stay here, and what is stored there stays too.',
      action: 'Disconnect',
      danger: true,
    });
    if (sure) await attempt(() => call('sync.remove', { id: remote.id }));
  }

  async function changePassphrase() {
    const old = await askText({ title: 'Present sync passphrase', action: 'Next', secret: true });
    if (old === null) return;
    const next = await askText({
      title: 'New sync passphrase',
      text: 'Only new devices will be asked for it. The ones you use now stay connected.',
      action: 'Change it',
      secret: true,
    });
    if (next === null) return;
    await attempt(async () => {
      await call('sync.passphrase', { old, new: next });
      toasts.show('The passphrase was changed.');
    });
  }

  async function chooseFetch(value: string) {
    fetchFiles = value;
    await attempt(() => call('local.set', { key: 'fetchFiles', value }));
  }
</script>

<div class="rows">
  {#each library.remotes as remote (remote.id)}
    <div class={['remote', { attention: remote.state === 'attention' }]}>
      <div>
        <strong>{placeName(remote)}</strong>
        {#if remote.name !== placeName(remote)}<span class="quiet">{remote.name}</span>{/if}
        <p class={{ bad: remote.state === 'attention' }}>{describe(remote)}</p>
      </div>
      <div class="buttons">
        {#if remote.state !== 'paused'}<Button busy={remote.state === 'syncing'} onclick={() => attempt(() => call('sync.now'))}>Sync now</Button>{/if}
        {#if remote.kind === 'mail' && remote.message?.includes('certificate')}
          <Button onclick={() => attempt(() => call('sync.trust', { id: remote.id }))}>Accept the new certificate</Button>
        {/if}
        <Button onclick={() => attempt(() => call('sync.pause', { id: remote.id, paused: remote.state !== 'paused' }))}>
          {remote.state === 'paused' ? 'Resume' : 'Pause'}
        </Button>
        <Button onclick={() => disconnect(remote)}>Disconnect</Button>
      </div>
    </div>
  {/each}

  {#if adding || !library.remotes.length}
    <SyncSetup
      onclose={() => (adding = false)}
      onconnected={() => {
        adding = false;
        toasts.show('Connected. The first sync has begun.');
      }}
      cancel={library.remotes.length > 0}
    />
  {:else}
    <div class="buttons">
      <Button icon="plus" onclick={() => (adding = true)}>Add another place</Button>
      <Button onclick={changePassphrase}>Change the passphrase</Button>
    </div>
    <Field label="Pictures and videos from other devices">
      <select value={fetchFiles} onchange={(e) => chooseFetch(e.currentTarget.value)}>
        <option value="small">Get those up to 64 MB, larger ones when I open them</option>
        <option value="all">Get all of them</option>
        <option value="opened">Get each one when I open it</option>
      </select>
    </Field>
    <p class="prose">
      Two devices that change the same note while apart are brought together paragraph by paragraph. If both changed the same
      words, the later version stays in the text and the other one goes to the note's history.
    </p>
  {/if}
</div>

<style>
  .remote {
    display: grid;
    gap: 12px;
    padding-bottom: 18px;
    border-bottom: 1px solid var(--line);
  }
  strong {
    font-weight: 640;
    margin-right: 8px;
  }
  p {
    margin-top: 2px;
    color: var(--ink-2);
  }
  .bad {
    color: var(--bad);
  }
</style>
