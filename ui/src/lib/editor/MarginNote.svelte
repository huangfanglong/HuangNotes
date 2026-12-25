<script lang="ts">
  import type { Editor } from '@tiptap/core';
  import type { Mark } from '@tiptap/pm/model';
  import { untrack } from 'svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { floatBy } from './float';

  interface Props {
    editor: Editor;
    turn: number;
    kind: 'comment' | 'footnote';
    pos: number;
    /** Of the comment. The same words can have more than one. */
    id?: string;
    onclose: () => void;
  }
  let { editor, turn, kind, pos, id, onclose }: Props = $props();

  const its = (mark: Mark) => mark.type.name === 'comment' && mark.attrs.id === id;

  /** What the text holds, or null once it is gone from there. */
  function read(): string | null {
    const { doc } = editor.state;
    if (pos > doc.content.size) return null;
    if (kind === 'footnote') {
      const node = doc.nodeAt(pos);
      return node?.type.name === 'footnote' ? node.attrs.text : null;
    }
    const { nodeBefore, nodeAfter } = doc.resolve(pos);
    return [...(nodeAfter?.marks ?? []), ...(nodeBefore?.marks ?? [])].find(its)?.attrs.text ?? null;
  }

  const before = untrack(read) ?? '';
  let text = $state(before);
  let removed = false;
  /** Marks the changes made here. The history takes those with the same mark back in one step. */
  const composition = {};

  $effect(() => {
    void turn;
    if (read() === null) onclose();
  });

  /** Words with a comment may have been clicked to change the words, so the caret stays there. */
  function begin(field: HTMLTextAreaElement) {
    if (kind === 'comment' && before) return;
    field.focus();
    field.setSelectionRange(before.length, before.length);
  }

  function save() {
    const { state } = editor;
    const tr = state.tr;
    if (kind === 'footnote') {
      if (read() === null) return;
      tr.setNodeMarkup(pos, undefined, { text: text.trim() });
    } else {
      state.doc.descendants((node, at) => {
        const mark = node.marks.find(its);
        if (!mark) return;
        tr.removeMark(at, at + node.nodeSize, mark);
        tr.addMark(at, at + node.nodeSize, mark.type.create({ ...mark.attrs, text: text.trim() }));
      });
    }
    editor.view.dispatch(tr.setMeta('composition', composition));
  }

  function remove() {
    // A field that is taken away says once more that it lost the focus. By then
    // something else may be in this place.
    if (removed || editor.isDestroyed) return;
    removed = true;
    if (kind === 'comment') editor.commands.removeComment(id!);
    else if (read() !== null) editor.commands.deleteRange({ from: pos, to: pos + 1 });
    onclose();
  }

  function back() {
    onclose();
    editor.commands.focus();
  }

  function onblur({ currentTarget }: FocusEvent) {
    // Left empty, it was a slip. If the whole window lost the focus, the writer
    // is only looking something up.
    if (!text.trim() && document.activeElement !== currentTarget) remove();
  }

  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === 'Escape' || (event.key === 'Enter' && (event.ctrlKey || event.metaKey))) {
      event.preventDefault();
      if (!text.trim()) remove();
      back();
    }
  }

  const anchor = () => (editor.isDestroyed ? null : editor.view.coordsAtPos(Math.min(pos, editor.state.doc.content.size)));
</script>

<div class="note" role="dialog" aria-label={kind === 'comment' ? 'Comment' : 'Footnote'} {@attach floatBy(anchor, 'below')}>
  <textarea
    bind:value={text}
    rows="3"
    aria-label={kind === 'comment' ? 'Comment' : 'Footnote'}
    placeholder={kind === 'comment' ? 'A note to yourself. It is never printed.' : 'Text of the footnote'}
    oninput={save}
    {onkeydown}
    {onblur}
    {@attach begin}
  ></textarea>
  <div class="row">
    <span class="quiet">{kind === 'comment' ? 'Comment' : 'Footnote'}</span>
    <IconButton icon="trash" size={16} label={kind === 'comment' ? 'Remove comment' : 'Remove footnote'} onmousedown={(e) => e.preventDefault()} onclick={() => { remove(); back(); }} />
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
