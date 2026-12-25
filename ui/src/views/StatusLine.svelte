<script lang="ts">
  import { untrack } from 'svelte';
  import { call, today } from '../lib/api';
  import { library } from '../lib/state/library.svelte';
  import { outlines, type Outline } from '../lib/state/outline.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import type { Pane } from '../lib/state/workspace.svelte';
  import type { WritingDay } from '../lib/types';
  import { openMenu } from '../lib/ui/menu.svelte';
  import StatusMark, { STATUSES, statusLabel } from '../lib/ui/StatusMark.svelte';
  import { tip } from '../lib/ui/tip.svelte';
  import { number, pages, plural } from '../lib/words';

  let { session, pane, book }: { session: NoteSession; pane: Pane; book: string | null } = $props();

  let days = $state.raw<WritingDay[]>([]);
  let outline = $state.raw<Outline | null>(null);

  $effect(() => {
    void library.revision;
    const day = today();
    void call<WritingDay[]>('writing.days', { from: day, to: day }).then((found) => (days = found), () => {});
  });
  $effect(() => {
    if (!book) {
      outline = null;
      return;
    }
    const used = untrack(() => outlines.use(book));
    outline = used;
    return () => outlines.release(used);
  });

  const added = $derived(days.reduce((sum, d) => sum + d.added, 0));
  const removed = $derived(days.reduce((sum, d) => sum + d.removed, 0));
  const written = $derived(Math.max(0, added - removed));
  const goal = $derived(settings.all.dailyGoal);
  const text = $derived(session.note?.kind === 'text');
  /** Counted for those who write a book or have set themselves a goal. */
  const counts = $derived(session.chapter || goal > 0);

  function choose(event: MouseEvent) {
    const now = session.meta.status;
    openMenu(event.currentTarget as HTMLElement, [
      ...STATUSES.map(({ value, label }) => ({ label, checked: now === value, run: () => session.set({ status: value }) })),
      'line',
      { label: 'No status', checked: !now, run: () => attempt(() => session.set({ status: null })) },
    ]);
  }
</script>

{#if text || counts}
  <footer>
    <div class="line">
      {#if text}
        <span class="numeral">
          {pane.selected ? `${number(pane.selected)} of ` : ''}{plural(session.words, 'word')}{#if session.meta.goal}<span class="quiet">
              / {number(session.meta.goal)}</span
            >{/if}
        </span>
        {#if session.chapter}
          <button type="button" onclick={choose}><StatusMark status={session.meta.status} /> {statusLabel(session.meta.status)}</button>
        {/if}
      {/if}
      <span class="space"></span>
      {#if counts}
        <span class="numeral" {@attach tip(`${number(added)} words written, ${number(removed)} taken out`)}>
          Today {number(written)}{#if goal}<span class="quiet"> / {number(goal)}</span>{/if}
        </span>
      {/if}
      {#if session.chapter && outline?.words}
        <span class="numeral book">Book {number(outline.words)} words, {plural(pages(outline.words), 'page')}</span>
      {/if}
    </div>
  </footer>
{/if}

<style>
  footer {
    flex: none;
    container-type: inline-size;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 18px;
    height: 30px;
    padding: 0 16px;
    font-size: var(--t-2);
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
  }
  .space {
    flex: 1;
  }
  button {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 7px;
    margin: 0 -7px;
    border-radius: var(--r-2);
  }
  button:hover {
    background: var(--well);
    color: var(--ink);
  }
  @container (max-width: 520px) {
    .book {
      display: none;
    }
  }
  @media print {
    footer {
      display: none;
    }
  }
</style>
