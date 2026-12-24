<script lang="ts">
  import { noteIcon } from '../lib/icons';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { Found } from '../lib/types';
  import Icon from '../lib/ui/Icon.svelte';

  let { found, query }: { found: Found[]; query: string } = $props();

  function open(item: Found, event: MouseEvent) {
    const word = item.excerpt.find((piece) => piece.hit)?.text;
    workspace.open(item.id, { beside: event.ctrlKey || event.metaKey, jump: item.kind === 'text' ? word : undefined });
  }

  function onkeydown(event: KeyboardEvent) {
    const step = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[event.key] as
      | 'nextElementSibling'
      | 'previousElementSibling'
      | undefined;
    if (!step) return;
    event.preventDefault();
    const next = (event.target as HTMLElement)[step] as HTMLElement | null;
    if (next) next.focus();
    else if (event.key === 'ArrowUp') document.querySelector<HTMLElement>('nav input[type="search"]')?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="results" data-results {onkeydown}>
  {#each found as item (item.id)}
    <button type="button" class={{ current: workspace.noteId === item.id }} onclick={(e) => open(item, e)}>
      <span class="title">
        {#if noteIcon(item)}<Icon name={noteIcon(item)!} size={15} />{/if}
        {item.title || 'Untitled'}
      </span>
      {#if item.path.length}<span class="path">{item.path.map((c) => c.title || 'Protected note').join(' / ')}</span>{/if}
      {#if item.excerpt.length}
        <span class="excerpt">{#each item.excerpt as piece, i (i)}{#if piece.hit}<mark>{piece.text}</mark>{:else}{piece.text}{/if}{/each}</span>
      {/if}
    </button>
  {:else}
    <p>Nothing contains “{query.trim()}”. Put words in quotes to find an exact phrase, or write tag:name for a tag.</p>
  {/each}
</div>

<style>
  .results {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 8px 24px;
  }
  button {
    display: grid;
    gap: 2px;
    width: 100%;
    padding: 8px 10px 9px;
    border-radius: var(--r-1);
    text-align: left;
    content-visibility: auto;
    contain-intrinsic-height: 88px;
  }
  button:hover {
    background: var(--side-over);
  }
  button.current {
    background: var(--label);
    color: var(--ink);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--t-1);
    color: var(--ink-2);
  }
  .excerpt {
    display: -webkit-box;
    overflow: hidden;
    font-size: var(--t-2);
    line-height: 1.45;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  .current .path {
    color: inherit;
  }
  mark {
    background: none;
    color: inherit;
    font-weight: 700;
    text-decoration: underline;
    text-decoration-thickness: 2px;
    text-underline-offset: 2px;
  }
  p {
    padding: 10px;
    font-size: var(--t-2);
    line-height: 1.55;
    color: var(--ink-2);
    text-wrap: pretty;
  }
</style>
