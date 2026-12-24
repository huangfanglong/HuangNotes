<script lang="ts">
  import type { Editor } from '@tiptap/core';
  import { untrack } from 'svelte';
  import { toasts } from '../state/toasts.svelte';
  import Button from '../ui/Button.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { plural } from '../words';
  import { findState, replaceAll, replaceOne, search, step } from './find';

  let { editor, turn, text, onclose }: { editor: Editor; turn: number; text: string; onclose: () => void } = $props();

  let query = $state(untrack(() => text));
  let withText = $state('');
  let matchCase = $state(false);
  let word = $state(false);
  let replacing = $state(false);

  $effect(() => {
    const what = { text: query, case: matchCase, word };
    untrack(() => search(editor.view, what));
  });
  $effect(() => {
    query = text;
  });

  const found = $derived.by(() => {
    void turn;
    return findState(editor.state);
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      step(editor.view, event.shiftKey ? -1 : 1);
    }
  }

  function all() {
    const count = replaceAll(editor.view, withText);
    toasts.show(count ? `Replaced ${plural(count, 'match', 'matches')}.` : 'Nothing to replace.');
  }

  /** Sits in the upper right corner of the page it searches. */
  function corner(bar: HTMLElement) {
    const page = editor.view.dom.closest('[data-scroller]');
    if (!page) return;
    const place = () => {
      const box = page.getBoundingClientRect();
      bar.style.top = `${box.top + 8}px`;
      bar.style.left = `${Math.max(box.left + 8, box.right - bar.offsetWidth - 24)}px`;
    };
    const watch = new ResizeObserver(place);
    watch.observe(page);
    return () => watch.disconnect();
  }

  function focus(input: HTMLInputElement) {
    input.focus();
    input.select();
  }
</script>

<div class="find" role="search" {@attach corner}>
  <div class="line">
    <input bind:value={query} {onkeydown} placeholder="Find in this note" aria-label="Find in this note" {@attach focus} />
    <span class="count numeral" aria-live="polite">
      {#if query}{found?.hits.length ? `${found.at + 1} of ${found.hits.length}` : 'None'}{/if}
    </span>
    <IconButton icon="caret-up" label="Previous match" shortcut="Shift+Enter" onclick={() => step(editor.view, -1)} />
    <IconButton icon="caret-down" label="Next match" shortcut="Enter" onclick={() => step(editor.view, 1)} />
    <button type="button" class={['letter', { on: matchCase }]} aria-pressed={matchCase} title="Match capitals" onclick={() => (matchCase = !matchCase)}>Aa</button>
    <button type="button" class={['letter', { on: word }]} aria-pressed={word} title="Whole words" onclick={() => (word = !word)}>W</button>
    <IconButton icon="arrows-clockwise" label="Replace" on={replacing} onclick={() => (replacing = !replacing)} />
    <IconButton icon="x" label="Close" onclick={onclose} />
  </div>
  {#if replacing}
    <div class="line">
      <input
        bind:value={withText}
        placeholder="Replace with"
        aria-label="Replace with"
        onkeydown={(e) => e.key === 'Enter' && (e.preventDefault(), replaceOne(editor.view, withText))}
      />
      <Button onclick={() => replaceOne(editor.view, withText)} disabled={!found?.hits.length}>Replace</Button>
      <Button onclick={all} disabled={!found?.hits.length}>All</Button>
    </div>
  {/if}
</div>

<style>
  .find {
    position: fixed;
    z-index: 45;
    display: grid;
    gap: 6px;
    width: 420px;
    padding: 7px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 32px;
    padding: 0 9px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    background: var(--page);
  }
  input:focus {
    border-color: var(--accent);
    outline: 1px solid var(--accent);
    outline-offset: 0;
  }
  .count {
    min-width: 58px;
    padding: 0 6px;
    font-size: var(--t-2);
    text-align: right;
    color: var(--ink-3);
  }
  .letter {
    width: 30px;
    height: 30px;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    font-weight: 600;
    color: var(--ink-2);
  }
  .letter:hover {
    background: var(--well);
  }
  .letter.on {
    background: var(--tint);
    color: var(--accent);
  }
  .line :global(button + button) {
    margin-left: 2px;
  }
</style>
