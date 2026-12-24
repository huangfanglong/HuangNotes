/** Shows a version from elsewhere without disturbing the caret. */
import type { Editor } from '@tiptap/core';
import { Node as ProseNode } from '@tiptap/pm/model';
import type { DocNode } from '../types';

/**
 * Replaces only the blocks that differ, so the caret, the scroll position and
 * the undo history of everything else stay as they are.
 */
export function showContent(editor: Editor, content: DocNode): void {
  const { state, view } = editor;
  const next = ProseNode.fromJSON(state.schema, content);
  const [a, b] = [state.doc, next];
  let start = 0;
  while (start < a.childCount && start < b.childCount && a.child(start).eq(b.child(start))) start++;
  let end = 0;
  const room = Math.min(a.childCount, b.childCount) - start;
  while (end < room && a.child(a.childCount - 1 - end).eq(b.child(b.childCount - 1 - end))) end++;
  if (start === a.childCount && start === b.childCount) return;

  let from = 0;
  for (let i = 0; i < start; i++) from += a.child(i).nodeSize;
  let to = a.content.size;
  for (let i = 0; i < end; i++) to -= a.child(a.childCount - 1 - i).nodeSize;
  const middle = [];
  for (let i = start; i < b.childCount - end; i++) middle.push(b.child(i));
  view.dispatch(state.tr.replaceWith(from, to, middle).setMeta('addToHistory', false).setMeta('outside', true));
}

/** Whether this version of the editor can show a document without losing any of it. */
export function understands(editor: Editor, content: DocNode): boolean {
  try {
    ProseNode.fromJSON(editor.schema, content).check();
    return true;
  } catch {
    return false;
  }
}
