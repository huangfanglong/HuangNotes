<script lang="ts">
  import { tooltip } from './tip.svelte';

  let width = $state(0);
  const left = $derived(Math.max(6, Math.min(tooltip.x - width / 2, innerWidth - width - 6)));
</script>

{#if tooltip.shown}
  <div
    role="tooltip"
    bind:clientWidth={width}
    style:left="{left}px"
    style:top={tooltip.above ? undefined : `${tooltip.y + 6}px`}
    style:bottom={tooltip.above ? `${innerHeight - tooltip.y + 6}px` : undefined}
  >
    {tooltip.text}{#if tooltip.keys}<kbd>{tooltip.keys}</kbd>{/if}
  </div>
{/if}

<style>
  div {
    position: fixed;
    z-index: 100;
    max-width: 320px;
    padding: 5px 9px;
    border-radius: var(--r-2);
    background: var(--ink);
    color: var(--page);
    font-size: var(--t-2);
    pointer-events: none;
    white-space: pre-line;
  }
  kbd {
    margin-left: 9px;
    font: inherit;
    opacity: 0.72;
  }
</style>
