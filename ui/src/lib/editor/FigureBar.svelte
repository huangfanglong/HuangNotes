<script lang="ts">
  import type { Editor } from '@tiptap/core';
  import { NodeSelection } from '@tiptap/pm/state';
  import { addMedia } from '../api';
  import { attempt } from '../state/toasts.svelte';
  import { askText } from '../ui/ask.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { figureFrom, type FigureSize } from './figure';
  import { floatBy } from './float';

  let { editor, turn }: { editor: Editor; turn: number } = $props();

  const at = $derived.by(() => {
    void turn;
    const { selection } = editor.state;
    if (selection instanceof NodeSelection) return { pos: selection.from, node: selection.node };
    const at = selection.$from;
    return { pos: at.before(), node: at.parent };
  });
  const attrs = $derived(at.node.attrs);

  const SIZES: { value: FigureSize; label: string }[] = [
    { value: 'small', label: 'Small' },
    { value: 'column', label: 'As wide as the text' },
    { value: 'wide', label: 'Wider than the text' },
    { value: 'full', label: 'Across the page' },
  ];

  function set(changes: Record<string, unknown>) {
    const node = editor.state.doc.nodeAt(at.pos);
    if (node) editor.view.dispatch(editor.state.tr.setNodeMarkup(at.pos, undefined, { ...node.attrs, ...changes }));
  }

  async function describe() {
    const alt = await askText({
      title: 'Describe the picture',
      text: 'Read aloud to readers who can’t see it, and kept in the e-book.',
      value: attrs.alt,
      action: 'Save description',
    });
    if (alt !== null) set({ alt: alt.trim() });
  }

  async function exchange() {
    const file = (await attempt(() => addMedia(undefined, false)))?.[0];
    const figure = file && figureFrom(file);
    if (figure) set(figure.attrs.media === attrs.media ? { ...figure.attrs, alt: attrs.alt } : figure.attrs);
  }

  function sizes(event: MouseEvent) {
    openMenu(event.currentTarget as HTMLElement, [
      ...SIZES.map(({ value, label }) => ({
        label,
        checked: attrs.size === value && attrs.float === 'none',
        run: () => set({ size: value, float: 'none' }),
      })),
      'line',
      { label: 'Left, text beside it', checked: attrs.float === 'left', run: () => set({ float: 'left', size: 'column' }) },
      { label: 'Right, text beside it', checked: attrs.float === 'right', run: () => set({ float: 'right', size: 'column' }) },
    ]);
  }

  const anchor = $derived.by(() => {
    void turn;
    const { pos } = at;
    return () => {
      const dom = editor.isDestroyed ? null : editor.view.nodeDOM(pos);
      const media = dom instanceof HTMLElement ? dom.querySelector('.media') : null;
      if (!media) return null;
      const box = media.getBoundingClientRect();
      // Over the top edge of a tall picture, so the bar never leaves the screen.
      return { left: box.left, right: box.right, top: Math.max(box.top, 100), bottom: Math.max(box.top, 100) + 8 };
    };
  });
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="bar" role="toolbar" aria-label="Picture" onmousedown={(e) => e.preventDefault()} {@attach floatBy(anchor)}>
  <IconButton icon="frame-corners" label="Size and position" onclick={sizes} />
  <IconButton icon="article" label="Describe the picture" on={!!attrs.alt} onclick={describe} />
  {#if attrs.media === 'video'}
    <IconButton icon="repeat" label="Play in a loop" on={attrs.loop} onclick={() => set({ loop: !attrs.loop })} />
    <IconButton icon="play" label="Start by itself, without sound" on={attrs.autoplay} onclick={() => set({ autoplay: !attrs.autoplay })} />
  {/if}
  <IconButton icon="arrows-clockwise" label="Use another file" onclick={exchange} />
  <IconButton
    icon="trash"
    label="Take it out"
    onclick={() => editor.chain().focus().deleteRange({ from: at.pos, to: at.pos + at.node.nodeSize }).run()}
  />
</div>

<style>
  .bar {
    position: fixed;
    z-index: 40;
    display: flex;
    gap: 1px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
  }
</style>
