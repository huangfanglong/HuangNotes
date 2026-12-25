<script lang="ts">
  import type { Snippet } from 'svelte';
  import { substitute } from '../faces';
  import { RANGES, type Look, type OwnLook } from '../look';
  import FaceField from './FaceField.svelte';
  import IconButton from './IconButton.svelte';
  import Toggle from './Toggle.svelte';

  interface Props {
    look: Look;
    /** What the note has chosen itself. Each can go back to what is usual. */
    own?: OwnLook;
    /** Another way to choose how paragraphs are told apart. */
    paragraphs?: Snippet;
    /** Shows a change that isn't made yet. */
    ontry: (part: Partial<Look> | null) => void;
    onset: (part: { [K in keyof Look]?: Look[K] | undefined }) => void;
  }
  let { look, own, paragraphs, ontry, onset }: Props = $props();

  const id = $props.id();

  function set(part: Partial<Look>) {
    onset(part);
    ontry(null);
  }
</script>

{#snippet back(name: keyof Look, what: string)}
  {#if own?.[name] !== undefined}
    <span class="back"><IconButton icon="arrow-counter-clockwise" size={14} label="{what}: back to the default" onclick={() => onset({ [name]: undefined })} /></span>
  {/if}
{/snippet}

{#snippet range(name: 'size' | 'leading' | 'measure', label: string)}
  {const [min, max, step] = $derived(RANGES[name])}
  <div class="range">
    <span class="top"><label for="{id}-{name}">{label}</label>{@render back(name, label)}</span>
    <input
      id="{id}-{name}"
      type="range"
      {min}
      {max}
      {step}
      value={look[name]}
      oninput={(e) => ontry({ [name]: Number(e.currentTarget.value) })}
      onchange={(e) => set({ [name]: Number(e.currentTarget.value) })}
    />
    <output class="numeral" for="{id}-{name}">{name === 'leading' ? look.leading.toFixed(2) : look[name]}</output>
  </div>
{/snippet}

<div class="fields">
  <div>
    <span class="top"><span>Typeface</span>{@render back('face', 'Typeface')}</span>
    <FaceField face={look.face} label="Typeface" ontry={(face) => ontry(face && { face })} onchoose={(face) => onset({ face })} />
    {#if typeof look.face !== 'string'}
      <p>
        {#if look.face.files.length}
          {look.face.name} is stored with your notes and encrypted when they sync, so your other devices show it too.
        {:else}
          {look.face.name} can't be copied, so it stays on this computer. Devices without it show {substitute(look.face).name} instead.
        {/if}
      </p>
    {/if}
  </div>
  {@render range('size', 'Size')}
  {@render range('leading', 'Space between lines')}
  {@render range('measure', 'Characters in a line')}
  {#if paragraphs}
    {@render paragraphs()}
  {:else}
    <div>
      <span class="top"><label for="{id}-paragraphs">Paragraphs</label>{@render back('paragraphs', 'Paragraphs')}</span>
      <select
        id="{id}-paragraphs"
        value={look.paragraphs}
        onchange={(e) => set({ paragraphs: e.currentTarget.value as Look['paragraphs'] })}
      >
        <option value="space">Space between them</option>
        <option value="indent">First line indented</option>
      </select>
    </div>
  {/if}
  <div class="toggle">
    <Toggle checked={look.justify} label="Straight right edge" onchange={(justify) => set({ justify })} />
    {@render back('justify', 'Right edge')}
  </div>
</div>

<style>
  .fields {
    display: grid;
    gap: 16px;
    container-type: inline-size;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 5px;
    font-size: var(--t-2);
    font-weight: 560;
  }
  /* Takes no height, so that nothing moves when it appears. */
  .back {
    display: flex;
    align-items: center;
    height: 0;
  }
  .back :global(button) {
    width: 22px;
    height: 22px;
  }
  .toggle {
    position: relative;
  }
  .toggle .back {
    position: absolute;
    top: 50%;
    right: 42px;
  }
  p {
    margin-top: 7px;
    font-size: var(--t-2);
    color: var(--ink-3);
    text-wrap: pretty;
  }
  .range {
    display: grid;
    grid-template-columns: 150px 1fr 40px;
    align-items: center;
    gap: 14px;
  }
  .range .top {
    margin: 0;
  }
  input {
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
  }
  output {
    font-size: var(--t-2);
    text-align: right;
    color: var(--ink-2);
  }
  /* Beside the text there is less room, and the slider takes the whole width. */
  @container (max-width: 420px) {
    .range {
      grid-template-columns: 1fr auto;
      gap: 5px;
    }
    .range input {
      grid-area: 2 / 1 / 3 / 3;
    }
  }
  select {
    width: 100%;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
  }
</style>
