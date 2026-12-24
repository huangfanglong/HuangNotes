<!--
  @component
  The one field that takes the keys for all topics. It always holds the text of
  the selected topic, marked, and stays out of sight until something is typed.
  So the first key replaces the text, and an input method can start with it.
-->
<script lang="ts">
  import { tick } from 'svelte';
  import { clamp, toWindow } from '../graph/board/view';
  import type { Viewport } from '../graph/board/viewport.svelte';
  import { settings } from '../state/settings.svelte';
  import { clipboard, topicsFrom } from './clipboard';
  import type { Placed } from './layout';
  import { look } from './looks';
  import type { Mindmap } from './mindmap.svelte';

  interface Props {
    map: Mindmap;
    viewport: Viewport;
    place: Placed;
    /** Height of a line. */
    line: number;
    readonly: boolean;
    describedby: string;
    focused: boolean;
    /** Height the text needs where the browser breaks its lines differently. */
    tall: number;
    /** Takes a key while nothing is written. True if it was a command. */
    oncommand: (event: KeyboardEvent) => boolean;
  }
  let { map, viewport, place, line, readonly, describedby, focused = $bindable(), tall = $bindable(), oncommand }: Props = $props();

  let field = $state.raw<HTMLTextAreaElement>();
  let composing = false;
  const writing = $derived(map.draft !== null);
  const style = $derived(look(place.depth));

  const at = $derived.by(() => {
    const p = toWindow(viewport.view, place);
    if (writing) return p;
    // The window of an input method opens where the field is.
    const { width, height } = viewport.size;
    return { x: clamp(p.x, 0, Math.max(0, width - 24)), y: clamp(p.y, 0, Math.max(0, height - 24)) };
  });

  $effect(() => {
    void map.topic.text;
    if (focused && !writing) field?.select();
  });

  export function focus(): void {
    field?.focus({ preventScroll: true });
  }

  /** Starts writing at the end of the text, or of another one. */
  export async function edit(text?: string): Promise<void> {
    if (readonly) return;
    map.edit(text);
    viewport.show(place);
    await grow();
    focus();
    field?.setSelectionRange(field.value.length, field.value.length);
  }

  /** Keeps what was written. */
  export function finish(): void {
    // An input method hands over what it holds when the field loses the focus.
    if (composing) field?.blur();
    map.commit();
  }

  /** Passes a copy or cut from the menu on to the handlers below. */
  export function clip(what: 'copy' | 'cut'): void {
    focus();
    field?.select();
    document.execCommand(what);
  }

  async function grow(): Promise<void> {
    tall = 0;
    await tick();
    if (!field) return;
    if (field.scrollHeight > field.clientHeight + 1) tall = field.scrollHeight;
    field.scrollTop = 0;
  }

  function oninput() {
    if (!field) return;
    if (map.draft === null) map.edit('');
    map.write(field.value);
    viewport.show(place, true);
    void grow();
  }

  function onkeydown(event: KeyboardEvent) {
    // A key such as End would have left only part of the text marked.
    if (!writing && field && field.selectionEnd - field.selectionStart < field.value.length) field.select();
    if (event.isComposing || event.keyCode === 229) return;
    if (writing ? whileWriting(event) : oncommand(event)) event.preventDefault();
  }

  function whileWriting(event: KeyboardEvent): boolean {
    if (viewport.key(event)) return true;
    if (event.key === 'Escape') map.cancel();
    else if (event.key === 'Enter' && !event.shiftKey) map.commit();
    else if (event.key === 'Tab' && !event.shiftKey) {
      map.add('inside');
      void edit();
    } else return false;
    return true;
  }

  function oncopy(event: ClipboardEvent) {
    if (writing) return;
    event.preventDefault();
    event.clipboardData?.setData('text/plain', clipboard.keep(map.topic));
    if (event.type === 'cut' && !readonly) map.remove();
  }

  function onpaste(event: ClipboardEvent) {
    if (writing || readonly) return;
    event.preventDefault();
    map.paste(topicsFrom(event.clipboardData?.getData('text/plain') ?? ''));
    viewport.show(place);
  }

  function onblur() {
    // Still active means that the whole window lost the focus.
    if (document.activeElement === field) return;
    focused = false;
    map.commit();
  }
</script>

<textarea
  bind:this={field}
  class={{ writing, marked: map.topic.color }}
  style:transform="translate({at.x}px, {at.y}px) scale({writing ? viewport.view.k : 1})"
  style:font="{style.weight} var({style.size}) / {line}px var(--sans)"
  style:width={writing ? `${place.width}px` : undefined}
  style:height={writing ? `${place.height}px` : undefined}
  style:padding={writing ? `${style.y}px ${style.x}px` : undefined}
  style:text-align={place.depth ? 'start' : 'center'}
  style:--mark={map.topic.color ? `var(--mark-${map.topic.color})` : undefined}
  value={map.draft ?? map.topic.text}
  {readonly}
  rows="1"
  aria-label="Selected topic"
  aria-describedby={describedby}
  autocomplete="off"
  autocapitalize="off"
  spellcheck={settings.all.spelling}
  {oninput}
  {onkeydown}
  {oncopy}
  oncut={oncopy}
  {onpaste}
  oncompositionstart={() => (composing = true)}
  oncompositionend={() => (composing = false)}
  onfocus={() => (focused = true)}
  {onblur}
></textarea>

<style>
  textarea {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 1;
    width: 24px;
    height: 24px;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: var(--r-2);
    background: var(--page);
    resize: none;
    overflow: hidden;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    transform-origin: 0 0;
    opacity: 0;
    pointer-events: none;
    user-select: text;
  }
  .writing {
    opacity: 1;
    pointer-events: auto;
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .marked {
    background: var(--mark);
  }
</style>
