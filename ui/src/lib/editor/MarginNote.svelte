<script lang="ts">
  import type { Editor } from '@tiptap/core';
  import { untrack } from 'svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { floatBy } from './float';

  interface Props {
    editor: Editor;
    turn: number;
    kind: 'comment' | 'footnote';
    pos: number;
    onclose: () => void;
  }
  let { editor, turn, kind, pos, onclose }: Props = $props();

  function read(): { id: string; text: string } | null {
    if (kind === 'footnote') {
      const node = editor.state.doc.nodeAt(pos);
      return node?.type.name === 'footnote' ? { id: '', text: node.attrs.text } : null;
    }
    const at = editor.state.doc.resolve(pos);
    const mark = [...(at.nodeAfter?.marks ?? []), ...(at.nodeBefore?.marks ?? [])].find((m) => m.type.name === 'comment');
    return mark ? { id: mark.attrs.id, text: mark.attrs.text } : null;
  }

  let text = $state(untrack(() => read()?.text ?? ''));
  const id = untrack(() => read()?.id ?? '');

  $effect(() => {
    void turn;
    if (!read()) onclose();
  });

  function save() {
    const { state } = editor;
    const tr = state.tr;
    if (kind === 'footnote') {
      if (state.doc.nodeAt(pos)?.type.name !== 'footnote') return;
      tr.setNodeMarkup(pos, undefined, { text: text.trim() });
    } else {
      state.doc.descendants((node, at) => {
        const mark = node.marks.find((m) => m.type.name === 'comment' && m.attrs.id === id);
        if (!mark) return;
        tr.removeMark(at, at + node.nodeSize, mark);
        tr.addMark(at, at + node.nodeSize, mark.type.create({ ...mark.attrs, text: text.trim() }));
      });
    }
    editor.view.dispatch(tr);
  }

  function remove() {
    if (kind === 'footnote') editor.chain().focus().deleteRange({ from: pos, to: pos + 1 }).run();
    else editor.chain().focus().removeComment(id).run();
    onclose();
  }

  function finish() {
    if (editor.isDestroyed) return;
    // Left empty, it was a slip.
    if (!text.trim()) remove();
    else save();
  }

  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape' || (event.key === 'Enter' && (event.ctrlKey || event.metaKey))) {
      event.preventDefault();
      finish();
      onclose();
      editor.commands.focus();
    }
  }

  const anchor = () => (editor.isDestroyed ? null : editor.view.coordsAtPos(Math.min(pos, editor.state.doc.content.size)));
</script>

<div class="note" role="dialog" aria-label={kind === 'comment' ? 'Comment' : 'Footnote'} {@attach floatBy(anchor, 'below')}>
  <!-- svelte-ignore a11y_autofocus -->
  <textarea
    bind:value={text}
    autofocus
    rows="3"
    aria-label={kind === 'comment' ? 'Comment' : 'Footnote'}
    placeholder={kind === 'comment' ? 'A note to yourself. It is never printed.' : 'Text of the footnote'}
    {onkeydown}
    onblur={finish}
  ></textarea>
  <div class="row">
    <span class="quiet">{kind === 'comment' ? 'Comment' : 'Footnote'}</span>
    <IconButton icon="trash" size={16} label={kind === 'comment' ? 'Remove comment' : 'Remove footnote'} onmousedown={(e) => e.preventDefault()} onclick={remove} />
  </div>
</div>

<style>
  .note {
    position: fixed;
    z-index: 42;
    width: 320px;
    padding: 8px 8px 2px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
  }
  textarea {
    width: 100%;
    padding: 4px 6px;
    border: 0;
    background: none;
    resize: vertical;
    line-height: 1.5;
    field-sizing: content;
    max-height: 260px;
  }
  textarea:focus {
    outline: none;
  }
  textarea::placeholder {
    color: var(--ink-3);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 6px;
    font-size: var(--t-2);
  }
</style>
