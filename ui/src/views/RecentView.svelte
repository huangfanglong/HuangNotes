<script lang="ts">
  import { call, desktop } from '../lib/api';
  import { actions } from '../lib/commands';
  import { listIcon } from '../lib/icons';
  import { library } from '../lib/state/library.svelte';
  import { where, workspace } from '../lib/state/workspace.svelte';
  import { clockTime, dayOf } from '../lib/time';
  import type { Found } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import { ask } from '../lib/ui/dialogs.svelte';
  import Icon from '../lib/ui/Icon.svelte';

  let query = $state('');
  let notes = $state.raw<Found[]>([]);
  let list = $state<HTMLElement>();

  $effect(() => {
    void library.revision;
    const text = query;
    void call<Found[]>('search.titles', { query: text, limit: 50 }).then((found) => text === query && (notes = found), () => {});
  });

  /** By the day of the last change; what was looked for comes in the order of how well it fits. */
  const groups = $derived.by(() => {
    const out: { name: string; notes: Found[] }[] = [];
    for (const note of notes) {
      const name = query.trim() ? 'Notes with this in the title' : dayOf(note.editedAt);
      if (out.at(-1)?.name !== name) out.push({ name, notes: [] });
      out.at(-1)!.notes.push(note);
    }
    return out;
  });

  function onkeydown(event: KeyboardEvent) {
    const rows = [...(list?.querySelectorAll<HTMLElement>('[data-row]') ?? [])];
    const at = rows.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'ArrowDown') rows[at + 1]?.focus();
    else if (event.key === 'ArrowUp') (rows[at - 1] ?? list?.querySelector('input'))?.focus();
    else if (event.key === 'Enter' && at < 0 && query.trim() && notes[0]) workspace.open(notes[0].id);
    else return;
    event.preventDefault();
  }
</script>

{#if library.children.get('root')?.length === 0}
  <div class="scroll">
    <div class="first">
      <h1>No notes yet</h1>
      <ul>
        <li>
          <div>
            <h2>Write the first one</h2>
            <p>Any note can hold other notes, so it can be a page, a folder or both.</p>
          </div>
          <Button kind="solid" icon="note-pencil" onclick={actions.newNote.run}>New note</Button>
        </li>
        <li>
          <div>
            <h2>Bring in what you have</h2>
            <p>Word, EPUB, Markdown, HTML and plain text{desktop ? ', or a whole folder of them' : ''}.</p>
          </div>
          <Button icon="download-simple" onclick={() => ask.importFiles()}>Import</Button>
        </li>
        <li>
          <div>
            <h2>Open your notes from another device</h2>
            <p>Sign in to the Telegram account, Proton Mail or server they sync with.</p>
          </div>
          <Button icon="cloud" onclick={() => workspace.visit({ name: 'settings', section: 'sync' })}>Connect</Button>
        </li>
      </ul>
    </div>
  </div>
{:else if library.children.has('root')}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scroll" bind:this={list} {onkeydown}>
    <div class="recent">
      <label>
        <Icon name="magnifying-glass" size={17} />
        <input
          bind:value={query}
          type="search"
          placeholder="Title of a note"
          aria-label="Find a note by its title"
          spellcheck="false"
          {@attach (field) => field.focus()}
        />
      </label>
      {#each groups as { name, notes } (name)}
        <h2>{name[0]!.toUpperCase() + name.slice(1)}</h2>
        <ul>
          {#each notes as note (note.id)}
            <li>
              <button
                type="button"
                data-row
                onclick={(e) => workspace.open(note.id, { where: where(e) })}
                onauxclick={(e) => e.button === 1 && workspace.open(note.id, { where: where(e) })}
              >
                <Icon name={listIcon(note)} />
                <span class="title">{note.title || 'Untitled'}</span>
                <span class="path">{note.path.map((c) => c.title || 'Protected note').join(' / ')}</span>
                <span class="when numeral">{clockTime(note.editedAt)}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        {#if query.trim()}<p class="quiet">No note has that title.</p>{/if}
      {/each}
    </div>
  </div>
{/if}

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .first {
    max-width: 640px;
    margin: 0 auto;
    padding: 13vh 32px 64px;
  }
  h1 {
    font-size: var(--t-6);
  }
  .first ul {
    margin-top: 28px;
    border-top: 1px solid var(--line);
  }
  .first li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 28px;
    padding: 20px 0;
    border-bottom: 1px solid var(--line);
  }
  .first h2 {
    font-size: var(--t-4);
  }
  .first p {
    max-width: 46ch;
    margin-top: 3px;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .recent {
    max-width: 780px;
    margin: 0 auto;
    padding: 28px 32px 80px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 13px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-2);
    color: var(--ink-2);
  }
  label:focus-within {
    border-color: var(--ink-3);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--ink);
    appearance: none;
  }
  input:focus-visible {
    outline: none;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  input::-webkit-search-cancel-button {
    appearance: none;
  }
  .recent h2 {
    margin: 26px 0 6px;
    font-size: var(--t-2);
    font-weight: 600;
    color: var(--ink-3);
  }
  .recent ul {
    margin: 0 -10px;
  }
  .recent .quiet {
    margin-top: 24px;
  }
  button {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--r-2);
    text-align: left;
  }
  button:hover {
    background: var(--panel);
  }
  button :global(svg) {
    color: var(--ink-3);
  }
  .title {
    flex: 0 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .path {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  .when {
    flex: none;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  @media (max-width: 640px) {
    .first li {
      flex-direction: column;
      align-items: flex-start;
      gap: 12px;
    }
  }
</style>
