<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    help?: string;
    error?: string | null;
    hideLabel?: boolean;
    children: Snippet;
  }
  let { label, help, error, hideLabel = false, children }: Props = $props();
</script>

<label>
  <span class={hideLabel ? 'hidden-label' : 'name'}>{label}</span>
  {@render children()}
  {#if error}<span class="error" role="alert">{error}</span>{:else if help}<span class="help">{help}</span>{/if}
</label>

<style>
  label {
    display: grid;
    gap: 5px;
  }
  .name {
    font-size: var(--t-2);
    font-weight: 560;
  }
  .help {
    font-size: var(--t-2);
    color: var(--ink-3);
    text-wrap: pretty;
  }
  .error {
    font-size: var(--t-2);
    color: var(--bad);
  }
  label :global(:is(input:not([type='checkbox'], [type='range']), select, textarea)) {
    width: 100%;
    min-height: 34px;
    padding: 6px 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
  }
  label :global(textarea) {
    resize: vertical;
    line-height: 1.5;
  }
  label :global(:is(input, select, textarea):focus) {
    border-color: var(--accent);
    outline: 1px solid var(--accent);
    outline-offset: 0;
  }
  label :global(::placeholder) {
    color: var(--ink-3);
  }
</style>
