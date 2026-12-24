<script lang="ts">
  import IconButton from '../../ui/IconButton.svelte';
  import { tip } from '../../ui/tip.svelte';
  import Bar from './Bar.svelte';
  import { LARGEST, SMALLEST } from './view';
  import type { Viewport } from './viewport.svelte';
  import WordButton from './WordButton.svelte';

  let { viewport }: { viewport: Viewport } = $props();
  const k = $derived(viewport.view.k);
  const percent = $derived(Math.round(k * 100));
</script>

<Bar label="Zoom">
  <IconButton icon="minus" label="Zoom out" shortcut="Mod+-" disabled={k <= SMALLEST} onclick={() => viewport.zoom(0.8)} />
  <WordButton class="numeral" aria-label="{percent} percent. Back to actual size." {@attach tip('Actual size')} onclick={() => viewport.zoomTo(1)}>
    {percent}%
  </WordButton>
  <IconButton icon="plus" label="Zoom in" shortcut="Mod+=" disabled={k >= LARGEST} onclick={() => viewport.zoom(1.25)} />
  <IconButton icon="frame-corners" label="Show everything" shortcut="Mod+0" onclick={() => viewport.fit()} />
</Bar>
