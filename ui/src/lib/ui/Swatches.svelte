<script lang="ts" generics="T extends string">
  import Icon from './Icon.svelte';
  import { tip } from './tip.svelte';

  interface Props {
    label: string;
    /** Which colours these are: `accent` for the interface, `cloth` for covers. */
    kind: 'accent' | 'cloth';
    names: Record<T, string>;
    value: string | undefined;
    onchoose: (value: T) => void;
  }
  let { label, kind, names, value, onchoose }: Props = $props();
</script>

<div role="radiogroup" aria-label={label}>
  {#each Object.entries(names) as [T, string][] as [name, title] (name)}
    <button
      type="button"
      role="radio"
      class={kind}
      aria-checked={value === name}
      aria-label={title}
      data-accent={kind === 'accent' ? name : undefined}
      data-cloth={kind === 'cloth' ? name : undefined}
      onclick={() => onchoose(name)}
      {@attach tip(title)}
    >
      {#if value === name}<Icon name="check" size={15} />{/if}
    </button>
  {/each}
</div>

<style>
  div {
    display: flex;
    flex-wrap: wrap;
    gap: 9px;
  }
  button {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
  }
  .accent {
    background: var(--solid);
    color: var(--solid-ink);
  }
  .cloth {
    border-radius: var(--r-1);
    background: var(--cloth);
    color: var(--cloth-ink);
  }
  button[aria-checked='true'] {
    outline: 1.5px solid var(--ink-2);
    outline-offset: 2px;
  }
</style>
