<!-- What can be chosen for a frame, in the panel of the drawing tool. -->
<script lang="ts">
  import Toggle from '../ui/Toggle.svelte';
  import type { FrameChange } from './frames';

  interface Now {
    width: number;
    /** Nothing for a frame that is still to be drawn. */
    fit: boolean | null;
    change: (part: FrameChange, done: boolean) => void;
  }
  let now = $state.raw<Now>();
  export function update(next: Now) {
    now = next;
  }

  const [MIN, MAX] = [1, 20];
  const id = $props.id();
  const along = $derived(((now?.width ?? MIN) - MIN) / (MAX - MIN));
</script>

{#if now}
  {const { width, fit, change } = $derived(now)}
  <!-- The classes give it the looks of the tool's own slider for opacity. -->
  <label class="control-label" for={id}>Stroke width</label>
  <div class="range-wrapper" style:--along={along}>
    <input
      {id}
      class="range-input"
      type="range"
      min={MIN}
      max={MAX}
      value={width}
      oninput={(e) => change({ width: Number(e.currentTarget.value) }, false)}
      onchange={(e) => change({ width: Number(e.currentTarget.value) }, true)}
    />
    <output class="value-bubble" for={id}>{width}</output>
  </div>
  {#if fit !== null}
    <div class="fit"><Toggle checked={fit} label="Fit to contents" onchange={(on) => change({ fit: on }, true)} /></div>
  {/if}
{/if}

<style>
  /* Below the middle of the handle, which is 15 pixels wide. */
  output {
    left: calc(7.5px + var(--along) * (100% - 15px));
  }
  .fit {
    margin-top: 4px;
    font-size: var(--t-1);
  }
</style>
