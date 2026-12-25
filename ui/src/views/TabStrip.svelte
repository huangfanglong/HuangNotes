<script lang="ts">
  import { flip } from 'svelte/animate';
  import { actions } from '../lib/commands';
  import { frameless } from '../lib/frame.svelte';
  import { library } from '../lib/state/library.svelte';
  import { VIEWS, workspace, type Tab } from '../lib/state/workspace.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';
  import { tip } from '../lib/ui/tip.svelte';
  import WindowButtons from './WindowButtons.svelte';

  /** `ontree` is there on a narrow window, where the tree lies over the page. */
  let { ontree }: { ontree?: () => void } = $props();

  let list = $state<HTMLElement>();
  let dragged = $state.raw<Tab | null>(null);

  function face({ pane: { view, icon, title } }: Tab): { icon: string; title: string } {
    if (view.name === 'note') {
      return { icon: icon ?? (library.find(view.id)?.hasChildren ? 'folder' : 'file-text'), title: title || 'Untitled' };
    }
    const own = VIEWS[view.name];
    return { icon: own.icon, title: ('id' in view && title) || own.title };
  }

  $effect(() => {
    const at = workspace.tabs.indexOf(workspace.tab);
    list?.children[at]?.scrollIntoView({ inline: 'nearest', block: 'nearest' });
  });

  /** Brings the tab to the front, and takes it along if the pointer moves on. */
  function press(event: PointerEvent, tab: Tab) {
    if (event.button !== 0 || !list) return;
    workspace.go(tab);
    const row = list;
    const start = event.clientX;
    const move = (e: PointerEvent) => {
      if (!dragged && Math.abs(e.clientX - start) < 6) return;
      dragged = tab;
      const x = e.clientX - row.getBoundingClientRect().left + row.scrollLeft;
      // By their places in the row, not by where they are on the way there.
      const to = Math.max(0, ([...row.children] as HTMLElement[]).findLastIndex((other) => other.offsetLeft <= x));
      if (workspace.tabs[to] !== tab) workspace.move(tab, to);
    };
    // The row holds the pointer. A tab would lose it as soon as it changes its place.
    row.setPointerCapture(event.pointerId);
    row.addEventListener('pointermove', move);
    row.addEventListener(
      'lostpointercapture',
      () => {
        row.removeEventListener('pointermove', move);
        dragged = null;
      },
      { once: true },
    );
  }

  function menu(event: MouseEvent, tab: Tab) {
    const { tabs } = workspace;
    const after = tabs.slice(tabs.indexOf(tab) + 1);
    const others = tabs.filter((other) => other !== tab);
    const shut = (which: Tab[]) => () => which.forEach((other) => workspace.shut(other));
    openMenu(event, [
      { label: 'Close', icon: 'x', run: shut([tab]) },
      { label: 'Close the others', disabled: !others.length, run: shut(others) },
      { label: 'Close those to the right', disabled: !after.length, run: shut(after) },
      'line',
      { label: actions.newTab.label, icon: 'plus', shortcut: actions.newTab.shortcut, run: actions.newTab.run },
      { label: actions.reopenTab.label, icon: actions.reopenTab.icon, shortcut: actions.reopenTab.shortcut, disabled: !workspace.reopens, run: actions.reopenTab.run },
    ]);
  }

  function onkeydown(event: KeyboardEvent, tab: Tab) {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (by) {
      workspace.cycle(by);
      (list?.children[workspace.tabs.indexOf(workspace.tab)] as HTMLElement | undefined)?.focus();
    } else if (event.key === 'Delete') workspace.shut(tab);
    else if (event.key === 'Enter' || event.key === ' ') workspace.go(tab);
    else return;
    event.preventDefault();
  }
</script>

<header data-shell data-tauri-drag-region>
  {#if ontree}<IconButton icon="list" label="Show the tree" onclick={ontree} />{/if}
  <div
    bind:this={list}
    class="tabs"
    role="tablist"
    aria-label="Open notes"
    onwheel={(e) => (e.currentTarget.scrollLeft += e.deltaX || e.deltaY)}
  >
    {#each workspace.tabs as tab (tab.number)}
      {const { icon, title } = $derived(face(tab))}
      {const on = $derived(tab === workspace.tab)}
      <div
        class={['tab', { on, dragged: dragged === tab }]}
        role="tab"
        tabindex={on ? 0 : -1}
        aria-selected={on}
        aria-label={title}
        animate:flip={{ duration: dragged ? 160 : 0 }}
        onpointerdown={(e) => press(e, tab)}
        onmousedown={(e) => e.preventDefault()}
        onauxclick={(e) => e.button === 1 && workspace.shut(tab)}
        oncontextmenu={(e) => menu(e, tab)}
        onkeydown={(e) => onkeydown(e, tab)}
        {@attach tip(title)}
      >
        <Icon name={icon} size={15} />
        <span class="title">{title}</span>
        <button
          type="button"
          class="close"
          tabindex="-1"
          aria-label="Close {title}"
          onpointerdown={(e) => e.stopPropagation()}
          onclick={() => workspace.shut(tab)}
        >
          <Icon name="x" size={12} />
        </button>
      </div>
    {/each}
  </div>
  <IconButton icon="plus" label={actions.newTab.label} shortcut={actions.newTab.shortcut} size={16} onclick={actions.newTab.run} />
  <span class="space" data-tauri-drag-region></span>
  {#if frameless}<WindowButtons />{/if}
</header>

<style>
  header {
    display: flex;
    flex: none;
    align-items: center;
    height: var(--strip);
    background: var(--side);
  }
  .tabs {
    --round: 8px;
    /* As far down as the search field. */
    --above: 6px;
    position: relative;
    display: flex;
    flex: 0 1 auto;
    min-width: 0;
    height: 100%;
    /* Room for the foot of the first and the last tab. */
    padding: 0 var(--round);
    overflow: auto hidden;
    scrollbar-width: none;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tab {
    position: relative;
    isolation: isolate;
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    gap: 8px;
    width: 200px;
    /* Only its icon, when there are many. */
    min-width: 38px;
    padding: 0 7px 0 11px;
    /* It can be pressed up to the edge of the screen, but is drawn a little below. */
    border-top: var(--above) solid transparent;
    border-radius: var(--round) var(--round) 0 0 / calc(var(--round) + var(--above)) calc(var(--round) + var(--above)) 0 0;
    background-clip: padding-box;
    font-size: var(--t-2);
    color: var(--ink-2);
  }
  .tab:focus-visible {
    outline-offset: -3px;
  }
  /* The ground of a tab under the pointer, and the line between two others. */
  .tab::before {
    content: '';
    position: absolute;
    inset: 2px 2px 5px;
    z-index: -1;
    border-radius: var(--r-2);
  }
  .tab:hover:not(.on)::before {
    background: var(--side-over);
  }
  .tab:not(.on, :hover) + .tab:not(.on, :hover)::after {
    content: '';
    position: absolute;
    top: 10px;
    bottom: 12px;
    left: 0;
    border-left: 1px solid var(--side-line);
  }
  /* The one in front is of a piece with its page and stands on a rounded foot. */
  .tab.on {
    min-width: 120px;
    background-color: var(--page);
    color: var(--ink);
  }
  .tab.on::before,
  .tab.on::after {
    content: '';
    position: absolute;
    inset: auto auto 0 calc(-1 * var(--round));
    z-index: 0;
    width: var(--round);
    height: var(--round);
    border-radius: 0;
    background: radial-gradient(circle at 0 0, transparent calc(var(--round) - 0.5px), var(--page) var(--round));
  }
  .tab.on::after {
    left: 100%;
    background: radial-gradient(circle at 100% 0, transparent calc(var(--round) - 0.5px), var(--page) var(--round));
  }
  .tab.dragged {
    z-index: 1;
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Takes no room from the title of a tab behind. */
  .close {
    display: none;
    place-items: center;
    width: 20px;
    height: 20px;
    flex: none;
    border-radius: var(--r-1);
  }
  .tab:is(.on, :hover, :focus-visible) .close {
    display: grid;
  }
  .close:hover {
    background: var(--well);
    color: var(--ink);
  }
  header > :global(button) {
    align-self: end;
    margin: 0 4px 3px;
  }
  .space {
    flex: 1;
    min-width: 72px;
    height: 100%;
  }
  @media print {
    header {
      display: none;
    }
  }
</style>
