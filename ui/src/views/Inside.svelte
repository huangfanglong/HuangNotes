<script lang="ts">
  import { listIcon } from '../lib/icons';
  import { kindsMenu, rowMenu } from '../lib/rowmenu';
  import { library } from '../lib/state/library.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { where, workspace } from '../lib/state/workspace.svelte';
  import type { Row } from '../lib/types';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';
  import { plural } from '../lib/words';

  let { session }: { session: NoteSession } = $props();

  /** A folder of thousands is for the tree, which draws only what is in view. */
  const MOST = 200;

  const id = $derived(session.id);
  const rows = $derived(library.children.get(id) ?? []);
  const line = $derived(`${workspace.selected ?? id}/`);

  const open = (row: Row, event: MouseEvent) => workspace.open(row.id, { key: line + row.id, where: where(event) });
</script>

{#if rows.length}
  <section aria-label="Notes inside this one">
    <header>
      <h2>{plural(rows.length, 'note')} inside</h2>
      <IconButton icon="plus" size={16} label="New note inside" onclick={(e) => openMenu(e.currentTarget, kindsMenu(id, undefined, library.inBook(line)), 'right')} />
    </header>
    <ul>
      {#each rows.slice(0, MOST) as row (row.id)}
        <li>
          <button
            type="button"
            onclick={(e) => open(row, e)}
            onauxclick={(e) => e.button === 1 && open(row, e)}
            oncontextmenu={(e) => openMenu(e, rowMenu(row, line + row.id, () => workspace.open(row.id, { key: line + row.id })))}
          >
            <Icon name={listIcon(row)} />
            <span>{row.locked ? 'Protected note' : row.title || 'Untitled'}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if rows.length > MOST}<p>The other {rows.length - MOST} are in the tree.</p>{/if}
  </section>
{/if}

<style>
  section {
    font: var(--t-3) / 1.45 var(--sans);
    letter-spacing: 0;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 0 4px;
    border-top: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: var(--t-2);
    font-weight: 600;
    letter-spacing: 0;
    color: var(--ink-3);
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(230px, 100%), 1fr));
    gap: 0 14px;
    margin: 0 -10px;
    padding: 0;
    list-style: none;
  }
  button {
    display: flex;
    align-items: center;
    gap: 10px;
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
  button span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  p {
    padding-top: 8px;
    color: var(--ink-3);
  }
</style>
