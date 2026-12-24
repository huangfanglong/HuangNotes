<!-- One row of the grid: its number, the frozen cells, and those that scroll. -->
<script lang="ts">
  import { cellName } from './address';
  import { COLUMN, HEAD, ROW } from './geometry';
  import type { Drawn } from './line';
  import type { SheetView } from './view.svelte';

  let { view, row, id }: { view: SheetView; row: number; id: string } = $props();

  const frozen = $derived(view.line(row, view.frozenColumns));
  const line = $derived(view.line(row, view.drawnColumns));
  const active = $derived(view.selection.active.row === row ? view.selection.active.col : -1);
  const { left, right } = $derived(view.range);
  const chosen = $derived(row >= view.range.top && row <= view.range.bottom);

  function size(col: number): string | undefined {
    const width = view.edges[col + 1]! - view.edges[col]!;
    return width === COLUMN ? undefined : `${width}px`;
  }
</script>

{#snippet cells(list: Drawn[])}
  {#each list as cell (cell.col)}
    <div
      role="gridcell"
      id={cell.col === active ? `${id}-${cellName(row, cell.col)}` : undefined}
      aria-colindex={cell.col + 1}
      aria-selected={chosen && cell.col >= left && cell.col <= right}
      class="cell {cell.look}"
      style:width={size(cell.col)}
    >
      {#if cell.over}<span style:margin-right="{-cell.over}px">{cell.text}</span>{:else}{cell.text}{/if}
    </div>
  {/each}
{/snippet}

<div class="row" role="row" aria-rowindex={row + 1} style:top="{HEAD + row * ROW}px">
  <div class={['pinned', { frozen: view.pinnedColumns }]}>
    <div role="rowheader" class={['number', { chosen, whole: chosen && view.wholeRows }]}>{row + 1}</div>
    {@render cells(frozen.cells)}
  </div>
  {@render cells(line.cells)}
  {#if line.tail}
    <span class={['tail', line.tail.look]} aria-hidden="true" style:left="{view.head + view.edges[line.tail.col]!}px" style:width="{line.tail.width}px">
      {line.tail.text}
    </span>
  {/if}
</div>

<style>
  .row {
    position: absolute;
    left: 0;
    display: flex;
    width: 100%;
    height: var(--row);
  }
  .pinned {
    position: sticky;
    left: 0;
    z-index: 3;
    display: flex;
    flex: none;
    background: var(--page);
  }
  .frozen::after {
    content: '';
    position: absolute;
    inset: 0 0 0 auto;
    width: 1px;
    background: var(--line-strong);
  }
  .pinned + .cell {
    margin-left: var(--gap);
  }
  .cell,
  .number {
    flex: none;
    height: var(--row);
    border: 0 solid var(--line);
    border-width: 0 1px 1px 0;
    white-space: pre;
    overflow: hidden;
  }
  .cell {
    width: var(--column);
    padding: 0 var(--pad);
    background: var(--fill, var(--page));
    font-variant-numeric: tabular-nums;
  }
  .cell[aria-selected='true']:not([id]) {
    background: color-mix(in oklch, var(--fill, var(--tint)) 50%, var(--tint));
  }
  .right {
    text-align: right;
  }
  .center {
    text-align: center;
  }
  .bold {
    font-weight: 640;
  }
  .error {
    color: var(--bad);
  }
  .fill-1 {
    --fill: var(--mark-1);
  }
  .fill-2 {
    --fill: var(--mark-2);
  }
  .fill-3 {
    --fill: var(--mark-3);
  }
  .fill-4 {
    --fill: var(--mark-4);
  }
  /* Text runs on over empty neighbours, and the lines between them give way. */
  .runs {
    z-index: 1;
    overflow: visible;
  }
  .runs span {
    display: block;
    overflow: hidden;
  }
  .open {
    border-right-color: transparent;
  }
  .tail {
    position: absolute;
    top: 0;
    z-index: 1;
    padding: 0 var(--pad);
    white-space: pre;
    overflow: hidden;
    pointer-events: none;
  }
  .number {
    width: var(--head);
    background: var(--panel);
    font-size: var(--t-1);
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: var(--ink-3);
    cursor: default;
  }
  .number.chosen {
    background: var(--well);
    color: var(--ink);
  }
  .number.whole {
    background: var(--tint);
    color: var(--accent);
    font-weight: 600;
  }
</style>
