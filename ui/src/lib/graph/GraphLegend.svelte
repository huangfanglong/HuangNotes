<!-- What the kinds of lines mean, drawn the way the graph draws them. -->
<script lang="ts">
  import type { GraphEdge } from '../types';
  import { STROKES } from './paint';

  let { tree, note }: { tree: boolean; note: string } = $props();

  const TEXTS: Record<GraphEdge['kind'], string> = { relation: 'Relation', link: 'Link in a text', inside: 'Place in the tree' };
  const kinds = $derived<GraphEdge['kind'][]>(tree ? ['relation', 'link', 'inside'] : ['relation', 'link']);
</script>

<ul>
  {#each kinds as kind (kind)}
    {const { dash, width, opacity } = $derived(STROKES[kind])}
    <li>
      <svg width="26" height="8" aria-hidden="true" class={kind}>
        <path d="M1 4H25" stroke-width={width} stroke-dasharray={dash.join(' ')} stroke-linecap={kind === 'inside' ? 'round' : 'butt'} {opacity} />
      </svg>
      {TEXTS[kind]}
    </li>
  {/each}
  {#if note}<li>{note}</li>{/if}
</ul>

<style>
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 16px;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  li {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  svg {
    fill: none;
    stroke: var(--ink-3);
  }
  .relation {
    stroke: var(--ink-2);
  }
</style>
