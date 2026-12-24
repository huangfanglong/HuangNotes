<script lang="ts">
  import type { Editor } from '@tiptap/core';
  import IconButton from '../ui/IconButton.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { floatBy } from './float';

  let { editor, turn }: { editor: Editor; turn: number } = $props();
  const run = () => editor.chain().focus();

  const anchor = $derived.by(() => {
    void turn;
    const at = editor.state.selection.$from;
    let depth = at.depth;
    while (depth > 0 && at.node(depth).type.name !== 'table') depth--;
    const pos = depth ? at.before(depth) : 0;
    return () => {
      const dom = editor.isDestroyed ? null : editor.view.nodeDOM(pos);
      return dom instanceof HTMLElement ? dom.getBoundingClientRect() : null;
    };
  });

  function more(event: MouseEvent) {
    openMenu(event.currentTarget as HTMLElement, [
      { label: 'Heading row', checked: editor.isActive('tableHeader'), run: () => run().toggleHeaderRow().run() },
      { label: 'Merge or split cells', run: () => run().mergeOrSplit().run() },
      'line',
      { label: 'Delete row', run: () => run().deleteRow().run() },
      { label: 'Delete column', run: () => run().deleteColumn().run() },
      { label: 'Delete table', icon: 'trash', danger: true, run: () => run().deleteTable().run() },
    ]);
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="bar" role="toolbar" aria-label="Table" onmousedown={(e) => e.preventDefault()} {@attach floatBy(anchor)}>
  <IconButton icon="rows" label="Add a row below" onclick={() => run().addRowAfter().run()} />
  <IconButton icon="columns" label="Add a column after" onclick={() => run().addColumnAfter().run()} />
  <IconButton icon="dots-three" label="More for this table" onclick={more} />
</div>

<style>
  .bar {
    position: fixed;
    z-index: 39;
    display: flex;
    gap: 1px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
  }
</style>
