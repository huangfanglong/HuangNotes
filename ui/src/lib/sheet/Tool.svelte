<!-- A button of the bar that shows something other than an icon of the set. It looks like IconButton. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { tip } from '../ui/tip.svelte';

  interface Props extends HTMLButtonAttributes {
    label: string;
    on?: boolean;
    children: Snippet;
  }
  let { label, on, children, ...rest }: Props = $props();
</script>

<button type="button" aria-label={label} aria-pressed={on} class={{ on }} {@attach tip(label)} {...rest}>
  {@render children()}
</button>

<style>
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 26px;
    height: 30px;
    flex: none;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    color: var(--ink-2);
    transition:
      background var(--quick),
      color var(--quick);
  }
  button:hover {
    background: var(--well);
    color: var(--ink);
  }
  button.on {
    background: var(--tint);
    color: var(--accent);
  }
</style>
