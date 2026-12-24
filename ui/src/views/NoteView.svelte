<script lang="ts">
  import type { Component } from 'svelte';
  import { call, reason } from '../lib/api';
  import TextEditor from '../lib/editor/TextEditor.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace, type Pane } from '../lib/state/workspace.svelte';
  import type { DocNode, Kind } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import { ask } from '../lib/ui/dialogs.svelte';
  import BookView from './BookView.svelte';
  import VersionView from './VersionView.svelte';

  let { session, pane, active }: { session: NoteSession; pane: Pane; active: boolean } = $props();

  interface ToolProps {
    content: DocNode;
    version: number;
    readonly: boolean;
    onedit: (read: () => DocNode) => void;
  }
  /** Each is fetched with the first note of its kind. */
  const TOOLS: Partial<Record<Kind, () => Promise<{ default: Component<ToolProps> }>>> = {
    sheet: () => import('../lib/sheet/SheetEditor.svelte'),
    mindmap: () => import('../lib/mindmap/MindmapEditor.svelte'),
    map: () => import('../lib/graph/MapEditor.svelte'),
    sketch: () => import('../lib/sketch/SketchEditor.svelte'),
  };

  const note = $derived(session.note);
  const kind = $derived(note?.kind);
  const onedit = (read: () => DocNode) => session.edit(read);

  function focusTitle(field: HTMLTextAreaElement) {
    if (workspace.nameNext !== session.id) return;
    workspace.nameNext = null;
    field.focus();
    field.select();
  }

  function onTitleKey(event: KeyboardEvent) {
    if (event.isComposing) return;
    const field = event.currentTarget as HTMLTextAreaElement;
    const down = event.key === 'ArrowDown' && field.selectionEnd === field.value.length;
    if (event.key !== 'Enter' && !down) return;
    event.preventDefault();
    if (kind === 'text') {
      pane.editor?.commands.focus('start');
    } else {
      field.blur();
      field.closest('section')?.querySelector<HTMLElement>('.canvas :is(textarea, [role="grid"], [tabindex])')?.focus();
    }
  }

  const scene = $derived(session.meta.sceneBreak ?? '* * *');
</script>

{#snippet title()}
  <textarea
    class="title"
    data-title={active ? '' : undefined}
    rows="1"
    value={session.title}
    placeholder={kind === 'text' ? 'Title' : 'Name'}
    aria-label="Title"
    disabled={note?.trashed}
    {@attach focusTitle}
    oninput={(e) => session.rename(e.currentTarget.value.replace(/\n/g, ' '))}
    onblur={() => void session.flush()}
    onkeydown={onTitleKey}
  ></textarea>
{/snippet}

{#if session.missing}
  <div class="message">
    <h2>This note is no longer in the library</h2>
    <p>It was deleted for good, here or on another device.</p>
  </div>
{:else if !note}
  <div class="page"></div>
{:else if note.locked}
  <div class="message">
    <h2>This note is protected</h2>
    <p>Its text is encrypted. Unlock your protected notes to read it.</p>
    <Button kind="solid" icon="lock-simple-open" onclick={() => ask.unlock()}>Unlock</Button>
  </div>
{:else}
  {#if note.trashed}
    <div class="notice">
      <span>This note is in the trash.</span>
      <Button onclick={() => attempt(() => call('trash.restore', { id: note.id }))}>Take it out</Button>
    </div>
  {/if}
  {#if session.failed}
    <div class="notice bad" role="alert"><span>Not saved yet: {session.failed} Trying again.</span></div>
  {/if}

  {#if pane.version && active}
    <VersionView version={pane.version} {session} onclose={() => (pane.version = null)} />
  {:else if kind === 'book'}
    <BookView {session} {title} />
  {:else if kind === 'text'}
    <div class="page" data-scroller style:--scene-break="'{scene.replace(/['\\]/g, '\\$&')}'">
      <div class="head manuscript">{@render title()}</div>
      <TextEditor
        id={session.id}
        content={session.content}
        version={session.version}
        readonly={note.trashed}
        {onedit}
        oncount={(count) => {
          session.words = count.words;
          session.chars = count.chars;
          pane.selected = count.selected;
        }}
        bind:editor={pane.editor}
      />
    </div>
  {:else}
    <div class="tool">
      <div class="bar">{@render title()}</div>
      <div class="canvas">
        {#if session.version}
          {const load = $derived(kind && TOOLS[kind])}
          {#if load}
            {#await load() then { default: Tool }}
              <Tool content={session.content} version={session.version} readonly={note.trashed} {onedit} />
            {:catch e}
              <p class="unknown">Part of the app couldn't be loaded. Close the window and open it again. {reason(e)}</p>
            {/await}
          {:else}
            <p class="unknown">A newer HuangNotes made this kind of note. Update this one to open it.</p>
          {/if}
        {/if}
      </div>
    </div>
  {/if}
{/if}

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    container-type: inline-size;
    /* The bars that float above the text belong to the page they are over. */
    overscroll-behavior: contain;
  }
  .head {
    flex: none;
    padding: 9vh var(--gutter) 0.9em;
  }
  .title {
    display: block;
    width: 100%;
    /* Room for the tails of letters, which the field would cut off. */
    padding: 0 0 0.18em;
    border: 0;
    background: none;
    resize: none;
    overflow: hidden;
    field-sizing: content;
    font-size: 1.72em;
    font-weight: 640;
    line-height: 1.2;
    letter-spacing: -0.012em;
    text-wrap: balance;
  }
  .title:focus-visible {
    outline: none;
  }
  .title::placeholder {
    color: var(--ink-3);
    opacity: 0.75;
  }
  .title:disabled {
    color: inherit;
  }
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .bar {
    flex: none;
    padding: 4px 20px 10px;
  }
  .bar .title {
    font-size: var(--t-5);
    letter-spacing: 0;
  }
  .canvas {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    border-top: 1px solid var(--line);
  }
  .message {
    display: grid;
    flex: 1;
    align-content: center;
    justify-items: start;
    gap: 12px;
    max-width: 460px;
    margin: 0 auto;
    padding: 24px;
  }
  .message h2 {
    font-size: var(--t-5);
  }
  .message p {
    color: var(--ink-2);
  }
  .notice {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 6px 16px;
    padding: 6px 6px 6px 14px;
    border-radius: var(--r-2);
    background: var(--tint);
  }
  .notice.bad {
    padding: 10px 14px;
    background: var(--bad-tint);
    color: var(--bad);
  }
  .unknown {
    padding: 24px;
    color: var(--ink-2);
  }
</style>
