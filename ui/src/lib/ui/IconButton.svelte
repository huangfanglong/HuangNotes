<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import { keys, tip } from './tip.svelte';

  interface Props extends HTMLButtonAttributes {
    icon: string;
    label: string;
    shortcut?: string;
    size?: number;
    on?: boolean;
    /** Where its name appears. */
    side?: 'below' | 'right';
  }
  let { icon, label, shortcut, size = 18, on, side = 'below', ...rest }: Props = $props();
</script>

<button
  type="button"
  aria-label={label}
  aria-pressed={on}
  class={{ on }}
  {@attach tip(label, shortcut && keys(shortcut), side === 'right')}
  {...rest}
>
  <Icon name={icon} {size} />
</button>

<style>
  button {
    display: inline-grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: var(--r-2);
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
  button:disabled {
    opacity: 0.38;
    background: none;
  }
  :global([data-shell]) button:hover:not(:disabled) {
    background: var(--side-over);
    color: var(--ink);
  }
  :global([data-shell]) button.on {
    background: var(--label) !important;
    color: var(--ink);
  }
</style>
