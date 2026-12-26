<!-- The list of fonts that texts have, in the panel of the drawing tool. -->
<script lang="ts" module>
  /** What the tool gives to its own list, which this one replaces. */
  export interface Given {
    isOpened: boolean;
    selectedFontFamily: FontId | null;
    onSelect: (id: FontId) => void;
    onHover: (id: FontId) => void;
    onLeave: () => void;
    onPopupChange: (open: boolean) => void;
  }
</script>

<script lang="ts">
  import { substitute, type Face } from '../faces';
  import FaceField from '../ui/FaceField.svelte';
  import type { FontId, SketchFonts } from './fonts';

  let { fonts }: { fonts: SketchFonts } = $props();

  let given = $state.raw<Given>();
  let field = $state<FaceField>();
  let chosen = false;
  /** Counts what was looked at, because a font can take a moment to load. */
  let looks = 0;

  const id = $derived(given?.selectedFontFamily ?? null);
  // Asked for again each time, because its files may have been found meanwhile.
  const face = $derived(given && id !== null ? fonts.face(id) : null);

  export function update(next: Given) {
    // The tool has a key for it.
    const asked = next.isOpened && !given?.isOpened;
    given = next;
    if (asked) field?.show();
  }

  async function bring(next: Face, then: (id: FontId) => void) {
    const look = ++looks;
    const id = fonts.add(next);
    await fonts.ready(id);
    if (look === looks) then(id);
  }

  function ontry(next: Face | null) {
    // It closes after a choice, too.
    if (chosen) return;
    if (next) return void bring(next, (id) => given!.onHover(id));
    looks++;
    given!.onLeave();
  }

  function onchoose(next: Face) {
    chosen = true;
    void bring(next, (id) => given!.onSelect(id));
  }

  function onopen(open: boolean) {
    if (open) chosen = false;
    if (!chosen) given!.onPopupChange(open);
  }

  /** The tool would let go of what is selected. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') event.stopPropagation();
  }
</script>

<!-- The classes tell the tool that a text which is being written isn't finished yet. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="properties-content" {onkeydown}>
  <FaceField bind:this={field} {face} label="Font family" more={fonts.own} class="properties-trigger" {ontry} {onchoose} {onopen} />
  {#if typeof id === 'string' && face && typeof face === 'object' && !face.files.length}
    <p>It can't be copied. Devices without it show {substitute(face).name}.</p>
  {/if}
</div>

<style>
  /* The tool looks at what was clicked, not at what that lies in. */
  div :global(.properties-trigger > *) {
    pointer-events: none;
  }
  /* The tool marks every field, but this one always has the focus. */
  div :global(input:focus-visible) {
    box-shadow: none;
  }
  p {
    margin: 6px 0 0;
    font-size: var(--t-1);
    line-height: 1.4;
    color: var(--ink-3);
    text-wrap: pretty;
  }
</style>
