<!-- The relations between the cards of a map, drawn below them. -->
<script lang="ts" module>
  import { middle, type Box, type Point } from './board/view';
  import { arrow, curve, inBox, pathOf, trim, type Route } from './routes';

  /** The way from one card to another, or to a point where there is none yet. */
  export function between(from: Box, to: Box | Point, aside = 0): Route | null {
    const card = 'width' in to;
    return trim(curve(middle(from), card ? middle(to) : to, aside), inBox(from, 2), card ? inBox(to, 5) : () => false);
  }

  export const tipOf = (route: Route) =>
    arrow(route, 9)
      .map((p) => `${p.x},${p.y}`)
      .join(' ');
</script>

<script lang="ts">
  let { lines, picked }: { lines: { id: string; route: Route }[]; picked: string | null } = $props();
</script>

<svg aria-hidden="true">
  {#each lines as { id, route } (id)}
    {const path = $derived(pathOf(route))}
    <g class={{ picked: id === picked }} data-relation={id}>
      <path class="wide" d={path} />
      <path d={path} />
      <polygon points={tipOf(route)} />
    </g>
  {/each}
</svg>

<style>
  svg {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: visible;
    fill: none;
  }
  g {
    color: var(--ink-3);
  }
  g:hover {
    color: var(--ink);
  }
  g.picked {
    color: var(--accent);
  }
  path {
    stroke: currentColor;
    stroke-width: 1.5;
  }
  .picked path:not(.wide) {
    stroke-width: 2;
  }
  polygon {
    fill: currentColor;
  }
  /* A thin line would be hard to hit. */
  .wide {
    stroke: transparent;
    stroke-width: 16;
    pointer-events: stroke;
  }
</style>
