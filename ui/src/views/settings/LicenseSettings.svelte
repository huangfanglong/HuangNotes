<script lang="ts">
  import { call } from '../../lib/api';
  import StaticDoc from '../../lib/editor/StaticDoc.svelte';
  import { lookStyle } from '../../lib/look';
  import { settings } from '../../lib/state/settings.svelte';
  import { attempt } from '../../lib/state/toasts.svelte';
  import type { DocNode } from '../../lib/types';

  /** The parts by others are shown instead of the license. */
  let parts = $state(false);
  let doc = $state.raw<DocNode | null>(null);
  $effect(() => {
    const wanted = parts;
    doc = null;
    void attempt(() => call<DocNode>('license.text', { parts: wanted })).then((found) => {
      if (found && wanted === parts) doc = found;
    });
  });
  const look = $derived({ ...settings.look(false), size: 15, measure: 'full' as const, justify: false });
  const choices = [
    { label: 'The license', of: false },
    { label: 'Parts by others', of: true },
  ];
</script>

<div class="rows">
  <p class="prose">Copyright © 2026 Huang Fang Long</p>
  <p class="prose">
    HuangNotes is free software under the GNU Affero General Public License, version 3. You may use it for anything, change it and pass it
    on, also for money. If you give others a changed version, or let them use one over a network, they must be able to get its code under
    the same license. There is no warranty.
  </p>
  <p class="prose">This is about the app only. What you write with it is yours.</p>
  <div class="which" role="radiogroup" aria-label="What to read">
    {#each choices as { label, of } (label)}
      <button type="button" role="radio" aria-checked={parts === of} onclick={() => (parts = of)}>{label}</button>
    {/each}
  </div>
  {#if doc}
    <div class="manuscript text" style={lookStyle(look)} data-paragraphs={look.paragraphs} lang="en"><StaticDoc node={doc} /></div>
  {/if}
</div>

<style>
  .which {
    display: flex;
    justify-self: start;
    gap: 2px;
    padding: 2px;
    border-radius: var(--r-2);
    background: var(--well);
  }
  .which button {
    height: 28px;
    padding: 0 12px;
    border-radius: var(--r-1);
    font-size: var(--t-2);
    color: var(--ink-2);
  }
  .which button:hover {
    background: var(--side-over);
  }
  .which button[aria-checked='true'] {
    background: var(--label);
    color: var(--ink);
    font-weight: 500;
  }
  .text {
    min-width: 0;
    user-select: text;
  }
  .rows .text > :global(:first-child) {
    margin-top: 0;
  }
  .text :global(:is(pre, table)) {
    overflow-x: auto;
  }
</style>
