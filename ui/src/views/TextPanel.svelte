<script lang="ts">
  import { library } from '../lib/state/library.svelte';
  import type { NoteSession } from '../lib/state/session.svelte';
  import { workspace } from '../lib/state/workspace.svelte';
  import Button from '../lib/ui/Button.svelte';
  import LookFields from '../lib/ui/LookFields.svelte';
  import Sample from '../lib/ui/Sample.svelte';
  import Toggle from '../lib/ui/Toggle.svelte';

  interface Props {
    session: NoteSession;
    /** Number of the page this belongs to, and whether its tab is in front. */
    pane: number;
    front: boolean;
    /** Nothing on the page shows what a change does, so the panel does. */
    sample: boolean;
  }
  let { session, pane, front, sample }: Props = $props();

  let box = $state<HTMLElement>();
  let open = $state(false);

  const id = $derived(`text-${pane}`);
  const book = $derived(session.note?.kind === 'book');
  const holds = $derived(!!library.children.get(session.id)?.length);
  const { own, model } = $derived(session);

  $effect(() => {
    if (!front) box?.hidePopover();
  });

  function onbeforetoggle(event: ToggleEvent) {
    if (event.newState === 'closed') {
      session.trying = null;
      return;
    }
    open = true;
    const { right, bottom } = document.querySelector(`[popovertarget="${id}"]`)!.getBoundingClientRect();
    Object.assign(box!.style, { right: `${Math.max(8, innerWidth - right)}px`, top: `${bottom + 6}px`, maxHeight: `${innerHeight - bottom - 20}px` });
  }

  /** It takes the focus, so that the keys work in it at once. What it holds goes only after the focus has gone back. */
  function ontoggle(event: ToggleEvent) {
    if (event.newState === 'open') box?.focus();
    else open = false;
  }

  function usual() {
    box?.hidePopover();
    workspace.visit({ name: 'settings', section: 'text' });
  }
</script>

<div bind:this={box} {id} popover="auto" role="dialog" aria-label="Text" tabindex="-1" {onbeforetoggle} {ontoggle}>
  {#if open}
    <h2>{book ? 'Texts in this book' : 'Text of this note'}</h2>
    {#if sample}<Sample look={session.look} short />{/if}
    <LookFields look={session.look} {own} drawing={sample} ontry={(part) => (session.trying = part)} onset={(part) => session.setLook(part)} />
    {#if holds && !book}
      <Toggle checked={own.inside ?? false} label="Also for the notes inside" onchange={(inside) => session.setLook({ inside: inside || undefined })} />
    {/if}
    <p>
      {#if book}
        Every note in the book follows this where it has no settings of its own.
      {:else}
        What you don't change here follows {model ? `“${model.title || 'Untitled'}”` : 'the defaults for all notes'}.
      {/if}
    </p>
    <footer>
      <Button disabled={!Object.keys(own).length} onclick={() => session.set({ look: null })}>Back to the defaults</Button>
      <button type="button" class="link" onclick={usual}>Change the defaults</button>
    </footer>
  {/if}
</div>

<style>
  [popover] {
    position: fixed;
    inset: auto;
    width: min(348px, calc(100vw - 16px));
    margin: 0;
    padding: 16px 18px 18px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    color: var(--ink);
    box-shadow: var(--shadow);
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  [popover]:popover-open {
    display: grid;
    gap: 16px;
  }
  h2 {
    font-size: var(--t-4);
  }
  p {
    font-size: var(--t-2);
    color: var(--ink-3);
    text-wrap: pretty;
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.18em;
  }
</style>
