<script lang="ts">
  import { untrack } from 'svelte';
  import { sessions, type NoteSession } from '../lib/state/session.svelte';
  import { settings, type Settings } from '../lib/state/settings.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import CommentsPanel from './CommentsPanel.svelte';
  import DetailsPanel from './DetailsPanel.svelte';
  import HistoryPanel from './HistoryPanel.svelte';
  import LinksPanel from './LinksPanel.svelte';

  let session = $state.raw<NoteSession | null>(null);
  const id = $derived(workspace.pane.view.name === 'note' ? workspace.noteId : null);

  $effect(() => {
    if (!id) return;
    const used = untrack(() => sessions.use(id));
    session = used;
    return () => void sessions.release(used);
  });

  const tabs: { value: Settings['asideTab']; label: string }[] = [
    { value: 'details', label: 'Details' },
    { value: 'links', label: 'Links' },
    { value: 'history', label: 'History' },
    { value: 'comments', label: 'Comments' },
  ];
  const text = $derived(session?.note?.kind === 'text');
  const shown = $derived(tabs.filter((t) => text || t.value !== 'comments'));
  const tab = $derived(shown.some((t) => t.value === settings.all.asideTab) ? settings.all.asideTab : 'details');

  function onkeydown(event: KeyboardEvent) {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!by) return;
    const next = shown[(shown.findIndex((t) => t.value === tab) + by + shown.length) % shown.length]!;
    settings.set('asideTab', next.value);
    document.getElementById(`tab-${next.value}`)?.focus();
  }
</script>

<aside aria-label="About this note">
  <div class="tabs" role="tablist" tabindex="-1" {onkeydown}>
    {#each shown as { value, label } (value)}
      <button
        type="button"
        id="tab-{value}"
        role="tab"
        aria-selected={tab === value}
        aria-controls="aside"
        tabindex={tab === value ? 0 : -1}
        onclick={() => settings.set('asideTab', value)}>{label}</button
      >
    {/each}
  </div>
  <div id="aside" class="body" role="tabpanel" aria-labelledby="tab-{tab}">
    {#if session?.note && !session.note.locked}
      {#key session.id}
        {#if tab === 'details'}<DetailsPanel {session} />
        {:else if tab === 'links'}<LinksPanel {session} />
        {:else if tab === 'history'}<HistoryPanel {session} />
        {:else}<CommentsPanel pane={workspace.pane} />{/if}
      {/key}
    {/if}
  </div>
</aside>

<style>
  aside {
    display: flex;
    flex-direction: column;
    width: 316px;
    flex: none;
    border-left: 1px solid var(--line);
    background: var(--panel);
  }
  .tabs {
    display: flex;
    gap: 2px;
    height: 44px;
    flex: none;
    align-items: center;
    padding: 0 10px;
  }
  .tabs button {
    height: 28px;
    padding: 0 9px;
    border-radius: var(--r-2);
    font-size: var(--t-2);
    font-weight: 540;
    color: var(--ink-2);
  }
  .tabs button:hover {
    background: var(--well);
  }
  .tabs button[aria-selected='true'] {
    background: var(--page);
    color: var(--ink);
    box-shadow: 0 0 0 1px var(--line);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 18px 40px;
  }
  @media print {
    aside {
      display: none;
    }
  }
</style>
