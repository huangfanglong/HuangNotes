<script lang="ts">
  import { NOTE_ICONS } from '../../lib/icons';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Icon from '../../lib/ui/Icon.svelte';

  let { now, done, onclose }: { now: string | null; done: (icon: string | null) => unknown; onclose: () => void } = $props();

  function choose(icon: string | null) {
    onclose();
    void done(icon);
  }
</script>

<Dialog title="Icon" width={440} {onclose}>
  <div class="grid">
    {#each NOTE_ICONS as name (name)}
      <button type="button" class={{ now: name === now }} aria-label={name.replaceAll('-', ' ')} onclick={() => choose(name)}><Icon {name} size={21} /></button>
    {/each}
  </div>
  {#snippet actions()}
    <Button onclick={() => choose(null)}>No icon</Button>
  {/snippet}
</Dialog>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    gap: 2px;
  }
  button {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    border-radius: var(--r-2);
    color: var(--ink-2);
  }
  button:hover {
    background: var(--tint);
    color: var(--ink);
  }
  .now {
    background: var(--tint);
    color: var(--accent);
    outline: 1.5px solid var(--accent);
  }
</style>
