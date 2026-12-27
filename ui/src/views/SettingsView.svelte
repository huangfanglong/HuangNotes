<script lang="ts">
  import { untrack } from 'svelte';
  import AppearanceSettings from './settings/AppearanceSettings.svelte';
  import ClipperSettings from './settings/ClipperSettings.svelte';
  import DeviceSettings from './settings/DeviceSettings.svelte';
  import LibrarySettings from './settings/LibrarySettings.svelte';
  import LicenseSettings from './settings/LicenseSettings.svelte';
  import ProtectionSettings from './settings/ProtectionSettings.svelte';
  import ShortcutSettings from './settings/ShortcutSettings.svelte';
  import SyncSettings from './settings/SyncSettings.svelte';
  import TextSettings from './settings/TextSettings.svelte';

  let { section }: { section?: string } = $props();

  const sections = [
    { id: 'appearance', label: 'Appearance', view: AppearanceSettings },
    { id: 'text', label: 'Text', view: TextSettings },
    { id: 'sync', label: 'Sync', view: SyncSettings },
    { id: 'protection', label: 'Protected notes', view: ProtectionSettings },
    { id: 'clipper', label: 'Web clipper', view: ClipperSettings },
    { id: 'devices', label: 'Devices', view: DeviceSettings },
    { id: 'library', label: 'Library and backups', view: LibrarySettings },
    { id: 'shortcuts', label: 'Shortcuts', view: ShortcutSettings },
    { id: 'license', label: 'License', view: LicenseSettings },
  ];
  let now = $state(untrack(() => section) ?? 'appearance');
  $effect(() => {
    if (section) now = section;
  });
  const current = $derived(sections.find((s) => s.id === now) ?? sections[0]!);
</script>

<div class="settings">
  <nav aria-label="Settings">
    {#each sections as { id, label } (id)}
      <button type="button" aria-current={current.id === id ? 'page' : undefined} onclick={() => (now = id)}>{label}</button>
    {/each}
  </nav>
  <div class="body">
    <h1>{current.label}</h1>
    <current.view />
  </div>
</div>

<style>
  .settings {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 1px;
    width: 196px;
    flex: none;
    padding: 24px 8px 24px 20px;
    overflow-y: auto;
  }
  nav button {
    min-height: 32px;
    padding: 5px 10px;
    border-radius: var(--r-2);
    text-align: left;
    color: var(--ink-2);
  }
  nav button:hover {
    background: var(--panel);
  }
  nav button[aria-current] {
    background: var(--tint);
    color: var(--ink);
    font-weight: 600;
  }
  .body {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 24px 32px 80px;
  }
  .body > :global(*) {
    max-width: 560px;
  }
  h1 {
    margin-bottom: 20px;
    font-size: var(--t-6);
  }
  /* What all sections share. */
  .body :global(.rows) {
    display: grid;
    gap: 18px;
  }
  .body :global(.rows h2) {
    margin-top: 18px;
    font-size: var(--t-4);
  }
  .body :global(.prose) {
    max-width: 60ch;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .body :global(.buttons) {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  @media (max-width: 760px) {
    .settings {
      flex-direction: column;
    }
    nav {
      flex-direction: row;
      width: auto;
      padding: 8px 12px;
      overflow-x: auto;
    }
    nav button {
      flex: none;
    }
    .body {
      padding: 12px 20px 60px;
    }
  }
</style>
