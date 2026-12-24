<script lang="ts">
  import { call } from '../lib/api';
  import { noteIcon } from '../lib/icons';
  import { library } from '../lib/state/library.svelte';
  import { attempt, toasts } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import { ago } from '../lib/time';
  import type { Trashed } from '../lib/types';
  import { confirm } from '../lib/ui/ask.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { plural } from '../lib/words';

  let notes = $state.raw<Trashed[] | null>(null);
  $effect(() => {
    void library.revision;
    void attempt(() => call<Trashed[]>('trash.list')).then((found) => found && (notes = found));
  });

  const name = (note: Trashed) => (note.locked ? 'Protected note' : note.title || 'Untitled');

  async function restore(note: Trashed) {
    await attempt(async () => {
      await call('trash.restore', { id: note.id });
      toasts.show(`“${name(note)}” is back.`, { label: 'Open it', run: () => workspace.open(note.id) });
    });
  }

  async function purge(note: Trashed) {
    const sure = await confirm({
      title: `Delete “${name(note)}” for good?`,
      text: `${note.inside ? `It goes with ${plural(note.inside, 'note')} inside it and` : 'It goes with'} its whole history, on all your devices. This can't be undone.`,
      action: 'Delete for good',
      danger: true,
    });
    if (sure) await attempt(() => call('trash.purge', { id: note.id }));
  }

  async function empty() {
    const count = notes!.reduce((sum, n) => sum + 1 + n.inside, 0);
    const sure = await confirm({
      title: 'Empty the trash?',
      text: `${plural(count, 'note')} and their whole history will be deleted on all your devices. This can't be undone.`,
      action: 'Empty the trash',
      danger: true,
    });
    if (sure) await attempt(() => call('trash.empty'));
  }
</script>

<div class="scroll">
  <div class="trash">
    <div class="head">
      <h1>Trash</h1>
      {#if notes?.length}<Button onclick={empty}>Empty the trash</Button>{/if}
    </div>
    {#if notes && !notes.length}
      <p class="quiet">The trash is empty. Notes you delete stay here until you empty it.</p>
    {/if}
    <ul>
      {#each notes ?? [] as note (note.id)}
        <li>
          <Icon name={noteIcon(note) ?? 'file-text'} />
          <div>
            <button type="button" class="name" onclick={() => workspace.open(note.id)}>{name(note)}</button>
            <span class="quiet">
              Deleted {ago(note.trashedAt)}{note.inside ? `, with ${plural(note.inside, 'note')} inside` : ''}{note.words ? `, ${plural(note.words, 'word')}` : ''}
            </span>
          </div>
          <Button onclick={() => restore(note)}>Take it out</Button>
          <Button kind="danger" onclick={() => purge(note)}>Delete for good</Button>
        </li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .trash {
    max-width: 800px;
    margin: 0 auto;
    padding: 32px 32px 80px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 14px;
  }
  h1 {
    font-size: var(--t-6);
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  li div {
    display: grid;
    flex: 1;
    min-width: 0;
  }
  li .quiet {
    font-size: var(--t-2);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    font-weight: 560;
  }
  .name:hover {
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
</style>
