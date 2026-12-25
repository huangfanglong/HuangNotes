<script lang="ts">
  import { frame, offersLayouts } from '../lib/frame.svelte';

  $effect(() => void frame.watch());
</script>

<!-- Drawn like those of Windows 11: ten pixels wide, with a line of one. -->
{#snippet sign(path: string)}
  <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden="true"><path d={path} /></svg>
{/snippet}

<div class="buttons">
  <button type="button" aria-label="Minimise" onclick={frame.minimize}>{@render sign('M0 5.5h10')}</button>
  <button
    type="button"
    aria-label={frame.maximized ? 'Restore the size' : 'Maximise'}
    class={frame.pointer}
    onclick={frame.toggle}
    {@attach offersLayouts}
  >
    {#if frame.maximized}
      {@render sign('M2.5 2.5v-.5a1.5 1.5 0 0 1 1.5-1.5h4a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1-1.5 1.5h-.5M1.5 2.5h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z')}
    {:else}
      {@render sign('M1.5.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1z')}
    {/if}
  </button>
  <button type="button" class="close" aria-label="Close" onclick={frame.close}>{@render sign('M.5.5l9 9M9.5.5l-9 9')}</button>
</div>

<style>
  .buttons {
    display: flex;
    flex: none;
    height: 100%;
  }
  button {
    display: grid;
    place-items: center;
    width: 46px;
    color: var(--ink-2);
    transition:
      background var(--quick),
      color var(--quick);
  }
  button:is(:hover, .over) {
    background: var(--side-over);
    color: var(--ink);
  }
  button:is(:active, .down) {
    background: var(--side-line);
  }
  .close:hover {
    background: var(--leave);
    color: var(--leave-ink);
  }
  .close:active {
    background: color-mix(in oklab, var(--leave) 85%, var(--side));
  }
</style>
