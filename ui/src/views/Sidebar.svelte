<script lang="ts">
  import { call } from '../lib/api';
  import { kindsMenu } from '../lib/rowmenu';
  import { library } from '../lib/state/library.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { Found } from '../lib/types';
  import { ask, dialogs } from '../lib/ui/dialogs.svelte';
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

  const shelf = $derived(settings.all.shelf);
  const book = $derived(shelf === 'root' ? null : library.find(shelf));

  $effect(() => {
    if (dialogs.searching) {
      field?.focus();
      field?.select();
    }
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

  function add(event: MouseEvent) {
    const parent = shelf;
    openMenu(
      event.currentTarget as HTMLElement,
      [
        { label: 'Book', icon: 'book', run: () => ask.newBook() },
        'line',
        ...kindsMenu(parent),
        'line',
        { label: 'Import', icon: 'download-simple', run: () => ask.importFiles(parent) },
      ],
      'right',
    );
  }
</script>

<nav aria-label="Library">
  <div class="top">
    <label class="search">
      <Icon name="magnifying-glass" size={16} />
      <input
        bind:this={field}
        bind:value={query}
        type="search"
        placeholder={book ? 'Search this book' : 'Search'}
        aria-label="Search all text"
        spellcheck="false"
        {onkeydown}
      />
    </label>
    <IconButton icon="plus" label="New" onclick={add} />
  </div>

  {#if book}
    <button type="button" class="shelf" onclick={() => settings.set('shelf', 'root')}>
      <Icon name="caret-left" size={14} /><span>All notes</span>
    </button>
  {/if}

  {#if found}
    <SearchResults {found} {query} />
  {:else}
    <Tree top={shelf} />
  {/if}

  <div class="foot">
    <SyncLine />
    <IconButton icon="trash" label="Trash" on={workspace.pane.view.name === 'trash'} onclick={() => workspace.show({ name: 'trash' })} />
    <IconButton
      icon="gear-six"
      label="Settings"
      shortcut="Mod+,"
      on={workspace.pane.view.name === 'settings'}
      onclick={() => workspace.show({ name: 'settings' })}
    />
  </div>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 10px 8px 12px;
  }
  .search {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--side-line);
    border-radius: var(--r-2);
    color: var(--ink-2);
  }
  .search:focus-within {
    border-color: var(--ink);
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
    color: var(--ink-2);
  }
  input::-webkit-search-cancel-button {
    appearance: none;
  }
  .shelf {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    margin: 0 8px 2px;
    padding: 0 8px;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    color: var(--ink-2);
  }
  .shelf:hover {
    background: var(--side-over);
    color: var(--ink);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px 8px;
    border-top: 1px solid var(--side-line);
  }
</style>
