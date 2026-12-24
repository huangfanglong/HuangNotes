<!-- The bar above the grid: which cell it is, what it holds, and how it looks. -->
<script lang="ts">
  import { MARKS } from '../marks';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { cellName } from './address';
  import { changeDecimals, setAlign, setFill, setFormat, toggleBold } from './commands';
  import type { Align, Fill } from './content';
  import EntryField from './EntryField.svelte';
  import { FORMATS } from './menus';
  import Tool from './Tool.svelte';
  import { labelOf, readName } from './typing';
  import type { SheetView } from './view.svelte';

  let { view, id }: { view: SheetView; id: string } = $props();

  const { entry } = $derived(view);
  const active = $derived(entry.cell ?? view.selection.active);
  const cell = $derived.by(() => {
    void view.revision;
    return view.sheet.cell(active.row, active.col);
  });
  const label = $derived(entry.cell ? cellName(entry.cell.row, entry.cell.col) : labelOf(view.selection, active));
  const format = $derived(FORMATS.find(({ value }) => value === cell?.format) ?? FORMATS[0]!);

  const ALIGNMENTS: { value: Align; label: string }[] = [
    { value: 'left', label: 'Align left' },
    { value: 'center', label: 'Centre' },
    { value: 'right', label: 'Align right' },
  ];
  const FILLS = MARKS.map((name, i) => ({ value: (i + 1) as Fill, label: `${name} fill` }));

  function onNameKey(event: KeyboardEvent) {
    const field = event.currentTarget as HTMLInputElement;
    if (event.key === 'Escape') {
      field.value = label;
      view.hands.focus();
    } else if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault();
      if (view.goToName(readName(field.value.trim()))) view.hands.focus();
      else field.select();
    }
  }

  function chooseFormat(event: MouseEvent) {
    openMenu(
      event.currentTarget as HTMLElement,
      FORMATS.map(({ value, label }) => ({ label, checked: format.value === value, run: () => setFormat(view, value) })),
    );
  }
</script>

<div class="bar">
  <input
    class="name numeral"
    value={label}
    aria-label="Cell. Type a name such as B12 to go there."
    autocomplete="off"
    spellcheck="false"
    onfocus={(e) => e.currentTarget.select()}
    onclick={(e) => e.currentTarget.select()}
    onblur={(e) => (e.currentTarget.value = label)}
    onkeydown={onNameKey}
  />
  <div class="text">
    <EntryField {view} {id} place="bar" label="Text of {cellName(active.row, active.col)}" />
  </div>
  {#if !view.readonly}
    <!-- A press on a button leaves the caret where it is. -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="tools" role="toolbar" aria-label="Look of the cells" onmousedown={(e) => e.preventDefault()}>
      <IconButton icon="text-b" label="Bold" shortcut="Mod+B" on={cell?.bold === true} onclick={() => toggleBold(view)} />
      <i></i>
      {#each ALIGNMENTS as { value, label } (value)}
        <IconButton icon="text-align-{value}" {label} on={cell?.align === value} onclick={() => setAlign(view, value)} />
      {/each}
      <i></i>
      <Tool label="Format: {format.label}" aria-haspopup="menu" onclick={chooseFormat}>
        <span class="format">{format.label}</span><Icon name="caret-down" size={12} />
      </Tool>
      <Tool label="Fewer decimals" onclick={() => changeDecimals(view, -1)}>{@render decimals(false)}</Tool>
      <Tool label="More decimals" onclick={() => changeDecimals(view, 1)}>{@render decimals(true)}</Tool>
      <i></i>
      {#each FILLS as { value, label } (value)}
        <Tool {label} on={cell?.fill === value} onclick={() => setFill(view, value)}>
          <span class="fill" style:background="var(--mark-{value})"></span>
        </Tool>
      {/each}
    </div>
  {/if}
</div>

<!-- .0 with an arrow back, .00 with an arrow on. Drawn in the stroke of the other icons. -->
{#snippet decimals(more: boolean)}
  <svg width="20" height="18" viewBox="0 0 284 256" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <circle cx="36" cy="128" r="4" fill="currentColor" />
    <rect x="76" y="40" width="60" height="96" rx="30" />
    {#if more}
      <rect x="176" y="40" width="60" height="96" rx="30" />
      <path d="M76 200h160M208 172l28 28-28 28" />
    {:else}
      <path d="M236 200H76M104 172l-28 28 28 28" />
    {/if}
  </svg>
{/snippet}

<style>
  .bar {
    position: relative;
    z-index: 7;
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--line);
  }
  .name,
  .text :global(textarea) {
    border: 1px solid var(--line);
    border-radius: var(--r-2);
    background: var(--page);
    font-size: var(--t-2);
  }
  .name {
    width: 84px;
    height: 30px;
    flex: none;
    padding: 0 6px;
    text-align: center;
    color: var(--ink-2);
  }
  .name:hover,
  .text:hover :global(textarea) {
    border-color: var(--line-strong);
  }
  .name:focus,
  .text :global(textarea:focus) {
    border-color: var(--accent);
    outline: 1px solid var(--accent);
    outline-offset: 0;
    color: var(--ink);
  }
  .text {
    position: relative;
    flex: 1 1 220px;
    height: 30px;
  }
  /* A long text opens over the grid while it is written, so that nothing moves. */
  .text :global(textarea) {
    position: absolute;
    inset: 0 0 auto;
    width: 100%;
    height: 30px;
    padding: 4px 9px;
    line-height: 20px;
    overflow: hidden;
  }
  .text :global(textarea:focus) {
    height: auto;
    min-height: 30px;
    max-height: 210px;
    overflow-y: auto;
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 1px;
  }
  i {
    width: 1px;
    height: 18px;
    margin: 0 5px;
    background: var(--line);
  }
  .format {
    min-width: 58px;
    padding-left: 8px;
    text-align: left;
  }
  .format + :global(svg) {
    margin-right: 6px;
  }
  .fill {
    width: 16px;
    height: 16px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-1);
  }
</style>
