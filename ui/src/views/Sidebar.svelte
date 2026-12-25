<script lang="ts">
  import { call } from '../lib/api';
  import { addMenu } from '../lib/rowmenu';
  import { library } from '../lib/state/library.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { Found } from '../lib/types';
  import { dialogs } from '../lib/ui/dialogs.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';
  import SearchResults from './SearchResults.svelte';
  import SyncLine from './SyncLine.svelte';
  import Tree from './Tree.svelte';

  let query = $state('');
  let found = $state.raw<Found[] | null>(null);
  let field = $state<HTMLInputElement>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;

  const { shelf, top } = $derived(library);
  const name = $derived(top?.locked ? 'Protected note' : top?.title || 'Untitled');

  $effect(() => {
    if (!dialogs.searching || !field) return;
    dialogs.searching = false;
    field.focus();
    field.select();
  });

  $effect(() => {
    void library.revision;
    const text = query.trim();
    clearTimeout(timer);
    if (!text) {
      found = null;
      return;
    }
    timer = setTimeout(async () => {
      const turn = ++asked;
      const inside = shelf === 'root' ? null : shelf;
      const result = await attempt(() => call<Found[]>('search.text', { query, options: { inside, limit: 80 } }));
      // A slow answer must not replace a newer one.
      if (turn === asked && result) found = result;
    }, 140);
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      query = '';
      (event.currentTarget as HTMLElement).blur();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      document.querySelector<HTMLElement>('[data-results] button, [role="tree"]')?.focus();
    }
  }

  /** Lines of the tree have a menu of their own, and a field has that of the system. */
  function oncontextmenu(event: MouseEvent) {
    if (!(event.target as HTMLElement).closest('input, [data-results]')) openMenu(event, addMenu());
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<nav aria-label="Library" {oncontextmenu}>
  <div class="top" data-tauri-drag-region>
    <label class="search">
      <Icon name="magnifying-glass" size={16} />
      <input
        bind:this={field}
        bind:value={query}
        type="search"
        placeholder={top ? `Search in “${name}”` : 'Search'}
        aria-label="Search all text"
        spellcheck="false"
        {onkeydown}
      />
    </label>
    <IconButton icon="plus" label="Add" onclick={(e) => openMenu(e.currentTarget, addMenu(), 'right')} />
  </div>

  {#if top}
    <div class="shelf">
      <IconButton icon="arrow-left" size={16} label="Show the whole tree" onclick={() => attempt(() => library.narrow('root'))} />
      <button type="button" class={{ on: workspace.noteId === top.id }} onclick={() => workspace.open(top.id, { key: top.id })}>{name}</button>
    </div>
  {/if}

  {#if found}
    <SearchResults {found} {query} />
  {:else}
    <Tree top={shelf} />
  {/if}

  <SyncLine />
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .top {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
    height: var(--strip);
    padding: 0 8px 0 4px;
  }
  .search {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 30px;
    padding: 0 10px;
    border: 1px solid var(--side-line);
    border-radius: var(--r-2);
    color: var(--ink-2);
  }
  .search:hover {
    border-color: var(--line-strong);
  }
  .search:focus-within {
    border-color: var(--accent);
    color: var(--ink);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    appearance: none;
  }
  input:focus-visible {
    outline: none;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  input::-webkit-search-cancel-button {
    appearance: none;
  }
  .shelf {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    margin: 2px 8px 4px 4px;
  }
  .shelf > button {
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border-radius: var(--r-2);
    font-weight: 600;
    text-align: left;
  }
  .shelf > button:hover {
    background: var(--side-over);
  }
  .shelf > button.on {
    background: var(--label);
  }
</style>
