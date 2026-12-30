<script lang="ts">
  import { onDestroy, untrack, type Component } from 'svelte';
  import { call, reason } from '../lib/api';
  import TextEditor from '../lib/editor/TextEditor.svelte';
  import { listIcon } from '../lib/icons';
  import { lookStyle } from '../lib/look';
  import { library } from '../lib/state/library.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { attempt } from '../lib/state/toasts.svelte';
  import { workspace, type Pane } from '../lib/state/workspace.svelte';
  import { left } from '../lib/time';
  import type { DocNode, Kind } from '../lib/types';
  import Button from '../lib/ui/Button.svelte';
  import { ask } from '../lib/ui/dialogs.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { tip } from '../lib/ui/tip.svelte';
  import BookView from './BookView.svelte';
  import Inside from './Inside.svelte';
  import PageEdges from './PageEdges.svelte';
  import VersionView from './VersionView.svelte';

  let { session: given, pane, active }: { session: NoteSession; pane: Pane; active: boolean } = $props();
  /** The page keeps its note until it goes. What is written on it must never get into another one. */
  const session = untrack(() => given);

  interface ToolProps {
    content: DocNode;
    version: number;
    readonly: boolean;
    spelling: boolean;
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
  const staying = $derived(note?.goesAt ? left(note.goesAt) : null);

  /** Tells this page from another one with the same note. */
  const page = {};
  session.join(page);
  onDestroy(() => session.part(page));
  const onedit = (read: () => DocNode) => session.edit(read, page);
  /** The version for the editor, which has what was written in it already. */
  let version = $state(session.version);
  $effect.pre(() => {
    const next = session.version;
    if (session.writer !== page) version = next;
  });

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
  /** Holds others, so they are shown below its text. A chapter's scenes are not. */
  const holds = $derived(!session.chapter && !!library.children.get(session.id)?.length);
  $effect(() => {
    if (!library.children.has(session.id)) void attempt(() => library.load([session.id]));
  });
  const icon = $derived(listIcon({ kind: kind ?? '', icon: session.meta.icon, hasChildren: holds }));
</script>

{#snippet sign(size: number)}
  <button
    type="button"
    class="sign"
    aria-label="Change the icon"
    disabled={note?.trashed}
    onclick={() => ask.icon(session.meta.icon ?? null, (icon) => session.set({ icon }))}
    {@attach tip('Change the icon')}
  >
    <Icon name={icon} {size} />
  </button>
{/snippet}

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
    <p>
      {#if session.dirty}
        What you wrote last isn't saved yet. Unlock your protected notes, so that it can be.
      {:else}
        Its text is encrypted. Unlock your protected notes to read it.
      {/if}
    </p>
    <Button kind="solid" icon="lock-simple-open" onclick={() => ask.unlock()}>Unlock</Button>
  </div>
{:else if !note.content && kind !== 'book'}
  <!-- An empty page would look as if its text was lost, and what somebody wrote there would take its place. -->
  <div class="message">
    <h2>This note hasn't fully arrived yet</h2>
    <p>What it holds is still on its way from your other device. It shows here after the next sync.</p>
  </div>
{:else}
  {#if note.trashed}
    <div class="notice">
      <span>This note is in the trash{staying ? `, ${staying}` : ''}.</span>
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
    <div class={['page', { holds }]} data-scroller style={lookStyle(session.look)} style:--scene-break="'{scene.replace(/['\\]/g, '\\$&')}'">
      {#if !note.trashed}<PageEdges {session} />{/if}
      <div class={['head', 'manuscript', { chapter: session.chapter }]}>
        {#if !session.chapter}{@render sign(24)}{/if}
        {@render title()}
      </div>
      <TextEditor
        id={session.id}
        content={session.content}
        {version}
        readonly={note.trashed}
        look={session.look}
        inBook={session.chapter}
        {onedit}
        oncount={(count) => {
          session.words = count.words;
          session.chars = count.chars;
          pane.selected = count.selected;
        }}
        bind:editor={pane.editor}
      />
      {#if holds}<div class="inside manuscript"><Inside {session} /></div>{/if}
    </div>
  {:else}
    <div class="tool">
      <div class="bar">{@render sign(20)}{@render title()}</div>
      <div class="canvas">
        {#if session.version}
          {const load = $derived(kind && TOOLS[kind])}
          {#if load}
            {#await load() then { default: Tool }}
              <Tool content={session.content} {version} readonly={note.trashed} spelling={session.look.spelling} {onedit} />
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
    display: flex;
    flex: none;
    align-items: flex-start;
    padding: clamp(24px, 5vh, 56px) var(--gutter) 0.8em;
  }
  .head.chapter {
    padding-top: 9vh;
  }
  .sign {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: var(--r-2);
    color: var(--ink-3);
  }
  .sign:hover:not(:disabled) {
    background: var(--panel);
    color: var(--ink);
  }
  /* In the margin, so that the title begins where the text does. A narrow page
     has less of a margin, and the title makes room. */
  .head .sign {
    /* Covers the line at the edge of the text, which can be dragged. */
    position: relative;
    z-index: 2;
    background: var(--page);
    margin: 0.06em 6px 0 max(-42px, 6px - var(--gutter));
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
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 0 20px 8px 12px;
  }
  .bar .title {
    padding: 0;
    font-size: var(--t-5);
    letter-spacing: 0;
  }
  /* Short texts of notes that hold others don't push them off the screen. */
  .holds :global(.editor) {
    flex: none;
  }
  .holds :global(.ProseMirror) {
    min-height: 5em;
    padding-bottom: 2.4em;
  }
  .inside {
    flex: none;
    padding: 0 var(--gutter) 80px;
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
