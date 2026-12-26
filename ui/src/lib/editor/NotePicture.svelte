<script lang="ts">
  import { sketchPicture } from '../sketch/picture';
  import type { DocNode, Kind } from '../types';

  /** What a sheet, mind map or sketch looks like, without its tools. */
  interface Props {
    kind: Kind;
    content: DocNode;
    title: string;
    rows?: number;
  }
  let { kind, content, title, rows = 10 }: Props = $props();
</script>

{#snippet drawing(svg: string)}
  <!-- As an image an SVG can neither run scripts nor load anything. -->
  {#if svg}<img src="data:image/svg+xml;utf8,{encodeURIComponent(svg)}" alt={title} />{/if}
{/snippet}

{#if kind === 'sheet'}
  {#await import('../sheet/preview') then { sheetPreview }}
    <div class="scroll">
      <table>
        <tbody>
          {#each sheetPreview(content, rows, 8) as row, i (i)}
            <tr>{#each row as cell, j (j)}<td>{cell}</td>{/each}</tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/await}
{:else if kind === 'mindmap'}
  {#await import('../mindmap/preview') then { mindmapPreview }}{@render drawing(mindmapPreview(content))}{/await}
{:else if kind === 'sketch'}
  <div class="sketch" role="img" aria-label={title} {@attach (element) => element.replaceChildren(sketchPicture(content) ?? '')}></div>
{/if}

<style>
  .scroll {
    overflow-x: auto;
  }
  .scroll table {
    width: 100%;
    margin: 0;
    border-collapse: collapse;
    font: var(--t-2) / 1.45 var(--sans);
  }
  .scroll td {
    min-width: 72px;
    max-width: 220px;
    padding: 4px 12px;
    border: 0 solid var(--line);
    border-top-width: 1px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  img,
  .sketch :global(svg) {
    display: block;
    width: auto;
    height: auto;
    max-width: 100%;
    max-height: 420px;
    margin: 0 auto;
    padding: 12px;
  }
  .sketch {
    cursor: default;
    user-select: none;
  }
  .sketch :global(text) {
    /* As wide as in the sketch at every size, instead of fitted to the pixels. */
    text-rendering: geometricPrecision;
    white-space: pre;
  }
  :global([data-theme='dark']) :is(img, .sketch) {
    filter: invert(0.88) hue-rotate(180deg);
  }
</style>
