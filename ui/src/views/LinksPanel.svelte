<script lang="ts">
  import { call } from '../lib/api';
  import { noteIcon } from '../lib/icons';
  import { library } from '../lib/state/library.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import type { Backlink, Connections, Relation } from '../lib/types';
  import { askText } from '../lib/ui/ask.svelte';
  import Button from '../lib/ui/Button.svelte';
  import { ask } from '../lib/ui/dialogs.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';

  let { session }: { session: NoteSession } = $props();
  const id = $derived(session.id);
  // A chapter's title is an ordinary word too often to look for in the text.
  const mentions = $derived(!session.chapter || !!session.meta.aliases?.length);
  let found = $state.raw<Connections | null>(null);

  $effect(() => {
    void library.revision;
    void attempt(() => call<Connections>('note.connections', { id, mentions })).then((c) => c && (found = c));
  });

  function relate() {
    ask.pick('Relate this note to', 'Choose', [id], async (to) => {
      const labels = await call<string[]>('relation.labels').catch(() => []);
      const label = await askText({
        title: 'How are they related?',
        text: labels.length ? `Used so far: ${labels.slice(0, 8).join(', ')}` : 'For example: sister of, in love with, set in.',
        action: 'Add relation',
      });
      if (label !== null) await attempt(() => call('relation.add', { from: id, to, label }));
    });
  }

  function relationMenu(event: MouseEvent, relation: Relation) {
    openMenu(
      event.currentTarget as HTMLElement,
      [
        {
          label: 'Rename',
          icon: 'pencil-simple',
          run: async () => {
            const label = await askText({ title: 'How are they related?', value: relation.label, action: 'Save' });
            if (label !== null) await attempt(() => call('relation.rename', { id: relation.id, label }));
          },
        },
        { label: 'Remove', icon: 'trash', danger: true, run: () => attempt(() => call('relation.remove', { id: relation.id })) },
      ],
      'right',
    );
  }

  const nothing = $derived(found && !found.linksTo.length && !found.linkedFrom.length && !found.relations.length && !found.mentions.length);
</script>

{#snippet item(note: Backlink)}
  {const word = $derived(note.excerpt.find((p) => p.hit)?.text)}
  <button type="button" class="note" onclick={(e) => workspace.open(note.id, { beside: e.ctrlKey || e.metaKey, jump: word })}>
    <span class="title">
      <Icon name={noteIcon(note) ?? 'file-text'} size={15} />
      {note.title || 'Protected note'}
    </span>
    {#if note.excerpt.length}
      <span class="excerpt">{#each note.excerpt as piece, i (i)}{#if piece.hit}<mark>{piece.text}</mark>{:else}{piece.text}{/if}{/each}</span>
    {:else if note.path.length}
      <span class="path">{note.path.map((c) => c.title).join(' / ')}</span>
    {/if}
  </button>
{/snippet}

{#snippet group(title: string, notes: Backlink[])}
  {#if notes.length}
    <section>
      <h3>{title}</h3>
      {#each notes as note (note.id)}{@render item(note)}{/each}
    </section>
  {/if}
{/snippet}

<div class="actions">
  <Button icon="link-simple" onclick={relate}>Add a relation</Button>
  <Button icon="graph" onclick={() => workspace.show({ name: 'graph', id })}>Map</Button>
</div>

{#if found}
  {#if nothing}
    <p class="quiet">
      Nothing links here yet. Type @ in a text to link a note{session.chapter ? '.' : ', or give this note other names in Details to find where it is mentioned.'}
    </p>
  {/if}
  {#if found.relations.length}
    <section>
      <h3>Relations</h3>
      {#each found.relations as relation (relation.id)}
        <div class="relation">
          <!-- Reads as a sentence from either end: travels with Tuấn; Tuấn owes money to. -->
          <p>
            {#if relation.outgoing}<span class="how">{relation.label || 'related to'}</span>{/if}
            <button type="button" onclick={(e) => workspace.open(relation.note.id, { beside: e.ctrlKey || e.metaKey })}>
              {relation.note.title || 'Protected note'}
            </button>
            {#if !relation.outgoing}<span class="how">{relation.label || 'is related to this'}</span>{/if}
          </p>
          <IconButton icon="dots-three" size={16} label="More" onclick={(e) => relationMenu(e, relation)} />
        </div>
      {/each}
    </section>
  {/if}
  {@render group('Linked from', found.linkedFrom)}
  {@render group('Mentioned in', found.mentions)}
  {@render group('Links to', found.linksTo)}
{/if}

<style>
  .actions {
    display: flex;
    gap: 8px;
    margin-bottom: 14px;
  }
  section {
    margin-top: 18px;
  }
  h3 {
    margin-bottom: 4px;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  .note {
    display: grid;
    gap: 2px;
    width: calc(100% + 16px);
    margin-left: -8px;
    padding: 6px 8px;
    border-radius: var(--r-2);
    text-align: left;
  }
  .note:hover {
    background: var(--well);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 540;
  }
  .excerpt,
  .path {
    display: -webkit-box;
    overflow: hidden;
    font-size: var(--t-2);
    line-height: 1.5;
    color: var(--ink-2);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  mark {
    background: var(--mark-1);
    color: inherit;
  }
  .relation {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
  }
  .how {
    color: var(--ink-2);
  }
  .relation p {
    flex: 1;
    min-width: 0;
  }
  .relation p button {
    text-align: left;
    font-weight: 540;
  }
  .relation p button:hover {
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
</style>
