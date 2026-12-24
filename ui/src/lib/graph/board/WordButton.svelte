<!-- A button in a bar that says in words what it does. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from '../../ui/Icon.svelte';

  interface Props extends HTMLButtonAttributes {
    icon?: string;
    children: Snippet;
  }
  let { icon, children, ...rest }: Props = $props();
</script>

<button type="button" {...rest}>
  {#if icon}<Icon name={icon} size={17} />{/if}
  {@render children()}
</button>

<style>
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 46px;
    height: 30px;
    flex: none;
    padding: 0 9px;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    color: var(--ink-2);
    white-space: nowrap;
    transition:
      background var(--quick),
      color var(--quick);
  }
  button:hover {
    background: var(--well);
    color: var(--ink);
  }
  button:disabled {
    opacity: 0.38;
    background: none;
  }
</style>
