<script lang="ts">
  import { call } from '../lib/api';
  import { noteIcon } from '../lib/icons';
  import { library } from '../lib/state/library.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import { ago } from '../lib/time';
  import type { Found, Meta, Note } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import Cover from '../lib/ui/Cover.svelte';
  import { ask } from '../lib/ui/dialogs.svelte';
  import Icon from '../lib/ui/Icon.svelte';

  let recent = $state.raw<Found[]>([]);
  let about = $state.raw<Record<string, Meta>>({});

  const top = $derived(library.children.get('root'));
  const books = $derived(top?.filter((row) => row.kind === 'book') ?? []);

  $effect(() => {
    void library.revision;
    void call<Found[]>('search.titles', { query: '', limit: 12 }).then((found) => (recent = found), () => {});
  });
  $effect(() => {
    for (const { id } of books) {
      void call<Note>('note.get', { id }).then((note) => (about = { ...about, [id]: note.meta }), () => {});
    }
  });
</script>

<div class="scroll">
  {#if top && !top.length}
    <div class="first">
      <h1>Your library is empty</h1>
      <ul>
        <li>
          <div>
            <h2>Start a book</h2>
            <p>With a first chapter, and a shelf beside it for people, places and research.</p>
          </div>
          <Button kind="solid" icon="book" onclick={() => ask.newBook()}>New book</Button>
        </li>
        <li>
          <div>
            <h2>Bring in a manuscript</h2>
            <p>Word, EPUB, Markdown, HTML or plain text. Chapters are found by their headings.</p>
          </div>
          <Button icon="download-simple" onclick={() => ask.importFiles()}>Import</Button>
        </li>
        <li>
          <div>
            <h2>Open the library from another device</h2>
            <p>Sign in to the Telegram account, Proton Mail or server it syncs with.</p>
          </div>
          <Button icon="cloud" onclick={() => workspace.show({ name: 'settings', section: 'sync' })}>Connect</Button>
        </li>
      </ul>
    </div>
  {:else if top}
    <div class="home">
      {#if books.length}
        <div class="books">
          {#each books as book (book.id)}
            {const meta = $derived(about[book.id])}
            <button type="button" onclick={() => workspace.open(book.id)}>
              <Cover title={book.title} author={meta?.author} color={book.color} picture={meta?.cover} />
              <span class="name">{book.title || 'Untitled book'}</span>
            </button>
          {/each}
        </div>
      {/if}
      <h2>Last edited</h2>
      <ul class="recent">
        {#each recent as note (note.id)}
          <li>
            <button type="button" onclick={(e) => workspace.open(note.id, { beside: e.ctrlKey || e.metaKey })}>
              <Icon name={noteIcon(note) ?? 'file-text'} />
              <span class="title">{note.title || 'Untitled'}</span>
              <span class="path">{note.path.map((c) => c.title || 'Protected note').join(' / ')}</span>
              <span class="when">{ago(note.editedAt)}</span>
            </button>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .first {
    max-width: 640px;
    margin: 0 auto;
    padding: 15vh 32px 64px;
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
    max-width: 44ch;
    margin-top: 3px;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .home {
    max-width: 880px;
    margin: 0 auto;
    padding: 40px 32px 80px;
  }
  .books {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
    gap: 28px 24px;
    margin-bottom: 48px;
  }
  .books button {
    display: grid;
    gap: 10px;
    align-content: start;
    text-align: left;
  }
  .books :global(.cover) {
    transition: translate var(--calm) var(--ease);
  }
  .books button:hover :global(.cover) {
    translate: 0 -3px;
  }
  .name {
    font-weight: 560;
    line-height: 1.3;
  }
  .home h2 {
    font-size: var(--t-4);
  }
  .recent {
    margin: 8px -12px 0;
  }
  .recent button {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    height: 38px;
    padding: 0 12px;
    border-radius: var(--r-2);
    text-align: left;
  }
  .recent button:hover {
    background: var(--panel);
  }
  .recent :global(svg) {
    color: var(--ink-2);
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
