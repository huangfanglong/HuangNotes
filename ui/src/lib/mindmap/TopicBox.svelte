<script lang="ts">
  import type { Point } from '../graph/board/view';
  import Icon from '../ui/Icon.svelte';
  import { tip } from '../ui/tip.svelte';
  import { plural } from '../words';
  import type { Placed } from './layout';
  import { look, type Setting } from './looks';

  /** What is known about the note a topic points to. */
  export interface Sign {
    icon: string;
    text: string;
  }

  interface Props {
    place: Placed;
    /** Where it is now, which can be on its way. */
    at: Point;
    set: Setting;
    sign?: Sign;
    selected?: boolean;
    /** The keyboard is with the map. */
    active?: boolean;
    faded?: boolean;
    ghost?: boolean;
    onfold?: () => void;
    onfollow?: () => void;
  }
  let { place, at, set, sign, selected = false, active = false, faded = false, ghost = false, onfold, onfollow }: Props = $props();

  const topic = $derived(place.topic);
  const style = $derived(look(place.depth));
  const inside = $derived(topic.children.length);
</script>

<div
  class={['topic', { root: !place.depth, main: place.depth === 1, marked: topic.color, selected, active, faded, ghost }]}
  data-topic={ghost ? undefined : place.id}
  role="treeitem"
  aria-level={place.depth + 1}
  aria-selected={selected}
  aria-expanded={inside ? !topic.folded : undefined}
  style:transform="translate({at.x}px, {at.y}px)"
  style:width="{place.width}px"
  style:height="{place.height}px"
  style:padding="{style.y}px {style.x}px"
  style:font-size="var({style.size})"
  style:font-weight={style.weight}
  style:line-height="{set.line}px"
  style:--mark={topic.color ? `var(--mark-${topic.color})` : undefined}
>
  <span class={{ unnamed: !topic.text }}>{set.lines.join('\n')}</span>
  {#if sign}
    <button type="button" class="sign" tabindex="-1" aria-label={sign.text} {@attach tip(sign.text)} onclick={onfollow}>
      <Icon name={sign.icon} size={16} />
    </button>
  {/if}
  {#if inside && place.depth && !ghost}
    <button
      type="button"
      class={['fold', place.side, { shut: topic.folded }]}
      tabindex="-1"
      aria-label={topic.folded ? `Unfold ${plural(place.hidden, 'topic')}` : 'Fold'}
      onclick={onfold}
    >
      <i class="numeral">{#if topic.folded}{place.hidden}{:else}<Icon name="minus" size={10} />{/if}</i>
    </button>
  {/if}
</div>

<style>
  .topic {
    position: absolute;
    top: 0;
    left: 0;
    display: flex;
    align-items: center;
    border-radius: var(--r-2);
    white-space: pre;
  }
  span {
    flex: 1;
  }
  .root {
    background: var(--page);
    box-shadow: inset 0 0 0 1.5px var(--ink-2);
    text-align: center;
  }
  .main {
    background: var(--well);
  }
  .topic:hover {
    outline: 1px solid var(--line-strong);
  }
  .marked {
    background: var(--mark);
  }
  .unnamed {
    color: var(--ink-3);
    font-weight: 400;
  }
  .topic.selected {
    outline: 2px solid var(--line-strong);
    outline-offset: 1px;
  }
  .topic.selected.active {
    outline-color: var(--accent);
  }
  .selected.active:not(.marked) {
    background: var(--tint);
  }
  /* One frame is enough. */
  .root.selected.active {
    box-shadow: none;
  }
  .faded {
    opacity: 0.32;
  }
  .ghost {
    z-index: 3;
    background: var(--page);
    box-shadow: var(--shadow);
    pointer-events: none;
  }
  .ghost.marked {
    background: var(--mark);
  }

  .sign {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    margin: 0 -3px 0 3px;
    flex: none;
    border-radius: var(--r-1);
    color: var(--ink-2);
  }
  .sign:hover {
    color: var(--accent);
  }

  /* The button is larger than its sign, and touches the topic so that the
     pointer can get there without leaving it. */
  .fold {
    position: absolute;
    top: 50%;
    display: grid;
    place-items: center;
    min-width: 26px;
    height: 26px;
    translate: 0 -50%;
    opacity: 0;
    transition: opacity var(--quick);
  }
  .fold.right {
    left: 100%;
  }
  .fold.left {
    right: 100%;
  }
  .topic:hover .fold,
  .selected .fold,
  .fold.shut {
    opacity: 1;
  }
  .fold i {
    display: grid;
    place-items: center;
    min-width: 18px;
    height: 18px;
    padding: 0 4px;
    border: 1px solid var(--line-strong);
    border-radius: 9px;
    background: var(--page);
    color: var(--ink-2);
    font-size: var(--t-1);
    font-weight: 400;
    font-style: normal;
    line-height: 1;
  }
  .fold:hover i {
    border-color: var(--accent);
    color: var(--accent);
  }
  @media (hover: none) {
    .fold {
      opacity: 1;
    }
  }
</style>
