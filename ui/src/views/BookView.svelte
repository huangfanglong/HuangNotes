<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import { PICTURES, addMedia, call } from '../lib/api';
  import { noteIcon } from '../lib/icons';
  import { kindsMenu, removeRow } from '../lib/rowmenu';
  import { library } from '../lib/state/library.svelte';
  import { outlines, type Outline } from '../lib/state/outline.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { OutlineRow, Row } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import Cover from '../lib/ui/Cover.svelte';
  import { ask } from '../lib/ui/dialogs.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';
  import StatusMark, { STATUSES, statusLabel } from '../lib/ui/StatusMark.svelte';
  import { number, pages, plural } from '../lib/words';
  import Edge from './Edge.svelte';
  import WritingDays from './WritingDays.svelte';

  let { session, title }: { session: NoteSession; title: Snippet } = $props();

  let outline = $state.raw<Outline | null>(null);
  let dragged = $state<OutlineRow | null>(null);
  let over = $state<string | null>(null);

  $effect(() => {
    const used = untrack(() => outlines.use(session.id));
    outline = used;
    return () => outlines.release(used);
  });

  const meta = $derived(session.meta);
  const chapters = $derived(outline?.rows.filter((row) => !row.outside) ?? []);
  const aside = $derived(outline?.rows.filter((row) => row.outside && row.depth === 1) ?? []);
  const words = $derived(outline?.words ?? 0);
  const top = $derived(chapters.filter((row) => row.depth === 1).length);
  /** Where writing went on last; an empty chapter only if there is no other. */
  const latest = $derived.by(() => {
    const all = [...(outline?.manuscript ?? [])].sort((a, b) => b.editedAt - a.editedAt);
    return all.find((row) => row.words > 0) ?? all.at(-1);
  });
  const showPov = $derived(chapters.some((row) => row.pointOfView));
  const showTime = $derived(chapters.some((row) => row.storyTime));

  const name = (row: { locked: boolean; title: string }) => (row.locked ? 'Protected note' : row.title || 'Untitled');

  // What is kept beside the manuscript, two levels deep: shelves and their notes.
  $effect(() => {
    const parents = aside.map((row) => row.id);
    void attempt(async () => {
      await library.load(parents.filter((id) => !library.children.has(id)));
      const inner = parents.flatMap((id) => library.children.get(id) ?? []).filter((row) => row.hasChildren);
      await library.load(inner.map((row) => row.id).filter((id) => !library.children.has(id)));
    });
  });
  const shelves = $derived.by(() => {
    const out: { shelf: { id: string; title: string; locked: boolean }; notes: Row[] }[] = [];
    for (const top of aside) {
      const inside = library.children.get(top.id) ?? [];
      const loose = inside.filter((row) => !library.children.get(row.id)?.length && !row.hasChildren && !row.icon);
      for (const row of inside) if (!loose.includes(row)) out.push({ shelf: row, notes: library.children.get(row.id) ?? [] });
      if (loose.length || !inside.length) out.push({ shelf: top, notes: loose });
    }
    return out;
  });

  /** Continues the way the chapters are named so far. */
  function nextTitle(): string {
    const titles = chapters.filter((row) => row.depth === 1).map((row) => row.title);
    if (!titles.length) return 'Chapter 1';
    const last = titles.at(-1)!.match(/^(.*?)(\d+)(\D{0,2})$/);
    return last ? `${last[1]}${Number(last[2]) + 1}${last[3]}` : '';
  }

  async function addChapter() {
    await attempt(async () => {
      const last = chapters.filter((row) => row.depth === 1).at(-1);
      const id = await library.create(session.id, 'text', nextTitle(), { place: last ? { after: last.id } : 'first' });
      workspace.open(id);
    });
  }

  async function chooseCover() {
    const file = (await attempt(() => addMedia(PICTURES, false)))?.[0];
    if (file) await session.set({ cover: file.hash });
  }

  function coverMenu(event: MouseEvent) {
    if (!meta.cover) return void chooseCover();
    openMenu(event.currentTarget as HTMLElement, [
      { label: 'Choose another picture', icon: 'image', run: chooseCover },
      { label: 'Remove the picture', icon: 'trash', run: () => session.set({ cover: null }) },
    ]);
  }

  function chooseStatus(event: MouseEvent, row: OutlineRow) {
    const set = (status: OutlineRow['status']) => () => attempt(() => library.setMeta(row.id, { status }));
    openMenu(event.currentTarget as HTMLElement, [
      ...STATUSES.map(({ value, label }) => ({ label, checked: row.status === value, run: set(value) })),
      'line',
      { label: 'No status', checked: !row.status, run: set(null) },
    ]);
  }

  function setGoal(event: Event) {
    const field = event.currentTarget as HTMLInputElement;
    const goal = Number(field.value.replace(/\D/g, ''));
    void session.set({ goal: goal || null });
    field.value = goal ? number(goal) : '';
  }

  const setSynopsis = (row: OutlineRow, text: string) => {
    if (text.trim() !== (row.synopsis ?? '')) void attempt(() => library.setMeta(row.id, { synopsis: text.trim() || null }));
  };

  async function drop(row: OutlineRow) {
    const what = dragged;
    dragged = null;
    over = null;
    if (!what || what.id === row.id) return;
    // Dropped on a chapter below, it goes after that one; above, before it.
    const down = chapters.indexOf(what) < chapters.indexOf(row);
    const place = down ? { after: row.id } : { before: row.id };
    await attempt(() => call('note.move', { id: what.id, from: what.parent, to: row.parent, place }));
  }

  /** Moves a chapter with the keyboard. */
  async function shift(row: OutlineRow, by: number) {
    const siblings = chapters.filter((r) => r.parent === row.parent);
    const other = siblings[siblings.indexOf(row) + by];
    if (!other) return;
    const place = by > 0 ? { after: other.id } : { before: other.id };
    await attempt(() => call('note.move', { id: row.id, from: row.parent, to: row.parent, place }));
  }

  function details() {
    settings.set('aside', true);
    settings.set('asideTab', 'details');
  }
</script>

<div class="scroll" data-scroller>
  <div class="book">
    <header>
      <button type="button" class="cover" aria-label={meta.cover ? 'Change the cover' : 'Add a cover picture'} onclick={coverMenu}>
        <Cover title={session.title} author={meta.author} color={meta.color} picture={meta.cover} />
      </button>
      <div class="about">
        <div class="name">{@render title()}</div>
        <input
          class="author"
          value={meta.author ?? ''}
          placeholder="Author"
          aria-label="Author"
          onchange={(e) => session.set({ author: e.currentTarget.value.trim() || null })}
        />
        <p class="facts numeral">
          {plural(words, 'word')}, {plural(pages(words), 'page')}, {plural(top, 'chapter')}
        </p>
        <label class="goal">
          Goal
          <input class="numeral" inputmode="numeric" value={meta.goal ? number(meta.goal) : ''} placeholder="none" onchange={setGoal} />
          words
          {#if meta.goal && words < meta.goal}<span class="quiet numeral">{number(meta.goal - words)} to go</span>{/if}
        </label>
        <div class="actions">
          {#if latest}
            <Button kind="solid" icon="pencil-simple" onclick={() => workspace.open(latest.id)}>{latest.title ? `Continue “${latest.title}”` : 'Continue'}</Button>
            <Button icon="book-open-text" onclick={() => workspace.show({ name: 'read', id: session.id })}>Read</Button>
            <Button icon="export" onclick={() => ask.exportNote(session.id)}>Export</Button>
          {:else}
            <Button kind="solid" icon="plus" onclick={addChapter}>Write the first chapter</Button>
          {/if}
          <Button icon="info" onclick={details}>Book details</Button>
        </div>
      </div>
    </header>

    {#if chapters.length}
      <div class="edge">
        <Edge book={session.id} current={null} goal={meta.goal} tall />
        <p class="legend">
          {#each STATUSES as { value, label } (value)}<span><StatusMark status={value} /> {label}</span>{/each}
        </p>
      </div>

      <section aria-labelledby="chapters">
        <div class="heading">
          <h2 id="chapters">Manuscript</h2>
          <Button icon="arrows-clockwise" onclick={() => workspace.show({ name: 'find', id: session.id })}>Find and replace</Button>
        </div>
        <table>
          <thead>
            <tr>
              <th>Chapter</th>
              <th class="synopsis">What happens</th>
              {#if showPov}<th>Point of view</th>{/if}
              {#if showTime}<th>When</th>{/if}
              <th class="count">Words</th>
              <th class="tools"><span class="hidden-label">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each chapters as row (`${row.parent}/${row.id}`)}
              <tr
                class={{ over: over === row.id && dragged?.id !== row.id, down: dragged && chapters.indexOf(dragged) < chapters.indexOf(row), dragged: dragged?.id === row.id }}
                draggable="true"
                ondragstart={(e) => {
                  if ((e.target as HTMLElement).closest('textarea')) return e.preventDefault();
                  dragged = row;
                  e.dataTransfer!.effectAllowed = 'move';
                }}
                ondragover={(e) => dragged && (e.preventDefault(), (over = row.id))}
                ondragend={() => ((dragged = null), (over = null))}
                ondrop={(e) => (e.preventDefault(), void drop(row))}
              >
                <td>
                  <span class="chapter" style:padding-left="{(row.depth - 1) * 18}px">
                    <button type="button" class="status" aria-label="Status: {statusLabel(row.status)}" onclick={(e) => chooseStatus(e, row)}>
                      <StatusMark status={row.status} size={13} />
                    </button>
                    <button
                      type="button"
                      class="open"
                      onclick={(e) => workspace.open(row.id, { beside: e.ctrlKey || e.metaKey })}
                      onkeydown={(e) => {
                        const by = e.altKey ? { ArrowDown: 1, ArrowUp: -1 }[e.key] : undefined;
                        if (by) (e.preventDefault(), void shift(row, by));
                      }}
                    >
                      {row.locked ? 'Protected note' : row.title || 'Untitled'}
                    </button>
                  </span>
                </td>
                <td class="synopsis">
                  <textarea
                    rows="1"
                    value={row.synopsis ?? ''}
                    aria-label="What happens in {row.title}"
                    placeholder="…"
                    onblur={(e) => setSynopsis(row, e.currentTarget.value)}
                  ></textarea>
                </td>
                {#if showPov}<td>{row.pointOfView ?? ''}</td>{/if}
                {#if showTime}<td>{row.storyTime ?? ''}</td>{/if}
                <td class="count numeral">
                  {number(row.words)}{#if row.goal}<span class="quiet"> / {number(row.goal)}</span>{/if}
                </td>
                <td class="tools">
                  <IconButton
                    icon="dots-three"
                    label="More"
                    onclick={(e) =>
                      openMenu(
                        e.currentTarget,
                        [
                          { label: 'New below', icon: 'plus', items: kindsMenu(row.parent, row.id) },
                          { label: 'New scene inside', icon: 'plus', run: () => attempt(() => workspace.create(row.id)) },
                          'line',
                          { label: 'Move up', shortcut: 'Alt+↑', run: () => shift(row, -1) },
                          { label: 'Move down', shortcut: 'Alt+↓', run: () => shift(row, 1) },
                          { label: 'Keep out of the manuscript', icon: 'eye-slash', run: () => attempt(() => library.setMeta(row.id, { include: false })) },
                          'line',
                          { label: 'Move to trash', icon: 'trash', danger: true, run: () => removeRow({ ...row, places: 1 } as unknown as Row) },
                        ],
                        'right',
                      )}
                  />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        <button type="button" class="add" onclick={addChapter}><Icon name="plus" size={16} /> Add a chapter</button>
      </section>

      <WritingDays book={session.id} />
    {/if}

    {#if aside.length}
      <section aria-labelledby="notes">
        <h2 id="notes">Beside the manuscript</h2>
        {#each shelves as { shelf, notes } (shelf.id)}
          <div class="shelf">
            <button type="button" class="open" onclick={(e) => workspace.open(shelf.id, { beside: e.ctrlKey || e.metaKey })}>{name(shelf)}</button>
            <ul>
              {#each notes as row (row.id)}
                <li>
                  <button type="button" onclick={(e) => workspace.open(row.id, { beside: e.ctrlKey || e.metaKey })}>
                    <Icon name={noteIcon(row) ?? (row.hasChildren ? 'folder' : 'file-text')} size={17} />
                    {name(row)}
                  </button>
                </li>
              {/each}
              <li><IconButton icon="plus" size={16} label="New note in {name(shelf)}" onclick={() => attempt(() => workspace.create(shelf.id))} /></li>
            </ul>
          </div>
        {/each}
      </section>
    {/if}
  </div>
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    container-type: inline-size;
  }
  .book {
    display: grid;
    gap: 40px;
    max-width: 1020px;
    margin: 0 auto;
    padding: 36px 32px 96px;
  }
  header {
    display: flex;
    gap: 36px;
  }
  .cover {
    width: 172px;
    flex: none;
    align-self: start;
  }
  .cover > :global(.cover) {
    box-shadow: var(--shadow);
  }
  .about {
    display: grid;
    flex: 1;
    align-content: center;
    gap: 5px;
    min-width: 0;
  }
  .name :global(.title) {
    display: block;
    width: 100%;
    padding: 0 0 0.12em;
    border: 0;
    background: none;
    resize: none;
    overflow: hidden;
    field-sizing: content;
    font-size: var(--t-7);
    font-weight: 680;
    line-height: 1.15;
    letter-spacing: -0.015em;
  }
  .name :global(.title:focus-visible),
  .author:focus-visible,
  .goal input:focus-visible {
    outline: none;
  }
  .author {
    padding: 0;
    border: 0;
    background: none;
    font-size: var(--t-4);
    color: var(--ink-2);
  }
  ::placeholder {
    color: var(--ink-3);
  }
  .facts {
    margin-top: 12px;
  }
  .goal {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  .goal input {
    width: 8ch;
    padding: 0 0 1px;
    border: 0;
    border-bottom: 1px solid var(--line-strong);
    background: none;
    text-align: right;
  }
  .goal input:focus {
    border-color: var(--accent);
  }
  .goal .quiet {
    margin-left: 8px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 16px;
  }
  .actions :global(span) {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    margin-top: 10px;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  .legend span {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  h2 {
    font-size: var(--t-5);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    padding: 6px 10px 6px 0;
    border-bottom: 1px solid var(--line-strong);
    font-size: var(--t-2);
    font-weight: 560;
    text-align: left;
    color: var(--ink-3);
  }
  td {
    height: 38px;
    padding: 5px 10px 5px 0;
    border-bottom: 1px solid var(--line);
    vertical-align: middle;
  }
  tr.dragged {
    opacity: 0.4;
  }
  tr.over td {
    box-shadow: inset 0 2px var(--accent);
  }
  tr.over.down td {
    box-shadow: inset 0 -2px var(--accent);
  }
  .chapter {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .status {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: var(--r-2);
    color: var(--ink-2);
  }
  .status:hover {
    background: var(--well);
  }
  .open {
    font-weight: 560;
    text-align: left;
  }
  .open:hover {
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  .synopsis {
    width: 46%;
  }
  td textarea {
    display: block;
    width: 100%;
    padding: 3px 6px;
    margin-left: -6px;
    border: 0;
    border-radius: var(--r-1);
    background: none;
    resize: none;
    field-sizing: content;
    font-size: var(--t-2);
    line-height: 1.45;
    color: var(--ink-2);
  }
  td textarea:hover {
    background: var(--panel);
  }
  td textarea:focus {
    outline: 1px solid var(--accent);
    background: var(--page);
    color: var(--ink);
  }
  .count {
    text-align: right;
    white-space: nowrap;
  }
  .tools {
    width: 34px;
    padding-right: 0;
  }
  td.tools :global(button) {
    opacity: 0;
  }
  tr:hover td.tools :global(button),
  td.tools :global(button:focus-visible) {
    opacity: 1;
  }
  .add {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    margin-left: 5px;
    color: var(--ink-2);
  }
  .add:hover {
    color: var(--accent);
  }
  .shelf {
    display: grid;
    grid-template-columns: 170px 1fr;
    align-items: baseline;
    padding: 5px 0;
    border-bottom: 1px solid var(--line);
  }
  .shelf:first-of-type {
    margin-top: 10px;
    border-top: 1px solid var(--line);
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
  }
  li button {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 10px 0 8px;
    border-radius: var(--r-2);
  }
  li button:hover {
    background: var(--panel);
  }
  li :global(svg) {
    color: var(--ink-2);
  }
  @container (max-width: 700px) {
    header {
      flex-direction: column;
      gap: 20px;
    }
    .synopsis {
      display: none;
    }
  }
</style>
