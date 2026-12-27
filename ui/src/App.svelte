<script lang="ts">
  import { untrack } from 'svelte';
  import { call, onEvent, onSignedOut, reason, session } from './lib/api';
  import { commands } from './lib/commands';
  import { retryFonts } from './lib/faces';
  import { lookVars } from './lib/look';
  import { library } from './lib/state/library.svelte';
  import { sessions } from './lib/state/session.svelte';
  import { settings } from './lib/state/settings.svelte';
  import { theme } from './lib/state/theme.svelte';
  import { toasts } from './lib/state/toasts.svelte';
  import { workspace } from './lib/state/workspace.svelte';
  import type { LibraryEvent } from './lib/types';
  import AskHost from './lib/ui/AskHost.svelte';
  import Button from './lib/ui/Button.svelte';
  import MenuHost from './lib/ui/MenuHost.svelte';
  import { matches } from './lib/ui/tip.svelte';
  import Tooltip from './lib/ui/Tooltip.svelte';
  import Toasts from './lib/ui/Toasts.svelte';
  import Shell from './views/Shell.svelte';
  import SignIn from './views/SignIn.svelte';

  let phase = $state<'starting' | 'ready' | 'signed-out' | 'failed'>('starting');
  let problem = $state('');
  let started = false;

  async function begin() {
    try {
      if (!(await session.get()).signedIn) {
        phase = 'signed-out';
        return;
      }
      if (!started) {
        await settings.load();
        await library.start();
        sessions.start();
        onEvent(take);
        started = true;
        await workspace.restore(settings.all.tabs, settings.all.tab);
      }
      phase = 'ready';
    } catch (e) {
      problem = reason(e);
      phase = 'failed';
    }
  }

  onSignedOut(() => (phase = 'signed-out'));
  void begin();

  function take(event: LibraryEvent) {
    switch (event.type) {
      case 'changes':
        if (event.synced) retryFonts();
        if (event.everything || event.settings.includes('typeface')) void settings.followFace().catch((e) => toasts.error(e));
        return void library.apply(event).catch((e) => toasts.error(e));
      case 'sync':
        library.remotes = event.remotes;
        return;
      case 'protection':
        library.protection = event.status;
        return;
      case 'import':
        library.importing = event.notes;
        return;
      case 'merged': {
        const first = event.conflicts[0];
        if (first) {
          toasts.show('Two devices changed the same words. Both versions are in the history.', {
            label: 'Look at it',
            run: () => {
              workspace.open(first);
              settings.set('aside', true);
              settings.set('asideTab', 'history');
            },
          });
        }
        if (event.recovered.length) {
          toasts.show('A note lost its place on another device. It is at the top level now.', {
            label: 'Show it',
            run: () => workspace.open(event.recovered[0]!),
          });
        }
        if (event.rescued.length) {
          const count = event.rescued.length;
          const text =
            count === 1
              ? 'Another device deleted a note for good that you still use here. It is kept as a new note.'
              : `Another device deleted ${count} notes for good that you still use here. They are kept as new notes.`;
          toasts.show(text, {
            label: 'Show it',
            run: () => workspace.open(event.rescued[0]!),
          });
        }
      }
    }
  }

  // Theme, accent and type are set on the document, so that dialogs in the
  // browser's top layer have them too.
  $effect(() => {
    const root = document.documentElement;
    root.dataset.theme = theme.dark ? 'dark' : 'light';
    root.dataset.accent = settings.all.accent;
    for (const [name, value] of lookVars(settings.look(false))) root.style.setProperty(name, value);
  });

  // The next start opens the same notes.
  $effect(() => {
    if (phase !== 'ready') return;
    const open = workspace.tabs.filter((tab) => tab.noteId);
    const [ids, front] = [open.map((tab) => tab.noteId!), Math.max(0, open.indexOf(workspace.tab))];
    untrack(() => {
      settings.set('tabs', ids);
      settings.set('tab', front);
    });
  });

  /** Fills the screen with the page, or gives it back. */
  async function fillScreen(on: boolean): Promise<void> {
    if (on) await document.documentElement.requestFullscreen();
    else if (document.fullscreenElement) await document.exitFullscreen();
  }
  let full = false;
  $effect(() => {
    if (workspace.focus === full) return;
    full = workspace.focus;
    // Browsers may refuse. Then the page is alone in the window at least.
    void fillScreen(full).catch(() => {});
  });
  /** A browser gives the screen back by itself when Escape is pressed. */
  function onfullscreenchange() {
    if (!document.fullscreenElement) workspace.focus = false;
  }

  /** A file dropped beside the text would replace the whole app. */
  function keepWindow(event: DragEvent) {
    if (event.dataTransfer?.types.includes('Files')) event.preventDefault();
  }

  function onkeydown(event: KeyboardEvent) {
    if (phase !== 'ready' || event.defaultPrevented || document.querySelector('dialog[open]')) return;
    if (event.key === 'Escape' && workspace.focus) {
      workspace.focus = false;
      return;
    }
    const command = commands.find((c) => c.shortcut && matches(event, c.shortcut) && (c.when?.() ?? true));
    if (!command) return;
    event.preventDefault();
    void command.run();
  }

  // Protected notes lock themselves after a while without use.
  let touched = 0;
  function touch() {
    if (library.protection !== 'unlocked' || Date.now() - touched < 60_000) return;
    touched = Date.now();
    void call('protect.touch');
  }

  $effect(() => {
    const tell = () => void call('sync.active', { active: !document.hidden }).catch(() => {});
    document.addEventListener('visibilitychange', tell);
    return () => document.removeEventListener('visibilitychange', tell);
  });
</script>

<svelte:document {onfullscreenchange} />
<svelte:window {onkeydown} onpointerdown={touch} onkeyup={touch} ondragover={keepWindow} ondrop={keepWindow} />

{#if phase === 'ready'}
  <Shell />
{:else if phase === 'signed-out'}
  <SignIn ondone={begin} />
{:else if phase === 'failed'}
  <main>
    <h1>The library couldn't be opened</h1>
    <p>{problem}</p>
    <Button onclick={begin}>Try again</Button>
  </main>
{/if}

<MenuHost />
<AskHost />
<Toasts />
<Tooltip />

<style>
  main {
    display: grid;
    align-content: center;
    justify-items: start;
    gap: 14px;
    height: 100%;
    max-width: 520px;
    margin: 0 auto;
    padding: 24px;
  }
  h1 {
    font-size: var(--t-6);
  }
  p {
    color: var(--ink-2);
  }
</style>
