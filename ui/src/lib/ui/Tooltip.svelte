<script lang="ts">
  import { tooltip } from './tip.svelte';

  let width = $state(0);
  const { x, y, side } = $derived(tooltip);
  const left = $derived(side === 'right' ? x + 8 : Math.max(6, Math.min(x - width / 2, innerWidth - width - 6)));
</script>

{#if tooltip.shown}
  <div
    role="tooltip"
    class={side}
    bind:clientWidth={width}
    style:left="{left}px"
    style:top={side === 'above' ? undefined : `${side === 'right' ? y : y + 6}px`}
    style:bottom={side === 'above' ? `${innerHeight - y + 6}px` : undefined}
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
  .right {
    translate: 0 -50%;
  }
  kbd {
    margin-left: 9px;
    font: inherit;
    opacity: 0.72;
  }
</style>
