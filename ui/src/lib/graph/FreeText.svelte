<!-- Text on a relation map that belongs to no note. -->
<script lang="ts">
  import { tick } from 'svelte';
  import { settings } from '../state/settings.svelte';
  import type { Point } from './board/view';
  import { TEXT, type Setting } from './cards';
  import type { Text } from './map';
  import type { RelationMap } from './relationmap.svelte';

  interface Props {
    map: RelationMap;
    text: Text;
    at: Point;
    set: Setting;
    picked: boolean;
  }
  let { map, text, at, set, picked }: Props = $props();

  const writing = $derived(map.writing?.id === text.id);
  /** The browser may break the lines differently while someone writes. */
  let tall = $state(0);

  let box = $state.raw<HTMLElement>();

  function open(field: HTMLTextAreaElement) {
    field.focus({ preventScroll: true });
    field.setSelectionRange(field.value.length, field.value.length);
  }

  function oninput(event: Event) {
    const field = event.currentTarget as HTMLTextAreaElement;
    map.write(field.value);
    tall = 0;
    requestAnimationFrame(() => {
      if (field.scrollHeight > field.clientHeight + 1) tall = field.scrollHeight;
      field.scrollTop = 0;
    });
  }

  async function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.isComposing || event.keyCode === 229) return;
    const board = (event.currentTarget as HTMLElement).closest<HTMLElement>('.board');
    if (event.key === 'Escape') map.cancelText();
    else if (event.key === 'Enter' && !event.shiftKey) map.finishText();
    else return;
    event.preventDefault();
    // The keyboard goes on with the text, or with the map if there is none.
    await tick();
    (box ?? board)?.focus({ preventScroll: true });
  }

  const style = $derived(
    `transform: translate(${at.x}px, ${at.y}px); width: ${set.width}px; height: ${Math.max(set.height, writing ? tall : 0)}px;` +
      `padding: ${TEXT.y}px ${TEXT.x}px; font: ${TEXT.weight} var(${TEXT.size}) / ${set.line}px var(--sans)`,
  );
</script>

{#if writing}
  <textarea
    {style}
    value={map.writing?.text}
    aria-label="Text on the map"
    rows="1"
    spellcheck={settings.all.spelling}
    {@attach open}
    {oninput}
    {onkeydown}
    onblur={(e) => document.activeElement !== e.currentTarget && map.finishText()}
  ></textarea>
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div bind:this={box} class={{ picked }} data-item={text.id} role="group" aria-roledescription="text" aria-label={text.text} tabindex="0" {style}>{set.lines.join('\n')}</div>
{/if}

<style>
  div,
  textarea {
    position: absolute;
    top: 0;
    left: 0;
    margin: 0;
    border: 0;
    border-radius: var(--r-2);
    color: var(--ink-2);
    white-space: pre;
  }
  div:hover {
    background: var(--panel);
  }
  div:is(.picked, :focus-visible),
  textarea {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  textarea {
    background: var(--page);
    color: var(--ink);
    resize: none;
    overflow: hidden;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    user-select: text;
  }
</style>
