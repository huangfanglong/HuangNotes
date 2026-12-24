<script lang="ts" module>
  /** A place in the browser window. The list opens below it, or above `above` where there is no room. */
  export interface Anchor {
    x: number;
    y: number;
    above?: number;
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { reason } from '../../api';
  import Icon from '../../ui/Icon.svelte';
  import type { Choice } from './choices';

  interface Props {
    at: Anchor;
    label: string;
    /** A line above the field. */
    heading?: string;
    /** What the field begins with. */
    value?: string;
    empty?: string;
    find: (text: string) => Promise<Choice[]>;
    /** Stays open for the next one. */
    stay?: boolean;
    onpick: (choice: Choice) => void;
    /** Gets what was typed when the writer goes on elsewhere without choosing. */
    onleave?: (text: string) => void;
    onclose: () => void;
  }
  let { at, label, heading, value = '', empty = '', find, stay = false, onpick, onleave, onclose }: Props = $props();

  const WIDTH = 330;
  const HEIGHT = 372;
  const list = $props.id();
  const down = $derived(at.above === undefined || at.y + HEIGHT < innerHeight - 8);

  let text = $state(untrack(() => value));
  let choices = $state.raw<Choice[]>([]);
  let chosen = $state(0);
  let message = $state('');
  let turn = $state(0);
  let lines = $state<HTMLElement>();
  /** The list still belongs to the text from before. */
  let late = true;
  /** Enter came first. It means the text as it is, so it waits for the list. */
  let hurried = false;

  $effect(() => {
    void turn;
    const query = text.trim();
    let current = true;
    late = true;
    hurried = false;
    const timer = setTimeout(
      async () => {
        const answer = await find(query).catch((e: unknown) => reason(e));
        if (!current) return;
        choices = typeof answer === 'string' ? [] : answer;
        message = typeof answer === 'string' ? answer : empty;
        chosen = 0;
        late = false;
        if (hurried) pick(choices[0]);
      },
      query ? 80 : 0,
    );
    return () => {
      current = false;
      clearTimeout(timer);
    };
  });

  function open(element: HTMLElement) {
    const before = document.activeElement as HTMLElement | null;
    // Without popovers, which came late to Safari, it is only a fixed box.
    element.showPopover?.();
    const field = element.querySelector('input');
    field?.focus();
    field?.select();
    return () => before?.focus({ preventScroll: true });
  }

  function pick(choice: Choice | undefined) {
    if (!choice || choice.taken) return;
    onpick(choice);
    if (!stay) return onclose();
    text = '';
    turn++;
  }

  function ontoggle(event: ToggleEvent) {
    if (event.newState !== 'closed') return;
    onleave?.(text.trim());
    onclose();
  }

  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.isComposing) return;
    const count = choices.length;
    if (event.key === 'ArrowDown' && count) chosen = (chosen + 1) % count;
    else if (event.key === 'ArrowUp' && count) chosen = (chosen + count - 1) % count;
    else if (event.key === 'Enter' && late) hurried = true;
    else if (event.key === 'Enter') pick(choices[chosen]);
    else if (event.key === 'Escape') onclose();
    else return;
    event.preventDefault();
    lines?.children[chosen]?.scrollIntoView({ block: 'nearest' });
  }
</script>

<!-- In the top layer, so that no pane cuts it off. -->
<div
  class="picker"
  popover="auto"
  style:left="{Math.max(8, Math.min(at.x, innerWidth - WIDTH - 8))}px"
  style:top={down ? `${Math.max(8, Math.min(at.y, innerHeight - HEIGHT - 8))}px` : 'auto'}
  style:bottom={down ? 'auto' : `${innerHeight - at.above!}px`}
  {ontoggle}
  {@attach open}
>
  {#if heading}<p class="heading">{heading}</p>{/if}
  <input
    bind:value={text}
    role="combobox"
    aria-label={label}
    aria-expanded="true"
    aria-controls={list}
    aria-activedescendant={choices[chosen] ? `${list}-${chosen}` : undefined}
    placeholder={label}
    autocomplete="off"
    spellcheck="false"
    {onkeydown}
  />
  <div bind:this={lines} class="list" role="listbox" id={list} aria-label={label}>
    {#each choices as choice, i (choice.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class={['option', { taken: choice.taken }]}
        role="option"
        id="{list}-{i}"
        tabindex="-1"
        aria-selected={i === chosen}
        aria-disabled={choice.taken}
        onmousedown={(e) => e.preventDefault()}
        onpointermove={() => (chosen = i)}
        onclick={() => pick(choice)}
      >
        <Icon name={choice.taken ? 'check' : (choice.icon ?? 'file-text')} />
        <span class="title">{choice.title}</span>
        {#if choice.detail}<span class="detail">{choice.detail}</span>{/if}
      </div>
    {:else}
      {#if message}<p>{message}</p>{/if}
    {/each}
  </div>
</div>

<style>
  .picker {
    position: fixed;
    z-index: 60;
    inset: auto;
    width: 330px;
    max-width: calc(100vw - 16px);
    margin: 0;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    color: var(--ink);
    box-shadow: var(--shadow);
  }
  input {
    width: 100%;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
  }
  input::placeholder {
    color: var(--ink-3);
  }
  input:focus {
    border-color: var(--accent);
    outline: 1px solid var(--accent);
    outline-offset: 0;
  }
  .list {
    max-height: 322px;
    margin-top: 4px;
    overflow-y: auto;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 9px;
    min-height: 33px;
    padding: 4px 9px;
    border-radius: var(--r-2);
  }
  .option :global(svg) {
    color: var(--ink-2);
  }
  .option[aria-selected='true'] {
    background: var(--tint);
  }
  .taken .title {
    color: var(--ink-3);
  }
  .title {
    flex: none;
    max-width: 210px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: var(--t-1);
    color: var(--ink-3);
  }
  p {
    padding: 8px 10px;
    color: var(--ink-3);
    text-wrap: pretty;
  }
  .heading {
    padding: 5px 10px 7px;
    font-size: var(--t-2);
  }
</style>
