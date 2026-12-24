<script lang="ts">
  import { untrack } from 'svelte';
  import { commands, toggleFocus } from '../lib/commands';
  import { rowMenu } from '../lib/rowmenu';
  import { sessions, type NoteSession } from '../lib/state/session.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { workspace, type Pane } from '../lib/state/workspace.svelte';
  import type { Row } from '../lib/types';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';
  import Edge from './Edge.svelte';
  import FindView from './FindView.svelte';
  import NoteView from './NoteView.svelte';
  import ReadView from './ReadView.svelte';
  import SettingsView from './SettingsView.svelte';
  import StartView from './StartView.svelte';
  import StatusLine from './StatusLine.svelte';
  import TrashView from './TrashView.svelte';

  let { pane, index, ontree, narrow }: { pane: Pane; index: number; ontree: () => void; narrow: boolean } = $props();

  let session = $state.raw<NoteSession | null>(null);
  const view = $derived(pane.view);
  const id = $derived('id' in view ? view.id : null);

  $effect(() => {
    if (!id) {
      session = null;
      return;
    }
    const used = untrack(() => sessions.use(id));
    session = used;
    return () => void sessions.release(used);
  });

  const active = $derived(index === workspace.active);
  const note = $derived(session?.note);

  // The tree and the strip follow the note in the active pane.
  $effect(() => {
    if (!active) return;
    if (note) untrack(() => void workspace.locate(note));
    else if (!id) workspace.book = null;
  });

  const path = $derived(note?.places[0] ?? []);
  const book = $derived.by(() => {
    if (note?.kind === 'book') return note.id;
    return path.find((c) => c.kind === 'book')?.id ?? null;
  });
  const outside = $derived(note?.meta.include === false);

  const title = $derived(
    { start: 'Start', trash: 'Trash', settings: 'Settings', find: 'Find and replace', graph: 'Connections', read: '', note: '' }[view.name],
  );

  $effect(() => {
    if (active) document.title = session?.title ? `${session.title} – HuangNotes` : title ? `${title} – HuangNotes` : 'HuangNotes';
  });

  function more(event: MouseEvent) {
    if (!note) return;
    const parent = workspace.selected?.split('/').at(-2) ?? path.at(-1)?.id ?? 'root';
    const row: Row = {
      ...note,
      parent,
      hasChildren: true,
      places: note.places.length,
      icon: note.meta.icon ?? null,
      color: note.meta.color ?? null,
      status: note.meta.status ?? null,
      outside,
    };
    const actions = commands.filter((c) => ['Show connections', 'Keep a version'].includes(c.label));
    openMenu(
      event.currentTarget as HTMLElement,
      [
        ...actions.map((c) => ({ label: c.label, icon: c.icon, shortcut: c.shortcut, run: c.run })),
        'line',
        ...rowMenu(row, workspace.selected ?? note.id, () => document.querySelector<HTMLElement>('[data-title]')?.focus()),
      ],
      'right',
    );
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class={{ active: active && workspace.panes.length > 1 }}
  aria-label={session?.title || title}
  onfocusin={() => (workspace.active = index)}
  onpointerdown={() => (workspace.active = index)}
>
  {#if !workspace.focus}
    <header>
      {#if index === 0}
        <IconButton icon="sidebar-simple" label={settings.all.sidebar && !narrow ? 'Hide the tree' : 'Show the tree'} shortcut="Mod+B" onclick={ontree} />
      {/if}
      <IconButton icon="arrow-left" label="Back" shortcut="Alt+ArrowLeft" disabled={!pane.back.length} onclick={() => pane.step('back')} />
      <IconButton icon="arrow-right" label="Forward" shortcut="Alt+ArrowRight" disabled={!pane.forward.length} onclick={() => pane.step('forward')} />
      <nav aria-label="Where this note is">
        {#each path as crumb (crumb.id)}
          <button type="button" onclick={() => workspace.open(crumb.id)}>{crumb.title || 'Protected note'}</button><span aria-hidden="true">/</span>
        {/each}
        <span class="here">{session ? session.title || (note?.locked ? 'Protected note' : note ? 'Untitled' : '') : title}</span>
      </nav>
      <div class="tools">
        {#if view.name === 'note' && note}
          <IconButton icon="corners-out" label="Only the page" shortcut="F11" onclick={toggleFocus} />
          {#if workspace.panes.length === 1 && !narrow}
            <IconButton icon="square-split-horizontal" label="Open a second page beside" onclick={() => workspace.show(view, true)} />
          {/if}
          {#if !narrow}
            <IconButton icon="info" label="Side panel" shortcut="Mod+Alt+B" on={settings.all.aside} onclick={() => settings.set('aside', !settings.all.aside)} />
          {/if}
          <IconButton icon="dots-three" label="More" onclick={more} />
        {/if}
        {#if view.name !== 'note' && view.name !== 'start' && pane.back.length && workspace.panes.length === 1}
          <IconButton icon="x" label="Close" onclick={() => pane.step('back')} />
        {/if}
        {#if workspace.panes.length > 1}
          <IconButton icon="x" label="Close this page" onclick={() => workspace.close(index)} />
        {/if}
      </div>
    </header>
    {#if book && view.name === 'note' && session?.chapter}
      <Edge {book} current={id} />
    {:else if view.name === 'read' && note?.kind === 'book'}
      <Edge book={note.id} current={null} {pane} />
    {/if}
  {/if}

  {#if view.name === 'note' && session}
    {#key view.id}
      <NoteView {session} {pane} {active} />
    {/key}
    {#if !workspace.focus && note && !note.locked}<StatusLine {session} {pane} {book} />{/if}
  {:else if view.name === 'read'}
    {#key view.id}<ReadView id={view.id} />{/key}
  {:else if view.name === 'graph'}
    {#await import('../lib/graph/GraphView.svelte') then { default: GraphView }}<GraphView id={view.id} />{/await}
  {:else if view.name === 'find'}
    {#key view.id}<FindView id={view.id} title={session?.title ?? ''} />{/key}
  {:else if view.name === 'trash'}
    <TrashView />
  {:else if view.name === 'settings'}
    <SettingsView section={view.section} />
  {:else if view.name === 'start'}
    <StartView />
  {/if}
</section>

{#if workspace.focus && active}
  <div class="leave"><IconButton icon="corners-in" label="Back to the whole window" shortcut="Escape" onclick={toggleFocus} /></div>
{/if}

<style>
  section {
    position: relative;
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-width: 0;
    height: 100%;
    background: var(--page);
  }
  header {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 44px;
    flex: none;
    padding: 0 8px;
  }
  .active header nav .here {
    color: var(--ink);
  }
  nav {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 5px;
    min-width: 0;
    padding: 0 8px;
    font-size: var(--t-2);
    color: var(--ink-3);
    white-space: nowrap;
  }
  nav button {
    flex: 0 4 auto;
    min-width: 2.5em;
    overflow: hidden;
    text-overflow: ellipsis;
    border-radius: var(--r-1);
  }
  nav button:hover {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  .here {
    flex: 0 1 auto;
    min-width: 4em;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--ink-2);
  }
  .tools {
    display: flex;
    gap: 2px;
  }
  .leave {
    position: fixed;
    top: 8px;
    right: 10px;
    z-index: 50;
    opacity: 0;
    transition: opacity var(--calm);
  }
  .leave:hover,
  .leave:focus-within {
    opacity: 1;
  }
  @media print {
    header {
      display: none;
    }
    section {
      display: block;
      height: auto;
    }
  }
</style>
