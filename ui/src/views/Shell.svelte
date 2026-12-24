<script lang="ts">
  import { settings } from '../lib/state/settings.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import Aside from './Aside.svelte';
  import Dialogs from './Dialogs.svelte';
  import Pane from './Pane.svelte';
  import Sidebar from './Sidebar.svelte';
  import Switcher from './Switcher.svelte';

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
    void workspace.pane.view;
    over = false;
  });

  function resize(event: PointerEvent) {
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    resizing = true;
    const move = (e: PointerEvent) => (settings.all.sidebarWidth = Math.max(208, Math.min(520, e.clientX)));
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

  const tree = $derived(!workspace.focus && (narrow ? over : settings.all.sidebar));
  const aside = $derived(!workspace.focus && !narrow && settings.all.aside && workspace.pane.view.name === 'note');
</script>

<div class={['shell', { resizing, focus: workspace.focus }]}>
  {#if tree}
    <div class={['side', { over: narrow }]} style:width="{settings.all.sidebarWidth}px" data-shell>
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
    {#if narrow}<button type="button" class="veil" aria-label="Close the tree" onclick={() => (over = false)}></button>{/if}
  {/if}
  <main class={{ split: workspace.panes.length > 1 }}>
    {#each workspace.panes as pane, index (pane.number)}
      <Pane {pane} {index} ontree={() => (narrow ? (over = true) : settings.set('sidebar', !settings.all.sidebar))} {narrow} />
    {/each}
  </main>
  {#if aside}<Aside />{/if}
</div>

<Switcher />
<Dialogs />

<style>
  .shell {
    display: flex;
    height: 100%;
  }
  .resizing {
    cursor: col-resize;
    user-select: none;
  }
  .side {
    position: relative;
    flex: none;
    background: var(--side);
  }
  .side.over {
    position: fixed;
    inset: 0 auto 0 0;
    z-index: 70;
    max-width: 86vw;
  }
  .veil {
    position: fixed;
    inset: 0;
    z-index: 69;
    background: var(--veil);
  }
  .handle {
    position: absolute;
    top: 0;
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
    inset: 0 3px;
    background: var(--accent);
  }
  .handle:focus-visible {
    outline: none;
  }
  main {
    display: flex;
    flex: 1;
    min-width: 0;
  }
  .split > :global(section + section) {
    border-left: 1px solid var(--line);
  }
  @media print {
    .side {
      display: none;
    }
    .shell,
    main {
      display: block;
      height: auto;
    }
  }
</style>
