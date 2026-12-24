/** Code blocks. The languages that colour them are fetched with the first one. */
import { findChildren, type Editor } from '@tiptap/core';
import { CodeBlockLowlight } from '@tiptap/extension-code-block-lowlight';
import { createLowlight } from 'lowlight';

const lowlight = createLowlight();
let languages: Promise<void> | undefined;
let ready = false;

async function fetchLanguages(): Promise<void> {
  const { common } = await import('./languages');
  lowlight.register(common);
  ready = true;
}

async function colour(editor: Editor, name: string): Promise<void> {
  const blocks = () => findChildren(editor.state.doc, (node) => node.type.name === name);
  if (!blocks().length) return;
  await (languages ??= fetchLanguages());
  if (editor.isDestroyed) return;
  // The colours are worked out again for a block that is touched.
  const tr = editor.state.tr.setMeta('addToHistory', false).setMeta('outside', true);
  for (const { node, pos } of blocks()) tr.setNodeMarkup(pos, undefined, node.attrs);
  editor.view.dispatch(tr);
}

export const CodeBlock = CodeBlockLowlight.extend({
  onCreate() {
    if (!ready) void colour(this.editor, this.name);
  },
  onTransaction({ transaction }) {
    const { parent } = transaction.selection.$head;
    if (!ready && transaction.docChanged && (parent.type.spec.code || transaction.getMeta('paste'))) void colour(this.editor, this.name);
  },
}).configure({ lowlight, enableTabIndentation: true });
