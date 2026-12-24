<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Props extends HTMLButtonAttributes {
    kind?: 'solid' | 'plain' | 'danger';
    icon?: string;
    busy?: boolean;
    children: Snippet;
  }
  let { kind = 'plain', icon, busy = false, children, disabled, ...rest }: Props = $props();
</script>

<button type="button" class={kind} disabled={disabled || busy} aria-busy={busy} {...rest}>
  {#if icon}<Icon name={icon} size={17} />{/if}
  <span>{@render children()}</span>
</button>

<style>
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-height: 34px;
    padding: 0 14px;
    border: 1px solid transparent;
    border-radius: var(--r-2);
    font-size: var(--t-3);
    font-weight: 560;
    white-space: nowrap;
    transition: background var(--quick);
  }
  .plain {
    border-color: var(--line-strong);
    background: var(--page);
  }
  .plain:hover {
    background: var(--panel);
  }
  .plain:active {
    background: var(--well);
  }
  .solid {
    background: var(--solid);
    color: var(--solid-ink);
  }
  .solid:hover {
    background: var(--solid-over);
  }
  .danger {
    border-color: var(--bad);
    color: var(--bad);
    background: var(--page);
  }
  .danger:hover {
    background: var(--bad-tint);
  }
  button:disabled {
    opacity: 0.5;
  }
  button[aria-busy='true'] {
    cursor: progress;
  }
</style>
