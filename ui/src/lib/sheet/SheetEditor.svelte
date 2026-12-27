<!--
  @component
  A note that is a sheet. `content` is read at the start and again when
  `version` changes. `onedit` gets a function that gives the content to save.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { DocNode } from '../types';
  import SheetBar from './SheetBar.svelte';
  import SheetGrid from './SheetGrid.svelte';
  import SheetStatus from './SheetStatus.svelte';
  import { SheetView } from './view.svelte';

  interface Props {
    content: DocNode;
    version: number;
    readonly: boolean;
    /** Misspelled words are marked. */
    spelling: boolean;
    onedit: (read: () => DocNode) => void;
  }
  let { content, version, readonly, spelling, onedit }: Props = $props();

  const id = $props.id();
  const view = untrack(() => new SheetView(content, readonly, (read) => onedit(read)));

  let seen = untrack(() => version);
  $effect.pre(() => {
    view.readonly = readonly;
    view.spelling = spelling;
    if (version === seen) return;
    seen = version;
    untrack(() => view.load(content));
  });

  onDestroy(() => view.entry.finish());
</script>

<svelte:window onfocus={() => view.newDay()} />

<!-- The title above gives the focus to the first thing here that takes it. That should be the grid. -->
<div class="sheet" role="group" aria-label="Sheet" tabindex="-1" onfocus={(e) => e.target === e.currentTarget && view.hands.focus()}>
  <SheetBar {view} {id} />
  <SheetGrid {view} {id} />
  <SheetStatus {view} />
</div>

<style>
  .sheet {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    outline: none;
    background: var(--page);
  }
</style>
