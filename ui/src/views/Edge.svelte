<script lang="ts" module>
  import type { OutlineRow } from '../lib/types';
  import { pages } from '../lib/words';

  export interface Block {
    row: OutlineRow;
    /** Printed pages, at least one. */
    pages: number;
    /** Share of the strip in percent. */
    share: number;
  }

  /** Divides the strip among chapters by length. `goal` in words leaves room for what is still to be written. */
  export function divide(rows: OutlineRow[], goal: number): { blocks: Block[]; pages: number; rest: number } {
    const blocks = rows.map((row) => ({ row, pages: Math.max(1, pages(row.words)), share: 0 }));
    const written = blocks.reduce((sum, b) => sum + b.pages, 0);
    const all = Math.max(written, pages(goal), 1);
    for (const block of blocks) block.share = (block.pages / all) * 100;
    return { blocks, pages: all, rest: ((all - written) / all) * 100 };
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { outlines, type Outline } from '../lib/state/outline.svelte';
  import { where, workspace, type Pane } from '../lib/state/workspace.svelte';
  import { statusLabel } from '../lib/ui/StatusMark.svelte';
  import { tip } from '../lib/ui/tip.svelte';
  import { plural } from '../lib/words';

  interface Props {
    book: string;
    current: string | null;
    goal?: number;
    tall?: boolean;
    /** In the reading view a chapter is scrolled to instead of opened. */
    pane?: Pane;
  }
  let { book, current, goal = 0, tall = false, pane }: Props = $props();

  let outline = $state.raw<Outline | null>(null);
  let width = $state(900);

  $effect(() => {
    const id = book;
    const used = untrack(() => outlines.use(id));
    outline = used;
    return () => outlines.release(used);
  });

  const strip = $derived(divide(outline?.manuscript ?? [], goal));
  /** One line for each page while there is room, otherwise for every few. */
  const step = $derived.by(() => {
    const page = width / strip.pages;
    const every = [1, 2, 5, 10, 25, 50, 100].find((n) => n * page >= 3.4) ?? 200;
    return page * every;
  });

  function open(row: OutlineRow, event: MouseEvent) {
    // The same book can be open for reading on two pages.
    const page = (event.currentTarget as HTMLElement).closest('section');
    if (pane) page?.querySelector(`[data-part="${row.id}"]`)?.scrollIntoView({ block: 'start' });
    else workspace.open(row.id, { where: where(event) });
  }
</script>

{#if strip.blocks.length}
  <!-- The manuscript seen from the side: a line for a page, a block for a chapter. -->
  <nav class={['edge', { tall }]} aria-label="Chapters of this book" bind:clientWidth={width} style:--step="{step}px">
    {#each strip.blocks as { row, share, pages } (row.id)}
      <button
        type="button"
        class={[row.status ?? 'none', { current: row.id === current, start: row.depth === 1 }]}
        style:flex-basis="{share}%"
        aria-label="{row.title || 'Untitled'}, {plural(row.words, 'word')}, {statusLabel(row.status)}"
        aria-current={row.id === current ? 'true' : undefined}
        onclick={(e) => open(row, e)}
        {@attach tip(`${row.title || 'Untitled'}\n${plural(row.words, 'word')}, ${plural(pages, 'page')}${row.status ? `, ${statusLabel(row.status).toLowerCase()}` : ''}`)}
      ></button>
    {/each}
    {#if strip.rest > 0}<span class="rest" style:flex-basis="{strip.rest}%"></span>{/if}
  </nav>
{/if}

<style>
  .edge {
    display: flex;
    flex: none;
    gap: 2px;
    align-items: flex-end;
    height: 13px;
    margin: 0 16px;
  }
  button {
    position: relative;
    min-width: 2px;
    height: 3px;
    flex-grow: 0;
    flex-shrink: 1;
    border-radius: 1px;
    background-color: color-mix(in oklab, var(--tone) var(--done, 10%), var(--page));
    --tone: var(--ink);
    transition: height var(--quick);
  }
  /* Darker as a chapter comes closer to done. */
  .draft {
    --done: 19%;
  }
  .revised {
    --done: 31%;
  }
  .final {
    --done: 46%;
  }
  .current {
    --tone: var(--accent);
    --done: 85%;
  }
  .edge:hover button {
    height: 9px;
  }
  .edge button:hover {
    height: 12px;
  }
  /* A larger target than what is drawn. */
  button::after {
    content: '';
    position: absolute;
    inset: -10px -1px -6px;
  }
  .rest {
    height: 3px;
    border-top: 1px dashed var(--line-strong);
  }

  /* On the page of the book it is large enough to show the pages. */
  .tall {
    height: 34px;
    margin: 0;
  }
  .tall button {
    height: 26px;
    --leaf: color-mix(in oklab, var(--ink) 11%, transparent);
    background-image: repeating-linear-gradient(to right, transparent 0 calc(var(--step) - 1px), var(--leaf) calc(var(--step) - 1px) var(--step));
  }
  .tall:hover button {
    height: 26px;
  }
  .tall button:hover {
    height: 34px;
  }
  .tall .rest {
    height: 26px;
    border: 1px dashed var(--line-strong);
    border-left: 0;
  }
  @media print {
    .edge {
      display: none;
    }
  }
</style>
