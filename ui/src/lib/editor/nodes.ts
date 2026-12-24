/** Nodes and marks that novels need and TipTap doesn't have. */
import { Mark, Node, mergeAttributes } from '@tiptap/core';
import { Highlight } from '@tiptap/extension-highlight';
import { HorizontalRule } from '@tiptap/extension-horizontal-rule';
import { markOf } from '../marks';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    comment: {
      setComment: (attrs: { id: string; text: string; at: number }) => ReturnType;
      removeComment: (id: string) => ReturnType;
    };
    ruby: {
      setRuby: (rt: string) => ReturnType;
    };
  }
}

/** Scenes are divided by a sign, not by a rule. The book chooses which. */
export const SceneBreak = HorizontalRule.extend({
  renderHTML({ HTMLAttributes }) {
    return ['hr', mergeAttributes(HTMLAttributes, { class: 'scene' })];
  },
});

/** A marker in one of four colours. */
export const Marker = Highlight.extend({
  addAttributes: () => ({
    color: {
      default: '1',
      parseHTML: (element: HTMLElement) => markOf(element) ?? '1',
      renderHTML: ({ color }: { color?: string }) => ({ 'data-color': color }),
    },
  }),
  parseHTML: () => [
    { tag: 'mark' },
    // Word and Google Docs colour the background instead.
    { tag: 'span[style*="background"]', consuming: false, getAttrs: (element) => (markOf(element) ? null : false) },
  ],
});

export const Footnote = Node.create({
  name: 'footnote',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,

  addAttributes() {
    return { text: { default: '', parseHTML: (e) => e.getAttribute('data-text') ?? '' } };
  },
  parseHTML() {
    return [{ tag: 'sup[data-footnote]' }];
  },
  renderHTML({ node }) {
    // The number comes from a CSS counter, so it is right after every edit.
    return ['sup', { 'data-footnote': '', 'data-text': node.attrs.text, title: node.attrs.text }];
  },
  renderText({ node }) {
    return `[${node.attrs.text}]`;
  },
});

/** Shows a sheet, sketch, mind map or map inside a text. */
export const NoteEmbed = Node.create({
  name: 'noteEmbed',
  group: 'block',
  atom: true,
  draggable: true,

  addAttributes() {
    return { note: { default: '', parseHTML: (e) => e.getAttribute('data-note') ?? '' } };
  },
  parseHTML() {
    return [{ tag: 'div[data-note]' }];
  },
  renderHTML({ node }) {
    return ['div', { 'data-note': node.attrs.note }];
  },
});

/** A private note in the margin. It never reaches an export. */
export const Comment = Mark.create({
  name: 'comment',
  // Writing on at its end doesn't stretch the comment.
  inclusive: false,
  excludes: '',

  addAttributes() {
    return {
      id: { default: '', parseHTML: (e) => e.getAttribute('data-comment') ?? '' },
      text: { default: '', parseHTML: (e) => e.getAttribute('data-text') ?? '' },
      at: { default: 0, parseHTML: (e) => Number(e.getAttribute('data-at')) || 0 },
    };
  },
  parseHTML() {
    return [{ tag: 'span[data-comment]' }];
  },
  renderHTML({ mark }) {
    const { id, text, at } = mark.attrs;
    return ['span', { class: 'comment', 'data-comment': id, 'data-text': text, 'data-at': at }, 0];
  },
  addCommands() {
    return {
      setComment:
        (attrs) =>
        ({ commands }) =>
          commands.setMark(this.name, attrs),
      removeComment:
        (id) =>
        ({ tr, state, dispatch }) => {
          state.doc.descendants((node, pos) => {
            const mark = node.marks.find((m) => m.type.name === 'comment' && m.attrs.id === id);
            if (mark) tr.removeMark(pos, pos + node.nodeSize, mark);
          });
          dispatch?.(tr);
          return true;
        },
    };
  },
});

/** Furigana or pinyin above the text. */
export const Ruby = Mark.create({
  name: 'ruby',
  inclusive: false,

  addAttributes() {
    return { rt: { default: '' } };
  },
  parseHTML() {
    return [
      {
        tag: 'ruby',
        getAttrs: (element) => ({ rt: [...element.querySelectorAll('rt')].map((e) => e.textContent).join('') }),
        contentElement: (element) => {
          const base = (element as HTMLElement).cloneNode(true) as HTMLElement;
          base.querySelectorAll('rt, rp').forEach((e) => e.remove());
          return base;
        },
      },
    ];
  },
  renderHTML({ mark }) {
    return ['ruby', ['span', 0], ['rt', { contenteditable: 'false' }, mark.attrs.rt]];
  },
  addCommands() {
    return {
      setRuby:
        (rt) =>
        ({ commands }) =>
          rt ? commands.setMark(this.name, { rt }) : commands.unsetMark(this.name),
    };
  },
});
