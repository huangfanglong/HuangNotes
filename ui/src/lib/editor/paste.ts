/** Files, pages and Markdown that are pasted or dropped into a text. */
import { Extension, type Editor } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import type { EditorView } from '@tiptap/pm/view';
import { call, upload } from '../api';
import { toasts } from '../state/toasts.svelte';
import type { DocNode, FileInfo, Row } from '../types';
import { mediaOf } from './figure';

/** The data type of rows dragged from the tree. */
export const ROWS = 'application/x-huangnotes';

/** Undoes what Word and Google Docs wrap around copied text. */
export function cleanHtml(html: string): string {
  return html
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<(style|script|xml)\b[^>]*>[\s\S]*?<\/\1>/gi, '')
    .replace(/<\/?(meta|link|o:p)\b[^>]*>/gi, '')
    .replace(/<b\b[^>]*font-weight:\s*normal[^>]*>([\s\S]*)<\/b>/i, '$1')
    .replace(/<span[^>]*mso-tab-count[^>]*>[\s\S]*?<\/span>/gi, ' ');
}

const BLOCKS = /^(#{1,4} \S|[-*+] \S|\d+[.)] \S|> \S|```|\*\*\*$|!\[[^\]]*\]\()/m;

export function looksLikeMarkdown(text: string): boolean {
  return BLOCKS.test(text) || /(^|\s)(\*\*\S.*?\S\*\*|\[[^\]]+\]\(https?:)/.test(text);
}

async function addFiles(editor: Editor, files: File[], at?: number): Promise<void> {
  const media = files.filter((file) => mediaOf(file.type));
  if (media.length < files.length) toasts.show('Only pictures, video and sound can go into a text.', undefined, true);
  if (!media.length) return;
  const added: FileInfo[] = [];
  for (const file of media) {
    try {
      // A pasted screenshot comes without a useful name.
      added.push(await upload(file, file.name || `Picture ${new Date().toLocaleString()}.png`));
    } catch (e) {
      toasts.error(e);
    }
  }
  if (added.length) editor.commands.insertFigures(added, at);
}

/** Gets the pictures a pasted page points to and puts stored files in place. */
async function fetchPictures(editor: Editor): Promise<void> {
  const wanted = new Set<string>();
  editor.state.doc.descendants((node) => {
    const file: unknown = node.type.name === 'figure' && node.attrs.file;
    if (typeof file === 'string' && file.startsWith('fetch:')) wanted.add(file);
  });
  for (const placeholder of wanted) {
    const info = await fetchOne(placeholder.slice('fetch:'.length)).catch(() => null);
    if (editor.isDestroyed) return;
    const tr = editor.state.tr;
    editor.state.doc.descendants((node, pos) => {
      if (node.type.name !== 'figure' || node.attrs.file !== placeholder) return;
      const at = tr.mapping.map(pos);
      if (info) {
        const { hash, width, height } = info;
        tr.setNodeMarkup(at, undefined, { ...node.attrs, file: hash, width, height });
      } else {
        tr.delete(at, at + node.nodeSize);
      }
    });
    if (!info) toasts.show("A picture on that page couldn't be fetched.", undefined, true);
    editor.view.dispatch(tr);
  }
}

async function fetchOne(src: string): Promise<FileInfo> {
  if (src.startsWith('data:')) return upload(await (await fetch(src)).blob(), 'Pasted picture');
  return call<FileInfo>('file.fetch', { url: src });
}

function dropRows(editor: Editor, view: EditorView, event: DragEvent): boolean {
  const data = event.dataTransfer?.getData(ROWS);
  const at = view.posAtCoords({ left: event.clientX, top: event.clientY });
  if (!data || !at) return false;
  const rows = JSON.parse(data) as Pick<Row, 'id' | 'title' | 'kind'>[];
  for (const row of rows) {
    const embed = ['sheet', 'mindmap', 'sketch', 'map'].includes(row.kind);
    const node = embed
      ? { type: 'noteEmbed', attrs: { note: row.id } }
      : { type: 'text', text: row.title || 'Untitled', marks: [{ type: 'link', attrs: { href: `note:${row.id}` } }] };
    editor.chain().focus().insertContentAt(at.pos, node).run();
  }
  return true;
}

export const Paste = Extension.create({
  name: 'pasteAnything',
  addProseMirrorPlugins() {
    const { editor } = this;
    return [
      new Plugin({
        key: new PluginKey('pasteAnything'),
        props: {
          transformPastedHTML: cleanHtml,
          handlePaste(view, event) {
            const data = event.clipboardData;
            if (!data || view.state.selection.$from.parent.type.spec.code) return false;
            const files = [...data.files];
            const html = data.getData('text/html');
            // Office programs add a picture of the text to the text itself.
            if (files.length && !/<(p|div|table|li|h\d)\b/i.test(html)) {
              void addFiles(editor, files);
              return true;
            }
            const text = data.getData('text/plain');
            if (!html && looksLikeMarkdown(text)) {
              void call<DocNode>('convert.markdown', { text })
                .then((doc) => editor.chain().focus().insertContent(doc.content ?? []).run())
                .catch(() => editor.chain().focus().insertContent(text).run());
              return true;
            }
            if (/<img\b/i.test(html)) setTimeout(() => void fetchPictures(editor));
            return false;
          },
          handleDrop(view, event, _slice, moved) {
            if (moved) return false;
            if (dropRows(editor, view, event)) return true;
            const files = [...(event.dataTransfer?.files ?? [])];
            if (!files.length) {
              if (/<img\b/i.test(event.dataTransfer?.getData('text/html') ?? '')) setTimeout(() => void fetchPictures(editor));
              return false;
            }
            const at = view.posAtCoords({ left: event.clientX, top: event.clientY });
            const $at = at && view.state.doc.resolve(at.pos);
            void addFiles(editor, files, $at ? ($at.depth ? $at.after(1) : $at.pos) : undefined);
            return true;
          },
          clipboardTextSerializer: (slice) =>
            slice.content.textBetween(0, slice.content.size, '\n\n', (node) => {
              if (node.type.name === 'horizontalRule') return '* * *';
              return node.type.name === 'hardBreak' ? '\n' : '';
            }),
        },
      }),
    ];
  },
});
