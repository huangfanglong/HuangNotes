<script lang="ts">
  import type { Pane } from '../lib/state/workspace.svelte';
  import { ago } from '../lib/time';
  import { keys } from '../lib/ui/tip.svelte';

  let { pane }: { pane: Pane } = $props();
  let turn = $state(0);

  $effect(() => {
    const editor = pane.editor;
    if (!editor) return;
    const read = () => turn++;
    editor.on('update', read);
    return () => void editor.off('update', read);
  });

  /** Marks with the same id belong to one comment, whatever other marks split them. */
  const comments = $derived.by(() => {
    void turn;
    const out = new Map<string, { id: string; text: string; at: number; quote: string; from: number; to: number }>();
    pane.editor?.state.doc.descendants((node, pos) => {
      for (const mark of node.marks) {
        if (mark.type.name !== 'comment') continue;
        const { id, text, at } = mark.attrs;
        const known = out.get(id);
        if (known) {
          known.quote += node.text ?? '';
          known.to = pos + node.nodeSize;
        } else {
          out.set(id, { id, text, at, quote: node.text ?? '', from: pos, to: pos + node.nodeSize });
        }
      }
    });
    return [...out.values()];
  });

  function go(comment: { from: number; to: number }) {
    pane.editor?.chain().focus().setTextSelection({ from: comment.from, to: comment.to }).scrollIntoView().run();
  }
</script>

{#each comments as comment (comment.id)}
  <button type="button" onclick={() => go(comment)}>
    <span class="quote">{comment.quote}</span>
    <span>{comment.text}</span>
    {#if comment.at}<span class="quiet when">{ago(comment.at)}</span>{/if}
  </button>
{:else}
  <p class="quiet">
    Select some text and press {keys('Mod+Alt+M')} to leave yourself a comment. Comments are never printed or exported.
  </p>
{/each}

<style>
  button {
    display: grid;
    gap: 3px;
    width: calc(100% + 20px);
    margin-left: -10px;
    padding: 10px;
    border-radius: var(--r-2);
    text-align: left;
  }
  button:hover {
    background: var(--well);
  }
  button + button {
    margin-top: 2px;
  }
  .quote {
    display: -webkit-box;
    overflow: hidden;
    font-family: var(--face), serif;
    color: var(--ink-2);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .when {
    font-size: var(--t-1);
  }
  p {
    text-wrap: pretty;
  }
</style>
