<script lang="ts">
  import { mediaUrl } from '../api';
  import type { GraphNode } from '../types';
  import Icon from '../ui/Icon.svelte';
  import { tip } from '../ui/tip.svelte';
  import type { Point } from './board/view';
  import { PAD, PICTURE, TITLE, type Setting } from './cards';

  interface Props {
    id: string;
    /** Missing until the library has answered, and for good when it was deleted. */
    note: GraphNode | undefined;
    gone: boolean;
    icon: string | null;
    cover: string | null;
    at: Point;
    set: Setting;
    /** Its name and relations, for those who can't see the lines. */
    label: string;
    picked: boolean;
    lifted: boolean;
    /** A relation that is being drawn would end here. */
    target: boolean;
    readonly: boolean;
  }
  let { id, note, gone, icon, cover, at, set, label, picked, lifted, target, readonly }: Props = $props();

  /** A cover that can't be shown, as one that is encrypted. */
  let broken = $state<string | null>(null);
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class={['card', { picked, lifted, target, gone }]}
  data-item={id}
  role="group"
  aria-roledescription="card"
  aria-label={label}
  tabindex="0"
  style:transform="translate({at.x}px, {at.y}px)"
  style:width="{set.width}px"
  style:height="{set.height}px"
>
  {#if cover}
    <div class="picture" style:height="{PICTURE}px">
      {#if cover !== broken}
        <img src={mediaUrl(cover, 160)} alt="" loading="lazy" decoding="async" draggable="false" onerror={() => (broken = cover)} />
      {/if}
    </div>
  {/if}
  <div class="title" style:padding="{PAD.y}px {PAD.x}px" style:font="{TITLE.weight} var({TITLE.size}) / {set.line}px var(--sans)">
    {#if icon}<Icon name={icon} size={16} />{/if}
    <span>{set.lines.join('\n')}</span>
  </div>
  {#if note?.color}<i data-cloth={note.color}></i>{/if}
  {#if note && !readonly}
    <button type="button" class="handle" tabindex="-1" aria-label="Relate it to another card" {@attach tip('Drag to another card to relate them')}>
      <Icon name="arrow-right" size={12} />
    </button>
  {/if}
</div>

<style>
  .card {
    position: absolute;
    top: 0;
    left: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
  }
  .card:hover {
    border-color: var(--ink-3);
  }
  .card:is(.picked, :focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .target {
    outline: 2px solid var(--accent);
    outline-offset: 0;
    background: var(--tint);
  }
  .lifted {
    z-index: 2;
    box-shadow: var(--shadow);
  }
  .gone {
    border-style: dashed;
    color: var(--ink-3);
  }

  .picture {
    margin: -1px -1px 0;
    overflow: hidden;
    border-radius: var(--r-2) var(--r-2) 0 0;
    background: var(--well);
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* Faces are in the upper part of a portrait. */
    object-position: 50% 28%;
  }
  .title {
    display: flex;
    gap: 7px;
    margin: -1px;
    white-space: pre;
  }
  .title :global(svg) {
    margin-top: 1px;
    color: var(--ink-2);
  }

  /* The note's own colour. The frame of the card stays that of the world. */
  i {
    position: absolute;
    inset: -1px;
    border: 2px solid var(--cloth-mark);
    border-radius: inherit;
    pointer-events: none;
  }

  .handle {
    position: absolute;
    top: calc(50% - 11px);
    right: -12px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border: 1px solid var(--line-strong);
    border-radius: 11px;
    background: var(--page);
    color: var(--ink-2);
    opacity: 0;
    cursor: crosshair;
    transition: opacity var(--quick);
  }
  .card:is(:hover, .picked, :focus-visible) .handle {
    opacity: 1;
  }
  .handle:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
  /* Easier to catch than it is large. */
  .handle::before {
    content: '';
    position: absolute;
    inset: -8px;
  }
  @media (hover: none) {
    .handle {
      opacity: 1;
    }
  }
</style>
