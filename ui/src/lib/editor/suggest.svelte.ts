/** The lists that open while writing: `/` inserts something, `@` links a note. */
import { Extension, type Editor, type Range } from '@tiptap/core';
import { PluginKey } from '@tiptap/pm/state';
import { Suggestion, type SuggestionKeyDownProps, type SuggestionProps } from '@tiptap/suggestion';
import { addMedia, call } from '../api';
import { listIcon } from '../icons';
import { library } from '../state/library.svelte';
import { attempt } from '../state/toasts.svelte';
import type { Found, Kind } from '../types';

export interface Option {
  key: string;
  label: string;
  /** Where a note is, or what an insertion does. */
  detail?: string;
  icon: string | null;
  run: (editor: Editor, range: Range) => unknown;
}

export const suggestions = $state<{ open: boolean; options: Option[]; at: number; x: number; y: number; below: boolean; empty: string }>({
  open: false,
  options: [],
  at: 0,
  x: 0,
  y: 0,
  below: true,
  empty: '',
});

let pick: ((option: Option) => void) | null = null;

export function choose(index: number): void {
  const option = suggestions.options[index];
  if (option) pick?.(option);
}

function list(empty: string) {
  const show = (props: SuggestionProps<Option, Option>) => {
    const box = props.clientRect?.();
    if (!box) return;
    pick = props.command;
    const below = box.bottom < innerHeight - 320 || box.top < 340;
    Object.assign(suggestions, {
      open: true,
      options: props.items,
      at: 0,
      x: Math.min(box.left, innerWidth - 340),
      y: below ? box.bottom + 6 : box.top - 6,
      below,
      empty,
    });
  };
  return () => ({
    onStart: show,
    onUpdate: show,
    onExit: () => {
      suggestions.open = false;
      pick = null;
    },
    onKeyDown: ({ event }: SuggestionKeyDownProps) => {
      const count = suggestions.options.length;
      if (event.key === 'Escape') {
        suggestions.open = false;
        return true;
      }
      if (!count || !suggestions.open) return false;
      if (event.key === 'ArrowDown') suggestions.at = (suggestions.at + 1) % count;
      else if (event.key === 'ArrowUp') suggestions.at = (suggestions.at + count - 1) % count;
      else if (event.key === 'Enter' || event.key === 'Tab') choose(suggestions.at);
      else return false;
      return true;
    },
  });
}

/** Makes a note inside the one being written and shows it in the text. */
async function embedNew(editor: Editor, parent: string, kind: Kind, title: string): Promise<void> {
  const id = await attempt(() => library.create(parent, kind, title, { meta: { include: false } }));
  if (id) editor.chain().focus().insertContent({ type: 'noteEmbed', attrs: { note: id } }).run();
}

function insertions(noteId: string, inBook: boolean, footnote: (editor: Editor) => void): (Option & { words: string })[] {
  const simple = (key: string, label: string, icon: string, words: string, run: (editor: Editor) => unknown, detail?: string) => ({
    key,
    label,
    icon,
    words,
    detail,
    run: (editor: Editor, range: Range) => {
      editor.chain().focus().deleteRange(range).run();
      return run(editor);
    },
  });
  const divide = (e: Editor) => e.chain().focus().setHorizontalRule().run();
  return [
    // In a chapter it is what is inserted most.
    ...(inBook ? [simple('scene', 'Scene break', 'asterisk', 'divider line rule', divide)] : []),
    simple('media', 'Picture, video or sound', 'image', 'photo image gif animation audio illustration file', async (e) => {
      const files = await attempt(() => addMedia());
      if (files?.length) e.chain().focus().insertFigures(files).run();
    }),
    simple('h1', 'Large heading', 'text-h-one', 'title', (e) => e.chain().focus().setHeading({ level: 1 }).run()),
    simple('h2', 'Medium heading', 'text-h-two', 'title', (e) => e.chain().focus().setHeading({ level: 2 }).run()),
    simple('h3', 'Small heading', 'text-h-three', 'title', (e) => e.chain().focus().setHeading({ level: 3 }).run()),
    simple('quote', 'Quotation', 'quotes', 'blockquote letter epigraph', (e) => e.chain().focus().setBlockquote().run()),
    simple('footnote', 'Footnote', 'text-superscript', 'note reference', footnote),
    simple('bullets', 'List', 'list-bullets', 'bulleted points', (e) => e.chain().focus().toggleBulletList().run()),
    simple('numbers', 'Numbered list', 'list-numbers', 'ordered', (e) => e.chain().focus().toggleOrderedList().run()),
    simple('tasks', 'To-do list', 'check-square', 'task checkbox', (e) => e.chain().focus().toggleTaskList().run()),
    simple('table', 'Table', 'table', 'grid rows columns', (e) => e.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()),
    simple('code', 'Code block', 'code-block', 'program snippet', (e) => e.chain().focus().setCodeBlock().run()),
    ...(inBook ? [] : [simple('line', 'Line across', 'minus', 'divider horizontal rule', divide)]),
    simple('sheet', 'Spreadsheet', 'table', 'calculate formula cells', (e) => embedNew(e, noteId, 'sheet', 'Sheet'), 'A new note inside this one'),
    simple('mindmap', 'Mind map', 'tree-structure', 'ideas branches', (e) => embedNew(e, noteId, 'mindmap', 'Mind map'), 'A new note inside this one'),
    simple('sketch', 'Sketch or diagram', 'scribble-loop', 'draw drawing diagram whiteboard', (e) => embedNew(e, noteId, 'sketch', 'Sketch'), 'A new note inside this one'),
  ];
}

export const Insert = Extension.create<{ note: string; inBook: boolean; footnote: (editor: Editor) => void }>({
  name: 'insertMenu',
  addProseMirrorPlugins() {
    const { note, inBook, footnote } = this.options;
    const all = insertions(note, inBook, footnote);
    return [
      Suggestion<Option, Option>({
        editor: this.editor,
        pluginKey: new PluginKey('insertMenu'),
        char: '/',
        // After a letter a slash is a slash: and/or, 1/2.
        allowedPrefixes: [' ', '\n'],
        allow: ({ state, range }) => {
          const { parent } = state.doc.resolve(range.from);
          return !parent.type.spec.code && parent.type.name !== 'figure';
        },
        items: ({ query }) => {
          const q = query.toLowerCase();
          return all.filter((o) => o.label.toLowerCase().includes(q) || o.words.split(' ').some((w) => w.startsWith(q)));
        },
        command: ({ editor, range, props }) => void props.run(editor, range),
        render: list(''),
      }),
    ];
  },
});

export const MentionNote = Extension.create<{ note: string }>({
  name: 'mentionNote',
  addProseMirrorPlugins() {
    const own = this.options.note;
    const link = (id: string, text: string) => (editor: Editor, range: Range) =>
      editor
        .chain()
        .focus()
        .insertContentAt(range, [{ type: 'text', text, marks: [{ type: 'link', attrs: { href: `note:${id}` } }] }])
        .unsetMark('link')
        .run();
    return [
      Suggestion<Option, Option>({
        editor: this.editor,
        pluginKey: new PluginKey('mentionNote'),
        char: '@',
        allowSpaces: true,
        allowedPrefixes: [' ', '\n', '(', '“', '‘', '"', "'", '—'],
        allow: ({ state, range }) => !state.doc.resolve(range.from).parent.type.spec.code,
        items: async ({ query }) => {
          // Prose may hold an @ as well. Give up once it reads like a sentence.
          if (query.length > 48 || query.split(' ').length > 6) return [];
          const found = await call<Found[]>('search.titles', { query, limit: 9 }).catch(() => []);
          const options = found
            .filter((note) => note.id !== own && note.title)
            .map<Option>((note) => ({
              key: note.id,
              label: note.title,
              detail: note.path.map((c) => c.title || 'Protected note').join(' / '),
              icon: listIcon(note),
              run: link(note.id, note.title),
            }));
          const name = query.trim();
          if (name.length > 1 && !found.some((note) => note.title.toLowerCase() === name.toLowerCase())) {
            options.push({
              key: 'new',
              label: `New note “${name}”`,
              detail: 'Kept out of the manuscript',
              icon: 'plus',
              run: async (editor, range) => {
                const id = await attempt(async () => library.create(await shelfFor(own), 'text', name, { meta: { include: false } }));
                if (id) link(id, name)(editor, range);
              },
            });
          }
          return options;
        },
        command: ({ editor, range, props }) => void props.run(editor, range),
        render: list('No note with that title'),
      }),
    ];
  },
});

/** New people and places go next to the book's other notes, or to the top. */
async function shelfFor(id: string): Promise<string> {
  const { places } = await call<{ places: { id: string; kind: string }[][] }>('note.get', { id });
  const book = places[0]?.find((c) => c.kind === 'book');
  if (!book) return places[0]?.at(-1)?.id ?? 'root';
  const rows = await call<{ id: string; outside: boolean; hasChildren: boolean }[]>('tree.children', { parent: book.id });
  return rows.find((row) => row.outside && row.hasChildren)?.id ?? book.id;
}
