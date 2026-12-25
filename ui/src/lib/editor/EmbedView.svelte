<script lang="ts">
  import { call } from '../api';
  import { listIcon } from '../icons';
  import { library } from '../state/library.svelte';
  import { workspace } from '../state/workspace.svelte';
  import type { Note } from '../types';
  import Icon from '../ui/Icon.svelte';
  import NotePicture from './NotePicture.svelte';

  let { id }: { id: string } = $props();
  let note = $state.raw<Note | null>(null);
  let gone = $state(false);

  function load() {
    call<Note>('note.get', { id })
      .then((found) => (note = found))
      .catch(() => (gone = true));
  }

  $effect(() => {
    load();
    return library.onChange((changes) => {
      if (changes.everything || changes.notes.includes(id) || changes.content[id]) load();
    });
  });
</script>

{#if gone}
  <p class="gone">The note that was shown here is gone.</p>
{:else if note}
  <button type="button" class="head" onclick={(e) => workspace.open(id, { where: e.altKey ? 'here' : 'beside' })}>
    <Icon name={listIcon({ kind: note.kind, icon: note.meta.icon })} size={16} />
    <span>{note.locked ? 'Protected note' : note.title || 'Untitled'}</span>
    <Icon name="arrow-square-out" size={14} />
  </button>
  {#if note.content}<NotePicture kind={note.kind} content={note.content} title={note.title} />{/if}
{/if}

<style>
  :global(.embed) {
    margin: 1.3em 0;
    border: 1px solid var(--line);
    border-radius: var(--r-2);
    overflow: hidden;
    font: var(--t-3) / 1.45 var(--sans);
    text-indent: 0;
  }
  :global(.embed.selected) {
    border-color: var(--accent);
    outline: 1px solid var(--accent);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 8px 12px;
    font-weight: 560;
    color: var(--ink-2);
    text-align: left;
  }
  .head span {
    flex: 1;
  }
  .head:hover {
    background: var(--panel);
    color: var(--ink);
  }
  .gone {
    padding: 10px 12px;
    color: var(--ink-3);
  }
</style>
