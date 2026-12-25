<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import { call } from '../lib/api';
  import { sessions } from '../lib/state/session.svelte';
  import { attempt, toasts } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { FindResult } from '../lib/types';
  import { confirm } from '../lib/ui/ask.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Field from '../lib/ui/Field.svelte';
  import { plural } from '../lib/words';

  let { id, title }: { id: string; title: string } = $props();

  let text = $state('');
  let withText = $state('');
  let matchCase = $state(true);
  let word = $state(true);
  let found = $state.raw<FindResult[] | null>(null);
  /** Hits to leave alone, as `note id/number`. */
  const left = new SvelteSet<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;

  const query = $derived({ text, case: matchCase, word });
  const count = $derived((found ?? []).reduce((sum, r) => sum + r.hits.length, 0));
  const chosen = $derived(count - left.size);

  $effect(() => {
    const now = query;
    clearTimeout(timer);
    if (!now.text) {
      found = null;
      return;
    }
    timer = setTimeout(() => void search(now), 180);
  });

  async function search(what: typeof query) {
    const turn = ++asked;
    await sessions.flushAll();
    const result = await attempt(() => call<FindResult[]>('book.find', { id, query: what }));
    if (turn !== asked || !result) return;
    left.clear();
    found = result;
  }

  async function replace() {
    const sure = await confirm({
      title: `Replace ${plural(chosen, 'match', 'matches')}?`,
      text: `“${text}” becomes “${withText}” in ${plural(found!.length, 'note')}. The present version of each is kept in its history.`,
      action: 'Replace',
    });
    if (!sure) return;
    const notes = Object.fromEntries(
      found!.map((r) => [r.id, r.hits.map((_, i) => i).filter((i) => left.has(`${r.id}/${i}`))]),
    );
    await attempt(async () => {
      const done = await call<number>('book.replace', { notes, query: $state.snapshot(query), with: withText });
      toasts.show(`Replaced ${plural(done, 'match', 'matches')}.`);
      await search(query);
    });
  }

  function toggle(key: string) {
    if (!left.delete(key)) left.add(key);
  }
  function toggleNote(result: FindResult, on: boolean) {
    for (const i of result.hits.keys()) {
      if (on) left.delete(`${result.id}/${i}`);
      else left.add(`${result.id}/${i}`);
    }
  }
</script>

<div class="scroll">
  <div class="find">
    <h1>Find and replace{title ? ` in ${title}` : ''}</h1>
    <form
      onsubmit={(e) => {
        e.preventDefault();
        if (chosen) void replace();
      }}
    >
      <!-- svelte-ignore a11y_autofocus -->
      <Field label="Find"><input bind:value={text} autofocus spellcheck="false" /></Field>
      <Field label="Replace with"><input bind:value={withText} spellcheck="false" /></Field>
      <label class="check"><input type="checkbox" bind:checked={matchCase} /> Match capitals</label>
      <label class="check"><input type="checkbox" bind:checked={word} /> Whole words</label>
      <Button kind="solid" type="submit" disabled={!chosen}>Replace {chosen || ''}</Button>
    </form>

    {#if found}
      <p class="quiet" aria-live="polite">
        {count ? `${plural(count, 'match', 'matches')} in ${plural(found.length, 'note')}` : 'No matches.'}
      </p>
    {/if}
    {#each found ?? [] as result (result.id)}
      {const all = $derived(result.hits.every((_, i) => !left.has(`${result.id}/${i}`)))}
      <section>
        <div class="note">
          <input type="checkbox" checked={all} aria-label="All in {result.title}" onchange={(e) => toggleNote(result, e.currentTarget.checked)} />
          <button type="button" onclick={() => workspace.open(result.id, { where: 'beside', jump: text })}>{result.title || 'Untitled'}</button>
          <span class="quiet numeral">{result.hits.length}</span>
        </div>
        <ul>
          {#each result.hits as hit, i (i)}
            {const key = $derived(`${result.id}/${i}`)}
            <li class={{ left: left.has(key) }}>
              <label>
                <input type="checkbox" checked={!left.has(key)} onchange={() => toggle(key)} />
                <span>{hit.before}<mark>{hit.text}</mark>{#if withText && !left.has(key)}<ins>{withText}</ins>{/if}{hit.after}</span>
              </label>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </div>
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .find {
    max-width: 820px;
    margin: 0 auto;
    padding: 32px 32px 80px;
  }
  h1 {
    font-size: var(--t-6);
  }
  form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: center;
    justify-items: start;
    gap: 14px 16px;
    margin: 20px 0 22px;
  }
  form > :global(label:not(.check)) {
    width: 100%;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  input[type='checkbox'] {
    width: 15px;
    height: 15px;
    margin: 0;
    flex: none;
    accent-color: var(--accent);
  }
  section {
    margin-top: 20px;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 620;
  }
  .note button:hover {
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  ul {
    margin-top: 4px;
  }
  li label {
    display: flex;
    align-items: baseline;
    gap: 9px;
    padding: 4px 0;
    color: var(--ink-2);
  }
  li input {
    translate: 0 2px;
  }
  li.left {
    opacity: 0.6;
  }
  mark {
    background: var(--mark-1);
    color: var(--ink);
  }
  li:not(.left) mark:has(+ ins) {
    background: var(--bad-tint);
    text-decoration: line-through;
  }
  ins {
    margin-left: 3px;
    background: var(--good-tint);
    color: var(--ink);
    text-decoration: none;
  }
</style>
