<script lang="ts">
  import { actions, type Command } from '../lib/commands';
  import { library } from '../lib/state/library.svelte';
  import { theme } from '../lib/state/theme.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import SyncLine from './SyncLine.svelte';

  let { ontree }: { ontree: () => void } = $props();

  const view = $derived(workspace.pane.view.name);
</script>

{#snippet tool({ icon, label, shortcut, when, run }: Command, on = false)}
  <IconButton {icon} {label} {shortcut} {on} size={20} disabled={when?.() === false} side="right" onclick={run} />
{/snippet}

<nav aria-label="Tools" data-shell>
  <div class="corner" data-tauri-drag-region>
    <IconButton icon="sidebar-simple" label={actions.tree.label} shortcut={actions.tree.shortcut} size={20} side="right" onclick={ontree} />
  </div>
  {@render tool(actions.newNote)}
  {@render tool(actions.search)}
  {@render tool(actions.goTo)}
  {@render tool(actions.recent, view === 'recent')}
  {@render tool(actions.connections, view === 'graph')}
  <span class="space"></span>
  {#if library.protection === 'locked'}{@render tool(actions.unlock)}
  {:else if library.protection === 'unlocked'}{@render tool(actions.lock)}{/if}
  <SyncLine small />
  {@render tool(theme.dark ? actions.light : actions.dark)}
  {@render tool(actions.trash, view === 'trash')}
  {@render tool(actions.settings, view === 'settings')}
</nav>

<style>
  nav {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 48px;
    padding-bottom: 8px;
    overflow: hidden;
    background: var(--side);
  }
  nav :global(button) {
    width: 36px;
    height: 36px;
  }
  .corner {
    display: grid;
    place-items: center;
    width: 100%;
    height: var(--strip);
    flex: none;
  }
  .space {
    flex: 1;
  }
  @media print {
    nav {
      display: none;
    }
  }
</style>
