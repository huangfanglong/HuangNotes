<script lang="ts">
  import { call } from '../lib/api';
  import { ROWS } from '../lib/editor/paste';
  import { listIcon } from '../lib/icons';
  import { addMenu, insideMenu, removeRow, rowMenu } from '../lib/rowmenu';
  import { library, type TreeRow } from '../lib/state/library.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { where, workspace, type Where } from '../lib/state/workspace.svelte';
  import type { Place } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { menu, openMenu, type MenuEntry } from '../lib/ui/menu.svelte';
  import StatusMark from '../lib/ui/StatusMark.svelte';

  let { top }: { top: string } = $props();

  /** Every line has this height, so only those in view have to exist. */
  const LINE = 30;
  const MORE = 8;

  let box = $state<HTMLElement>();
  let height = $state(600);
  let scroll = $state(0);
  let cursor = $state<string | null>(null);
  let renaming = $state<string | null>(null);
  let dragged = $state<TreeRow | null>(null);
  let drop = $state<{ key: string; where: 'before' | 'inside' | 'after' } | null>(null);
  let opening: ReturnType<typeof setTimeout> | undefined;

  const rows = $derived(library.rows(top));
  const loaded = $derived(library.children.has(top));
  const first = $derived(Math.max(0, Math.floor(scroll / LINE) - MORE));
  const shown = $derived(rows.slice(first, first + Math.ceil(height / LINE) + 2 * MORE));
  const selected = $derived(workspace.selected);
  const active = $derived(cursor ?? selected);

  $effect(() => {
    if (!library.children.has(top)) void attempt(() => library.load([top]));
  });

  // Bring the open note into view, but leave the tree alone while it is used.
  $effect(() => {
    const key = selected;
    if (!key || !box || box.contains(document.activeElement)) return;
    const index = rows.findIndex((r) => r.key === key);
    if (index >= 0) show(index);
  });

  // The line that was marked for its menu, unless the keys are used in the tree.
  $effect(() => {
    if (!menu.open && !box?.contains(document.activeElement)) cursor = null;
  });

  /** Ids that other attributes point to can't hold spaces or slashes. */
  const rowId = (key: string) => `row-${key.replaceAll('/', '-')}`;

  function show(index: number) {
    if (!box) return;
    const at = index * LINE;
    if (at < box.scrollTop + LINE) box.scrollTop = Math.max(0, at - LINE * 2);
    else if (at + LINE * 2 > box.scrollTop + box.clientHeight) box.scrollTop = at - box.clientHeight + LINE * 3;
  }

  function open(item: TreeRow, where: Where) {
    cursor = null;
    workspace.open(item.row.id, { key: item.key, where });
  }

  const toggle = (item: TreeRow) => attempt(() => library.unfold(item.key, !item.open));

  function menuFor(item: TreeRow) {
    return rowMenu(item.row, item.key, () => (renaming = item.key));
  }

  function onkeydown(event: KeyboardEvent) {
    if (renaming || (event.target as HTMLElement).closest('input')) return;
    const at = rows.findIndex((r) => r.key === active);
    const item = rows[at];
    const go = (index: number) => {
      const next = rows[Math.max(0, Math.min(rows.length - 1, index))];
      if (!next) return;
      cursor = next.key;
      show(rows.indexOf(next));
    };
    const page = Math.floor(height / LINE) - 1;
    switch (event.key) {
      case 'ArrowDown': go(at + 1); break;
      case 'ArrowUp': go(at - 1); break;
      case 'PageDown': go(at + page); break;
      case 'PageUp': go(at - page); break;
      case 'Home': go(0); break;
      case 'End': go(rows.length - 1); break;
      case 'ArrowRight':
        if (item?.row.hasChildren && !item.open) void toggle(item);
        else go(at + 1);
        break;
      case 'ArrowLeft':
        if (item?.open) void toggle(item);
        else if (item) go(rows.findIndex((r) => r.key === item.key.slice(0, item.key.lastIndexOf('/'))));
        break;
      case 'Enter': if (item) open(item, event.ctrlKey || event.metaKey ? 'tab' : 'here'); break;
      case 'F2': if (item && !item.row.locked) renaming = item.key; break;
      case 'Delete': if (item) { go(at + 1 < rows.length ? at + 1 : at - 1); void removeRow(item.row); } break;
      case 'ContextMenu':
        if (item) openMenu(box!.querySelector<HTMLElement>(`[data-key="${CSS.escape(item.key)}"]`)!, menuFor(item));
        else openMenu(box!, addMenu());
        break;
      default: {
        // Typing a letter jumps to the next title that starts with it.
        if (event.key.length !== 1 || event.ctrlKey || event.metaKey || event.altKey) return;
        const starts = (r: TreeRow) => r.row.title.toLowerCase().startsWith(event.key.toLowerCase());
        const next = rows.findIndex((r, i) => i > at && starts(r));
        const again = next >= 0 ? next : rows.findIndex(starts);
        if (again >= 0) go(again);
      }
    }
    event.preventDefault();
    event.stopPropagation();
  }

  async function rename(item: TreeRow, title: string) {
    renaming = null;
    box?.focus();
    if (title.trim() !== item.row.title) await attempt(() => call('note.rename', { id: item.row.id, title }));
  }

  function editName(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  function ondragstart(event: DragEvent, item: TreeRow) {
    dragged = item;
    const { id, parent, title, kind } = item.row;
    event.dataTransfer!.setData(ROWS, JSON.stringify([{ id, parent, title, kind }]));
    event.dataTransfer!.setData('text/plain', title);
    event.dataTransfer!.effectAllowed = 'all';
  }

  function ondragover(event: DragEvent, item: TreeRow) {
    if (!dragged) return;
    // Nothing goes into itself or into what it holds.
    if (item.key === dragged.key || item.key.startsWith(`${dragged.key}/`)) {
      drop = null;
      return;
    }
    event.preventDefault();
    event.dataTransfer!.dropEffect = event.ctrlKey || event.altKey ? 'copy' : 'move';
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const part = (event.clientY - box.top) / box.height;
    const where = part < 0.28 ? 'before' : part > 0.72 && !item.open ? 'after' : 'inside';
    if (drop?.key === item.key && drop.where === where) return;
    drop = { key: item.key, where };
    clearTimeout(opening);
    if (where === 'inside' && item.row.hasChildren && !item.open) opening = setTimeout(() => void toggle(item), 650);
  }

  async function ondrop(event: DragEvent, item: TreeRow) {
    event.preventDefault();
    const [what, where] = [dragged, drop?.where];
    stop();
    if (!what || !where) return;
    const to = where === 'inside' ? item.row.id : item.row.parent;
    const place: Place = where === 'inside' ? 'last' : where === 'before' ? { before: item.row.id } : { after: item.row.id };
    const { id, parent: from } = what.row;
    await attempt(() =>
      event.ctrlKey || event.altKey ? call('note.place', { id, parent: to, place }) : call('note.move', { id, from, to, place }),
    );
    if (where === 'inside' && !item.open) await library.unfold(item.key, true);
  }

  function stop() {
    clearTimeout(opening);
    dragged = null;
    drop = null;
  }
</script>

{#snippet tool(icon: string, size: number, label: string, item: TreeRow, entries: () => MenuEntry[])}
  <IconButton
    {icon}
    {size}
    {label}
    tabindex={-1}
    onclick={(e) => {
      e.stopPropagation();
      // The line stays marked while the pointer is in the menu.
      cursor = item.key;
      openMenu(e.currentTarget, entries());
    }}
    ondblclick={(e) => e.stopPropagation()}
  />
{/snippet}

{#if loaded && !rows.length}
  <div class="empty">
    {#if top === 'root'}
      <p>No notes yet.</p>
    {:else}
      <p>Nothing inside yet.</p>
      <Button icon="note-pencil" onclick={() => attempt(() => workspace.create(top))}>New note</Button>
    {/if}
  </div>
{:else}
  <div
    bind:this={box}
    bind:clientHeight={height}
    class="tree"
    role="tree"
    aria-label="Notes"
    tabindex="0"
    aria-activedescendant={active ? rowId(active) : undefined}
    onscroll={() => (scroll = box!.scrollTop)}
    onfocusout={(e) => !menu.open && !box!.contains(e.relatedTarget as Node | null) && (cursor = null)}
    {onkeydown}
  >
    <div class="all" style:height="{rows.length * LINE}px">
      {#each shown as item, i (item.key)}
        {const { row, key, depth } = $derived(item)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id={rowId(key)}
          data-key={key}
          class={['row', { selected: key === selected, cursor: key === cursor, outside: row.outside, dragged: dragged?.key === key }]}
          data-drop={drop?.key === key ? drop.where : undefined}
          role="treeitem"
          tabindex="-1"
          aria-level={depth + 1}
          aria-selected={key === selected}
          aria-expanded={row.hasChildren ? item.open : undefined}
          style:top="{(first + i) * LINE}px"
          style:--depth={depth}
          draggable={renaming !== key}
          onclick={(e) => open(item, where(e))}
          ondblclick={() => row.hasChildren && void toggle(item)}
          onauxclick={(e) => e.button === 1 && open(item, where(e))}
          oncontextmenu={(e) => {
            cursor = key;
            openMenu(e, menuFor(item));
          }}
          ondragstart={(e) => ondragstart(e, item)}
          ondragover={(e) => ondragover(e, item)}
          ondrop={(e) => ondrop(e, item)}
          ondragend={stop}
        >
          <button
            type="button"
            class={['fold', { open: item.open }]}
            tabindex="-1"
            aria-hidden="true"
            style:visibility={row.hasChildren ? 'visible' : 'hidden'}
            onclick={(e) => {
              e.stopPropagation();
              void toggle(item);
            }}
            ondblclick={(e) => e.stopPropagation()}
          >
            <Icon name="caret-right" size={12} />
          </button>
          <span class="icon"><Icon name={listIcon(row)} size={16} /></span>
          {#if renaming === key}
            <!-- svelte-ignore a11y_autofocus -->
            <input
              value={row.title}
              aria-label="Title"
              {@attach editName}
              onclick={(e) => e.stopPropagation()}
              onblur={(e) => renaming === key && void rename(item, e.currentTarget.value)}
              onkeydown={(e) => {
                e.stopPropagation();
                if (e.key === 'Enter') void rename(item, e.currentTarget.value);
                if (e.key === 'Escape') renaming = null;
              }}
            />
          {:else}
            <span class={['title', { nameless: !row.title }]}>{row.locked ? 'Protected note' : row.title || 'Untitled'}</span>
            {#if row.places > 1}<span class="places" title="In {row.places} places"><Icon name="copy-simple" size={13} /></span>{/if}
            {#if row.status}<span class="status"><StatusMark status={row.status} size={11} /></span>{/if}
            <span class="tools">
              {@render tool('plus', 15, 'New inside', item, () => [{ heading: 'New inside' }, ...insideMenu(row, key)])}
              {@render tool('dots-three', 17, 'More', item, () => menuFor(item))}
            </span>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .tree {
    flex: 1;
    min-height: 0;
    overflow: hidden auto;
    padding: 0 8px 24px;
  }
  .tree:focus-visible {
    outline: none;
  }
  .all {
    position: relative;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 4px 0 calc(var(--depth) * 15px + 2px);
    border-radius: var(--r-1);
    /* Long chapter titles fit better in a narrower cut of the same face. */
    font-stretch: 91%;
    font-size: 0.875rem;
    --status-ground: var(--side);
  }
  .row:hover,
  .row.cursor {
    background: var(--side-over);
    --status-ground: var(--side-over);
  }
  .tree:focus-visible .row.cursor,
  .tree:focus-visible:not(:has(.cursor)) .row.selected {
    outline: 2px solid var(--ink);
    outline-offset: -2px;
  }
  /* The open note is as light as its page. */
  .row.selected {
    background: var(--label);
    color: var(--ink);
    font-weight: 560;
    --status-ground: var(--label);
  }
  .row.dragged {
    opacity: 0.45;
  }
  .row[data-drop='inside'] {
    outline: 2px solid var(--ink);
    outline-offset: -2px;
  }
  .row[data-drop='before']::before,
  .row[data-drop='after']::before {
    content: '';
    position: absolute;
    left: calc(var(--depth) * 15px + 20px);
    right: 0;
    height: 2px;
    background: var(--ink);
  }
  .row[data-drop='before']::before {
    top: -1px;
  }
  .row[data-drop='after']::before {
    bottom: -1px;
  }
  .fold {
    display: grid;
    place-items: center;
    width: 18px;
    height: 24px;
    flex: none;
    margin-right: -3px;
    opacity: 0.8;
  }
  .fold :global(svg) {
    transition: rotate var(--quick);
  }
  .fold.open :global(svg) {
    rotate: 90deg;
  }
  .icon {
    flex: none;
    color: var(--ink-3);
  }
  .selected .icon {
    color: inherit;
  }
  .title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nameless {
    font-style: italic;
    opacity: 0.8;
  }
  .outside:not(.selected) {
    color: var(--ink-2);
  }
  .places,
  .status {
    flex: none;
    color: var(--ink-3);
  }
  .status {
    padding-right: 5px;
  }
  .tools {
    display: none;
    flex: none;
  }
  .row:hover .tools,
  .row:focus-within .tools {
    display: flex;
  }
  .row:hover :is(.status, .places) {
    display: none;
  }
  .tools :global(button) {
    width: 24px;
    height: 24px;
  }
  .row.selected .tools :global(button) {
    color: var(--ink);
  }
  .row.selected .tools :global(button:hover) {
    background: color-mix(in oklab, var(--ink) 12%, var(--label));
    color: var(--ink);
  }
  input {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--r-1);
    background: var(--label);
    color: var(--ink);
    font-weight: 400;
  }
  .empty {
    display: grid;
    flex: 1;
    align-content: start;
    justify-items: start;
    gap: 12px;
    padding: 18px 16px;
    color: var(--ink-2);
  }
</style>
