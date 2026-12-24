<script lang="ts">
  import { call } from '../lib/api';
  import { library } from '../lib/state/library.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import { clockTime, dayOf } from '../lib/time';
  import type { Revision } from '../lib/types';
  import { askText } from '../lib/ui/ask.svelte';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import { openMenu } from '../lib/ui/menu.svelte';
  import { plural } from '../lib/words';
  import { versionReason } from './VersionView.svelte';

  let { session }: { session: NoteSession } = $props();
  let versions = $state.raw<Revision[]>([]);
  let loaded = $state(false);

  $effect(() => {
    void library.revision;
    void attempt(() => call<Revision[]>('history.list', { id: session.id })).then((found) => {
      if (found) versions = found;
      loaded = true;
    });
  });

  const days = $derived.by(() => {
    const out: { day: string; versions: Revision[] }[] = [];
    for (const version of versions) {
      const day = dayOf(version.at);
      if (out.at(-1)?.day !== day) out.push({ day, versions: [] });
      out.at(-1)!.versions.push(version);
    }
    return out;
  });

  async function keep() {
    const label = await askText({ title: 'Keep this version', label: 'Name, if you like', action: 'Keep' });
    if (label === null) return;
    await attempt(async () => {
      await session.flush();
      await call('history.keep', { id: session.id, label });
      versions = await call<Revision[]>('history.list', { id: session.id });
    });
  }

  function menu(event: MouseEvent, version: Revision) {
    event.stopPropagation();
    openMenu(
      event.currentTarget as HTMLElement,
      [
        {
          label: version.label ? 'Rename' : 'Give it a name',
          icon: 'pencil-simple',
          run: async () => {
            const label = await askText({ title: 'Name of this version', value: version.label, action: 'Save' });
            if (label === null) return;
            await attempt(() => call('history.label', { id: version.id, label }));
            versions = versions.map((v) => (v.id === version.id ? { ...v, label } : v));
          },
        },
        {
          label: 'Delete this version',
          icon: 'trash',
          danger: true,
          run: async () => {
            await attempt(() => call('history.delete', { id: version.id }));
            versions = versions.filter((v) => v.id !== version.id);
            if (workspace.pane.version?.id === version.id) workspace.pane.version = null;
          },
        },
      ],
      'right',
    );
  }
</script>

<Button icon="clock-counter-clockwise" onclick={keep}>Keep this version</Button>

{#each days as { day, versions } (day)}
  <section>
    <h3>{day[0]!.toUpperCase() + day.slice(1)}</h3>
    {#each versions as version (version.id)}
      <div class={['row', { current: workspace.pane.version?.id === version.id }]}>
        <button type="button" class="open" onclick={() => (workspace.pane.version = version)}>
          <span class={{ named: version.label }}>{versionReason(version)}</span>
          <span class="quiet numeral">{clockTime(version.at)}{version.words ? `, ${plural(version.words, 'word')}` : ''}</span>
        </button>
        <IconButton icon="dots-three" size={16} label="More" onclick={(e) => menu(e, version)} />
      </div>
    {/each}
  </section>
{:else}
  {#if loaded}
    <p class="quiet">
      While you write, a version is kept every ten minutes, and before any large cut. You can also keep one yourself with Ctrl+S.
    </p>
  {/if}
{/each}

<style>
  section {
    margin-top: 18px;
  }
  h3 {
    margin-bottom: 4px;
    font-size: var(--t-2);
    color: var(--ink-3);
  }
  .row {
    display: flex;
    align-items: center;
    margin: 0 -8px;
    border-radius: var(--r-2);
  }
  .row:hover {
    background: var(--well);
  }
  .row.current {
    background: var(--tint);
  }
  .open {
    display: grid;
    flex: 1;
    padding: 6px 8px;
    text-align: left;
  }
  .open .quiet {
    font-size: var(--t-2);
  }
  .named {
    font-weight: 600;
  }
  p {
    margin-top: 16px;
    text-wrap: pretty;
  }
</style>
