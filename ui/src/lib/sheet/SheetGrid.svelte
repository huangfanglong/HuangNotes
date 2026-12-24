<!--
  @component
  The grid. Only the rows and columns in view are drawn. Names and frozen lines
  are sticky, so the browser moves them without waiting for a script. That
  splits the grid into up to four panes, and outlines are drawn for each.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { askText } from '../ui/ask.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { keys } from '../ui/tip.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { cellName, columnName, contains, isCell, type Range } from './address';
  import { alike, fillAlong, fitColumns, setWidths } from './commands';
  import EntryField from './EntryField.svelte';
  import { COLUMN, HEAD, PAD, ROW, boxOf } from './geometry';
  import { menuFor } from './menus';
  import { aim, onCells, pressGrid, pressGrip, pressHandle } from './pointer';
  import SheetRow from './SheetRow.svelte';
  import { pasteText } from './transfer';
  import { labelOf } from './typing';
  import type { SheetView } from './view.svelte';

  let { view, id }: { view: SheetView; id: string } = $props();

  let scroller = $state.raw<HTMLElement>()!;
  const { entry } = $derived(view);
  const help = $derived(`${id}-help`);
  const active = $derived(view.selection.active);

  // The view scrolls to show a cell, and the browser when a wheel is turned.
  $effect(() => {
    const { x, y } = view;
    if (scroller.scrollLeft !== x) scroller.scrollLeft = x;
    if (scroller.scrollTop !== y) scroller.scrollTop = y;
  });

  function measure(node: HTMLElement) {
    const read = () => {
      view.width = node.clientWidth;
      view.height = node.clientHeight;
    };
    read();
    // Unlike `bind:clientWidth`, this also notices a scrollbar that comes or goes.
    const observer = new ResizeObserver(read);
    observer.observe(node);
    return () => observer.disconnect();
  }

  // A taller window may show past the end of a short sheet.
  $effect(() => {
    void view.width;
    void view.height;
    untrack(() => view.scrolled(view.x, view.y));
  });

  interface Mark {
    range: Range;
    look: 'chosen' | 'cut' | 'filling' | 'mentioned';
  }
  const marks = $derived.by(() => {
    const out: Mark[] = [];
    if (!entry.open || !isCell(view.range)) out.push({ range: view.range, look: 'chosen' });
    if (view.cut) out.push({ range: view.cut.range, look: 'cut' });
    if (view.filling) out.push({ range: view.filling, look: 'filling' });
    for (const range of entry.mentioned) out.push({ range, look: 'mentioned' });
    return out;
  });

  const lastRow = $derived(view.rows - 1);
  const lastCol = $derived(view.columns - 1);
  const panes = $derived.by(() => {
    const { pinnedRows: rows, pinnedColumns: cols } = view;
    return {
      body: { top: rows, left: cols, bottom: lastRow, right: lastCol },
      side: { top: rows, left: 0, bottom: lastRow, right: cols - 1 },
      top: { top: 0, left: cols, bottom: rows - 1, right: lastCol },
      corner: { top: 0, left: 0, bottom: rows - 1, right: cols - 1 },
    };
  });
  const handle = $derived(!view.readonly && !entry.open);
  const gap = $derived((view.edges[view.drawnColumns[0] ?? 0] ?? 0) - view.pinnedWidth);

  const size = (col: number) => view.edges[col + 1]! - view.edges[col]!;

  const clamp = (n: number, least: number, most: number) => Math.max(least, Math.min(most, n));

  /** Where the text field stands: over the cell that is typed into or would be. */
  const spot = $derived.by(() => {
    void view.revision;
    const cell = entry.cell ?? active;
    // Another device may have taken the last rows and columns away.
    const row = Math.min(cell.row, lastRow);
    const col = Math.min(cell.col, lastCol);
    const frozen = { row: row < view.pinnedRows, col: col < view.pinnedColumns };
    const width = size(col);
    let left = view.head + view.edges[col]!;
    let top = HEAD + row * ROW;
    if (!entry.open) {
      // Out of sight, the browser would scroll to it whenever a menu gives the focus back.
      if (!frozen.col) left = clamp(left, view.x + view.head + view.pinnedWidth, view.x + view.width - width);
      if (!frozen.row) top = clamp(top, view.y + HEAD + view.pinnedHeight, view.y + view.height - ROW);
    }
    const room = view.width - (frozen.col ? left : left - view.x) - 4;
    return { left, top, width, frozen, room: Math.max(width, room), bold: view.sheet.cell(row, col)?.bold === true };
  });

  const within = (event: Event, parts: string) => (event.target as HTMLElement).closest(parts) !== null;
  const inField = (event: Event) => within(event, 'textarea');
  /** Parts of the grid that take a press for themselves. */
  const onPart = (event: Event) => within(event, 'textarea, .handle, .grip');

  function onpointerdown(event: PointerEvent) {
    if (!onPart(event)) pressGrid(view, scroller, event);
  }

  function ondblclick(event: MouseEvent) {
    if (onPart(event) || entry.open || !onCells(view, scroller, event)) return;
    if (entry.begin(null, false)) view.hands.focus();
  }

  async function paste() {
    try {
      let html = '';
      let text = '';
      for (const item of await navigator.clipboard.read()) {
        if (item.types.includes('text/html')) html = await (await item.getType('text/html')).text();
        if (item.types.includes('text/plain')) text = await (await item.getType('text/plain')).text();
      }
      pasteText(view, html, text);
    } catch {
      toasts.show(`A menu can't read the clipboard here. Press ${keys('Mod+V')} instead.`);
    }
  }

  async function askWidth() {
    const cols = alike(view, view.range.left);
    const answer = await askText({
      title: cols.length === 1 ? `Width of column ${columnName(cols[0]!)}` : 'Width of the columns',
      label: `In pixels. The usual width is ${COLUMN}.`,
      value: String(size(cols[0]!)),
      action: 'Set width',
    });
    const width = Number(answer);
    if (answer && width > 0) setWidths(view, cols.map((col) => [col, width]));
  }

  function oncontextmenu(event: MouseEvent) {
    // While typing, the browser's own menu has spelling and the like.
    if (inField(event) && entry.open) return;
    entry.finish();
    // From the keyboard it opens on the field, which stands at the selected cell.
    if (!inField(event)) aim(view, scroller, event);
    view.hands.focus();
    openMenu(event, menuFor(view, { clip: (what) => view.hands.clip(what), paste, askWidth }));
  }
</script>

{#snippet name(col: number)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    role="columnheader"
    aria-colindex={col + 1}
    class={['name', { chosen: col >= view.range.left && col <= view.range.right, whole: view.wholeColumns && contains(view.range, view.range.top, col) }]}
    style:width={size(col) === COLUMN ? undefined : `${size(col)}px`}
  >
    {columnName(col)}
    {#if !view.readonly}
      <span class="grip" onpointerdown={(e) => pressGrip(view, e, col)} ondblclick={() => fitColumns(view, alike(view, col))}></span>
    {/if}
  </div>
{/snippet}

{#snippet outlines(pane: Range)}
  {#each marks as { range, look }, i (i)}
    {const box = $derived(boxOf(range, pane, view.edges, view.head))}
    {#if box}
      <div
        class={['mark', look, { away: !view.focused }]}
        data-open={box.open}
        style:left="{box.left}px"
        style:top="{box.top}px"
        style:width="{box.width}px"
        style:height="{box.height}px"
      >
        {#if look === 'chosen' && handle && !/bottom|right/.test(box.open)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span
            class={['handle', { inside: range.bottom === lastRow || range.right === lastCol }]}
            onpointerdown={(e) => pressHandle(view, scroller, e)}
            ondblclick={() => fillAlong(view)}
          ></span>
        {/if}
      </div>
    {/if}
  {/each}
{/snippet}

<p id={help} class="hidden-label">
  Arrow keys move between cells and typing replaces what a cell holds. Press F2 to change it. Press Escape and then Tab to leave the sheet.
</p>

<!-- The field at the end takes the keys for the whole grid. -->
<div
  bind:this={scroller}
  {@attach measure}
  class="window"
  role="presentation"
  style:--row="{ROW}px"
  style:--column="{COLUMN}px"
  style:--pad="{PAD}px"
  style:--head="{view.head}px"
  style:--gap="{gap}px"
  onscroll={() => view.scrolled(scroller.scrollLeft, scroller.scrollTop)}
  {onpointerdown}
  onmousedown={(e) => inField(e) || e.preventDefault()}
  {ondblclick}
  {oncontextmenu}
>
  <div class="canvas" style:width="{view.fullWidth}px" style:height="{view.fullHeight}px">
    <div
      id="{id}-grid"
      class="grid"
      role="grid"
      tabindex="-1"
      aria-label="Cells"
      aria-rowcount={view.rows}
      aria-colcount={view.columns}
      aria-readonly={view.readonly}
      aria-multiselectable="true"
      aria-activedescendant="{id}-{cellName(active.row, active.col)}"
      onfocus={() => view.hands.focus()}
    >
      <div class="stuck">{#if view.pinnedColumns}{@render outlines(panes.side)}{/if}</div>

      <div class={['top', { frozen: view.pinnedRows }]} style:height="{HEAD + view.pinnedHeight}px">
        <div class="stuck">{#if view.pinnedRows && view.pinnedColumns}{@render outlines(panes.corner)}{/if}</div>
        <div class="names" role="row">
          <div class={['pinned', { frozen: view.pinnedColumns }]}>
            <div class="all"></div>
            {#each view.frozenColumns as col (col)}{@render name(col)}{/each}
          </div>
          {#each view.drawnColumns as col (col)}{@render name(col)}{/each}
        </div>
        {#each view.frozenRows as row (row)}<SheetRow {view} {row} {id} />{/each}
        {#if view.pinnedRows}{@render outlines(panes.top)}{/if}
      </div>

      {#each view.drawnRows as row (row)}<SheetRow {view} {row} {id} />{/each}
      {@render outlines(panes.body)}
    </div>

    <!-- In a frozen part the field is sticky as well. It can't be moved there, or it would lose the focus. -->
    <div class="floor" style:z-index={spot.frozen.row ? 6 : spot.frozen.col ? 4 : 2}>
      <div
        class="spot"
        style:top={spot.frozen.row ? `${spot.top}px` : undefined}
        style:left={spot.frozen.col ? `${spot.left}px` : undefined}
        style:margin-top={spot.frozen.row ? undefined : `${spot.top}px`}
        style:margin-left={spot.frozen.col ? undefined : `${spot.left}px`}
      >
        <div
          class={['field', { open: entry.open, bold: spot.bold }]}
          style:--least="{spot.width - 1}px"
          style:--most="{entry.open ? spot.room : spot.width - 1}px"
        >
          <EntryField
            {view}
            {id}
            place="cell"
            label={entry.cell ? `Text of ${cellName(entry.cell.row, entry.cell.col)}` : labelOf(view.selection, active)}
            controls="{id}-grid"
            active="{id}-{cellName(active.row, active.col)}"
            describedby={help}
          />
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .window {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    overflow-anchor: none;
    overscroll-behavior: contain;
    contain: strict;
    font: 400 var(--t-2) / calc(var(--row) - 1px) var(--sans);
    -webkit-user-select: none;
    user-select: none;
    cursor: cell;
  }
  .canvas {
    position: relative;
  }
  /* The sticky parts inside can go as far as this reaches. */
  .grid {
    height: 100%;
    outline: none;
  }
  .top {
    position: sticky;
    top: 0;
    z-index: 5;
    background: var(--page);
  }
  .frozen::after {
    content: '';
    position: absolute;
    z-index: 4;
    background: var(--line-strong);
  }
  .top.frozen::after {
    inset: auto 0 0;
    height: 1px;
  }
  .pinned.frozen::after {
    inset: 0 0 0 auto;
    width: 1px;
  }
  .stuck {
    position: sticky;
    left: 0;
    z-index: 4;
    width: 0;
    height: 0;
  }

  .names {
    position: absolute;
    top: 0;
    left: 0;
    display: flex;
    width: 100%;
    height: var(--row);
    background: var(--panel);
    cursor: default;
  }
  .pinned {
    position: sticky;
    left: 0;
    z-index: 3;
    display: flex;
    flex: none;
  }
  .pinned + .name {
    margin-left: var(--gap);
  }
  .all,
  .name {
    position: relative;
    flex: none;
    height: var(--row);
    border: 0 solid var(--line);
    border-width: 0 1px 1px 0;
    background: var(--panel);
    font-size: var(--t-1);
    text-align: center;
    color: var(--ink-3);
  }
  .all {
    width: var(--head);
  }
  .name {
    width: var(--column);
  }
  .name.chosen {
    background: var(--well);
    color: var(--ink);
  }
  .name.whole {
    background: var(--tint);
    color: var(--accent);
    font-weight: 600;
  }
  .grip {
    position: absolute;
    top: 0;
    right: -4px;
    z-index: 1;
    width: 7px;
    height: 100%;
    cursor: col-resize;
    touch-action: none;
  }
  .grip:hover::after {
    content: '';
    position: absolute;
    inset: 0 2px;
    background: var(--accent);
  }

  .mark {
    --edge: var(--accent);
    position: absolute;
    z-index: 2;
    border: 2px solid var(--edge);
    pointer-events: none;
  }
  .away {
    --edge: var(--line-strong);
  }
  .cut,
  .filling,
  .mentioned {
    border-style: dashed;
  }
  /* The range goes on in the next pane. */
  .mark[data-open~='top'] {
    border-top-width: 0;
  }
  .mark[data-open~='left'] {
    border-left-width: 0;
  }
  .mark[data-open~='bottom'] {
    border-bottom-width: 0;
  }
  .mark[data-open~='right'] {
    border-right-width: 0;
  }
  .handle {
    position: absolute;
    right: -5px;
    bottom: -5px;
    width: 9px;
    height: 9px;
    border: 1px solid var(--page);
    background: var(--edge);
    pointer-events: auto;
    cursor: crosshair;
    touch-action: none;
  }
  .handle::after {
    content: '';
    position: absolute;
    inset: -4px;
  }
  /* At the end of the sheet nothing may stick out, or the grid would scroll further. */
  .handle.inside {
    right: -2px;
    bottom: -2px;
  }
  .handle.inside::after {
    inset: -4px 0 0 -4px;
  }
  .name:last-child .grip {
    right: 0;
  }

  .floor {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .spot {
    position: sticky;
    width: 0;
    height: 0;
  }
  .field {
    position: absolute;
    top: 0;
    left: 0;
    width: max-content;
    opacity: 0;
    -webkit-user-select: text;
    user-select: text;
  }
  .field.bold {
    font-weight: 640;
  }
  .field :global(textarea) {
    min-width: var(--least);
    max-width: var(--most);
    min-height: calc(var(--row) - 1px);
    padding: 0 var(--pad);
    overflow: hidden;
  }
  .field.open {
    opacity: 1;
    background: var(--page);
    outline: 2px solid var(--accent);
    pointer-events: auto;
    cursor: text;
  }
</style>
