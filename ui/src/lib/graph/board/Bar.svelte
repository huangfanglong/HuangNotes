<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, children }: { label: string; children: Snippet } = $props();
</script>

<!-- A press on a button leaves the keyboard with the map. -->
<!-- svelte-ignore a11y_interactive_supports_focus -->
<div role="toolbar" aria-label={label} onmousedown={(e) => e.preventDefault()}>
  {@render children()}
</div>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
  }
  div > :global(hr) {
    width: 1px;
    height: 18px;
    margin: 0 4px;
    border: 0;
    background: var(--line);
  }
</style>
