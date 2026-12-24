<!-- The line below the grid: why a cell shows an error, and what the selected cells add up to. -->
<script lang="ts">
  import { number } from '../words';
  import { isCell } from './address';
  import { showFigure } from './format';
  import { totals } from './totals';
  import { CellError } from './values';
  import type { SheetView } from './view.svelte';

  let { view }: { view: SheetView } = $props();

  const error = $derived.by(() => {
    void view.revision;
    const { row, col } = view.selection.active;
    const value = view.entry.open ? null : view.sheet.value(row, col);
    return value instanceof CellError ? value : null;
  });
  const sums = $derived.by(() => {
    void view.revision;
    return isCell(view.range) ? null : totals(view.sheet, view.range);
  });
</script>

<div class="status">
  <p class="error" role="status">{#if error}<strong>{error.code}</strong> {error.reason}{/if}</p>
  {#if sums?.count}
    <dl class="numeral">
      <div><dt>Count</dt><dd>{number(sums.count)}</dd></div>
      {#if sums.numbers}
        <div><dt>Sum</dt><dd>{showFigure(sums.sum)}</dd></div>
        <div><dt>Average</dt><dd>{showFigure(sums.sum / sums.numbers)}</dd></div>
      {/if}
    </dl>
  {/if}
</div>

<style>
  .status {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    height: 28px;
    padding: 0 16px;
    border-top: 1px solid var(--line);
    font-size: var(--t-2);
    white-space: nowrap;
  }
  .error {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--ink-2);
  }
  strong {
    margin-right: 6px;
    font-weight: 600;
    color: var(--bad);
  }
  dl {
    display: flex;
    flex: none;
    gap: 18px;
  }
  dl div {
    display: flex;
    gap: 6px;
  }
  dt {
    color: var(--ink-3);
  }
</style>
