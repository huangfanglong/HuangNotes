<script lang="ts">
  import { noteIcon } from '../icons';
  import type { GraphNode } from '../types';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { plural } from '../words';
  import { KINDS, nameOf } from './board/names';
  import { wording, type Connection } from './connections';

  interface Props {
    note: GraphNode;
    connections: Connection[];
    /** It stands at the edge, so more may be connected to it. */
    outermost: boolean;
    onpick: (id: string) => void;
    onopen: (beside: boolean) => void;
    oncentre: () => void;
    onclose: () => void;
  }
  let { note, connections, outermost, onpick, onopen, oncentre, onclose }: Props = $props();

  const ICONS = { relation: 'graph', link: 'link-simple', inside: 'tree-structure' };
</script>

<section aria-label={nameOf(note)}>
  <header>
    <Icon name={note.locked ? 'lock-simple' : (noteIcon(note) ?? 'file-text')} />
    <h2>{nameOf(note)}</h2>
    <IconButton icon="x" label="Close" onclick={onclose} />
  </header>
  <p class="numeral">{[KINDS[note.kind], note.words ? plural(note.words, 'word') : ''].filter(Boolean).join(', ')}</p>
  {#if connections.length}
    <ul>
      {#each connections as one (one.key + one.outgoing)}
        {const { before, after } = $derived(wording(one))}
        <li>
          <button type="button" onclick={() => onpick(one.other.id)}>
            <Icon name={ICONS[one.kind]} size={14} />
            {#if before}<span>{before}</span>{/if}
            <strong>{nameOf(one.other)}</strong>
            {#if after}<span>{after}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if outermost}<p>Centre here to see what else it is connected to.</p>{/if}
  <footer>
    <Button onclick={() => onopen(false)}>Open</Button>
    <Button onclick={() => onopen(true)}>Open beside</Button>
    {#if note.depth}<Button onclick={oncentre}>Centre here</Button>{/if}
  </footer>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 6px 0 14px;
  }
  header > :global(svg) {
    color: var(--ink-2);
  }
  h2 {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    font-size: var(--t-4);
  }
  p {
    padding: 0 14px 10px;
    font-size: var(--t-2);
    color: var(--ink-3);
    text-wrap: pretty;
  }
  ul {
    overflow-y: auto;
    padding: 5px;
    border-top: 1px solid var(--line);
  }
  ul + p {
    padding-top: 6px;
  }
  li button {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: 28px;
    padding: 2px 9px;
    border-radius: var(--r-2);
    text-align: left;
    white-space: nowrap;
  }
  li button:hover {
    background: var(--well);
  }
  li :global(svg) {
    color: var(--ink-3);
  }
  span,
  strong {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  span {
    max-width: 60%;
    flex: none;
    color: var(--ink-2);
  }
  strong {
    font-weight: 540;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 9px 10px 10px;
    border-top: 1px solid var(--line);
  }
  footer > :global(button) {
    flex: 1;
    padding: 0 10px;
  }
</style>
