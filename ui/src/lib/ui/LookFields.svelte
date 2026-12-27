<script lang="ts">
  import type { Snippet } from 'svelte';
  import { substitute } from '../faces';
  import { RANGES, textWidth, widest, type Look, type OwnLook } from '../look';
  import FaceField from './FaceField.svelte';
  import IconButton from './IconButton.svelte';
  import Toggle from './Toggle.svelte';

  interface Props {
    look: Look;
    /** What the note has chosen itself. Each can go back to what is usual. */
    own?: OwnLook;
    /** Another way to choose how paragraphs are told apart. */
    paragraphs?: Snippet;
    /** There is no text here to see the page width by, so it is drawn. */
    drawing?: boolean;
    /** Shows a change that isn't made yet. */
    ontry: (part: Partial<Look> | null) => void;
    onset: (part: { [K in keyof Look]?: Look[K] | undefined }) => void;
  }
  let { look, own, paragraphs, drawing = false, ontry, onset }: Props = $props();

  const id = $props.id();
  type Slider = 'size' | 'leading' | 'measure';

  let root = $state<HTMLElement>();
  /** How wide the page is now, in pixels. */
  let page = $state(1000);
  $effect(() => {
    const section = root?.closest('section');
    if (!section) return;
    const watch = new ResizeObserver(() => (page = section.clientWidth));
    watch.observe(section);
    return () => watch.disconnect();
  });
  /** Where the slider for the width ends: a line can't have more characters here. */
  const most = $derived(Math.max(RANGES.measure[0] + 1, widest(page, look)));
  const width = $derived(
    look.measure === 'full'
      ? { at: most, text: 'Full' }
      : { at: Math.min(look.measure, most), text: `${look.measure} characters` },
  );

  function set(part: Partial<Look>) {
    onset(part);
    ontry(null);
  }

  const read = (name: Slider, at: number): Partial<Look> => ({ [name]: name === 'measure' && at >= most ? 'full' : at });
</script>

{#snippet back(name: keyof Look, what: string)}
  {#if own?.[name] !== undefined}
    <span class="back"><IconButton icon="arrow-counter-clockwise" size={14} label="{what}: back to the default" onclick={() => onset({ [name]: undefined })} /></span>
  {/if}
{/snippet}

{#snippet range(name: Slider, label: string, max: number, value: number, text: string)}
  {const [min, , step] = $derived(RANGES[name])}
  <div class="range">
    <span class="top"><label for="{id}-{name}">{label}</label>{@render back(name, label)}</span>
    <input
      id="{id}-{name}"
      type="range"
      {min}
      {max}
      {step}
      {value}
      aria-valuetext={text}
      oninput={(e) => ontry(read(name, Number(e.currentTarget.value)))}
      onchange={(e) => set(read(name, Number(e.currentTarget.value)))}
    />
    <output class="numeral" for="{id}-{name}">{text}</output>
  </div>
{/snippet}

<div bind:this={root} class="fields">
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
  {@render range('size', 'Size', RANGES.size[1], look.size, String(look.size))}
  {@render range('leading', 'Space between lines', RANGES.leading[1], look.leading, look.leading.toFixed(2))}
  <div>
    {@render range('measure', 'Page width', most, width.at, width.text)}
    {#if drawing}
      <div class="page" aria-hidden="true"><span style:width="{(textWidth(page, look) / page) * 100}%"><i></i><i></i><i></i></span></div>
    {/if}
  </div>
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
  <!-- The page of the settings has it among what happens while typing. -->
  {#if own}
    <div class="toggle">
      <Toggle checked={look.spelling} label="Check spelling" onchange={(spelling) => set({ spelling })} />
      {@render back('spelling', 'Spelling')}
    </div>
  {/if}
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
    grid-template-columns: 150px 1fr 92px;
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
  /* The page in small, with the end of a paragraph on it. */
  .page {
    height: 42px;
    margin-top: 9px;
    padding-top: 11px;
    border: 1px solid var(--line);
    border-radius: var(--r-2);
  }
  .page span {
    display: grid;
    gap: 5px;
    margin: 0 auto;
  }
  i {
    height: 3px;
    border-radius: 2px;
    background: var(--line-strong);
  }
  i:last-child {
    width: 62%;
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
