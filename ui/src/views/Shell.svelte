<script lang="ts">
  import { settings } from '../lib/state/settings.svelte';
  import { workspace, type Tab } from '../lib/state/workspace.svelte';
  import { dialogs } from '../lib/ui/dialogs.svelte';
  import Aside from './Aside.svelte';
  import Dialogs from './Dialogs.svelte';
  import Pane from './Pane.svelte';
  import Rail from './Rail.svelte';
  import Sidebar from './Sidebar.svelte';
  import Switcher from './Switcher.svelte';
  import TabStrip from './TabStrip.svelte';

  let resizing = $state(false);
  /** On a narrow window the tree lies over the page. */
  let narrow = $state(false);
  let over = $state(false);

  $effect(() => {
    const query = matchMedia('(max-width: 760px)');
    const follow = () => (narrow = query.matches);
    follow();
    query.addEventListener('change', follow);
    return () => query.removeEventListener('change', follow);
  });

  // Choosing a note puts the tree away again.
  $effect(() => {
    void workspace.asked;
    void workspace.pane.view;
    over = false;
  });

  // The field for a search is above the tree.
  $effect(() => {
    if (!dialogs.searching) return;
    if (narrow) over = true;
    else settings.set('sidebar', true);
  });

  // The caret waits in the tab where it was left.
  const last = new WeakMap<Tab, HTMLElement>();
  $effect(() => {
    const element = last.get(workspace.tab);
    // The tabs themselves can be gone through with the arrow keys.
    if (element?.isConnected && !document.activeElement?.closest('[role="tablist"]')) element.focus({ preventScroll: true });
  });

  function toggleTree() {
    if (narrow) over = !over;
    else settings.set('sidebar', !settings.all.sidebar);
  }

  function resize(event: PointerEvent) {
    const handle = event.currentTarget as HTMLElement;
    const { left } = handle.parentElement!.getBoundingClientRect();
    handle.setPointerCapture(event.pointerId);
    resizing = true;
    const move = (e: PointerEvent) => (settings.all.sidebarWidth = Math.max(208, Math.min(520, e.clientX - left)));
    handle.addEventListener('pointermove', move);
    handle.addEventListener(
      'lostpointercapture',
      () => {
        handle.removeEventListener('pointermove', move);
        resizing = false;
        settings.set('sidebarWidth', settings.all.sidebarWidth);
      },
      { once: true },
    );
  }

  const frame = $derived(!workspace.focus);
  const tree = $derived(frame && (narrow ? over : settings.all.sidebar));
  const aside = $derived(frame && !narrow && settings.all.aside && workspace.pane.view.name === 'note');
</script>

<div class={['shell', { resizing, frame, narrow }]}>
  {#if frame && !narrow}<Rail ontree={toggleTree} />{/if}
  {#if tree}
    <div class="left">
      {#if narrow}<Rail ontree={toggleTree} />{/if}
      <div class="side" style:width="{settings.all.sidebarWidth}px" data-shell>
        <Sidebar />
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="handle"
          role="separator"
          aria-label="Width of the tree"
          aria-orientation="vertical"
          aria-valuenow={settings.all.sidebarWidth}
          tabindex="0"
          onpointerdown={resize}
          onkeydown={(e) => {
            const by = { ArrowLeft: -16, ArrowRight: 16 }[e.key];
            if (by) settings.set('sidebarWidth', Math.max(208, Math.min(520, settings.all.sidebarWidth + by)));
          }}
        ></div>
      </div>
    </div>
    {#if narrow}<button type="button" class="veil" aria-label="Close the tree" onclick={() => (over = false)}></button>{/if}
  {/if}
  <div class="right">
    {#if frame}<TabStrip ontree={narrow ? toggleTree : undefined} />{/if}
    <div class="sheet">
      <main>
        {#each workspace.tabs as tab (tab.number)}
          {#if tab.seen}
            {const front = $derived(tab === workspace.tab)}
            <div
              class={['tab', { behind: !front, split: tab.panes.length > 1 }]}
              inert={!front}
              onfocusin={(e) => last.set(tab, e.target as HTMLElement)}
            >
              {#each tab.panes as pane, index (pane.number)}
                <Pane {tab} {pane} {index} {narrow} />
              {/each}
            </div>
          {/if}
        {/each}
      </main>
      {#if aside}<Aside />{/if}
    </div>
  </div>
</div>

<Switcher />
<Dialogs />

<style>
  .shell {
    display: flex;
    height: 100%;
    background: var(--side);
  }
  .resizing {
    cursor: col-resize;
    user-select: none;
  }
  .left {
    display: flex;
    flex: none;
  }
  .narrow .left {
    position: fixed;
    inset: 0 auto 0 0;
    z-index: 70;
    max-width: 92vw;
    background: var(--side);
    box-shadow: var(--shadow);
  }
  .side {
    position: relative;
    min-width: 0;
  }
  .veil {
    position: fixed;
    inset: 0;
    z-index: 69;
    background: var(--veil);
  }
  .handle {
    position: absolute;
    top: var(--strip);
    right: -4px;
    bottom: 0;
    z-index: 5;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
  }
  .handle:hover::after,
  .handle:focus-visible::after,
  .resizing .handle::after {
    content: '';
    position: absolute;
    inset: 8px 3px 0;
    background: var(--accent);
  }
  .handle:focus-visible {
    outline: none;
  }
  .right {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .sheet {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: clip;
    background: var(--page);
  }
  .frame:not(.narrow) .sheet {
    border-top-left-radius: var(--r-3);
  }
  main {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  .tab {
    position: absolute;
    inset: 0;
    display: flex;
  }
  /* Keeps its size, its place in the text and what can be undone, and costs
     nothing while nobody looks. */
  .behind {
    content-visibility: hidden;
  }
  .split > :global(section + section) {
    border-left: 1px solid var(--line);
  }
  @media print {
    .left {
      display: none;
    }
    .shell,
    .right,
    .sheet,
    main,
    .tab {
      position: static;
      display: block;
      height: auto;
    }
    .behind {
      display: none;
    }
  }
</style>
