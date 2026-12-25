<script lang="ts">
  import { Editor, type AnyExtension } from '@tiptap/core';
  import { TaskItem, TaskList } from '@tiptap/extension-list';
  import { Subscript } from '@tiptap/extension-subscript';
  import { Superscript } from '@tiptap/extension-superscript';
  import { TableKit } from '@tiptap/extension-table';
  import { TextAlign } from '@tiptap/extension-text-align';
  import { Placeholder } from '@tiptap/extensions';
  import { NodeSelection, TextSelection } from '@tiptap/pm/state';
  import { StarterKit } from '@tiptap/starter-kit';
  import { mount, unmount, untrack } from 'svelte';
  import { openOutside } from '../api';
  import type { Look } from '../look';
  import { settings } from '../state/settings.svelte';
  import { workspace } from '../state/workspace.svelte';
  import type { DocNode } from '../types';
  import { countWords } from '../words';
  import { CodeBlock } from './code';
  import EmbedView from './EmbedView.svelte';
  import { Figure } from './figure';
  import FigureBar from './FigureBar.svelte';
  import { Find, search } from './find';
  import FindBar from './FindBar.svelte';
  import { FocusLine } from './focus';
  import FormatBar from './FormatBar.svelte';
  import MarginNote from './MarginNote.svelte';
  import NotePeek from './NotePeek.svelte';
  import { Comment, Footnote, Marker, NoteEmbed, Ruby, SceneBreak } from './nodes';
  import { Paste } from './paste';
  import { showContent, understands } from './replace';
  import SuggestList from './SuggestList.svelte';
  import { Insert, MentionNote } from './suggest.svelte';
  import TableBar from './TableBar.svelte';
  import { Typing } from './typing';

  interface Props {
    id: string;
    content: DocNode;
    version: number;
    readonly: boolean;
    look: Look;
    /** A break is a pause between scenes, not a line. */
    inBook?: boolean;
    placeholder?: string;
    language?: string;
    onedit: (read: () => DocNode) => void;
    oncount?: (count: { words: number; chars: number; selected: number }) => void;
    /** The editor once it is ready, for the panel beside it. */
    editor?: Editor;
  }
  let {
    id,
    content,
    version,
    readonly,
    look,
    inBook = false,
    placeholder = 'Write, or type / to insert something',
    language,
    onedit,
    oncount,
    editor = $bindable(),
  }: Props = $props();

  let unknown = $state(false);
  let finding = $state<{ text: string } | null>(null);
  /** Rises with every change of text or selection, for what floats above. */
  let turn = $state(0);
  let margin = $state<{ kind: 'comment' | 'footnote'; pos: number; id?: string } | null>(null);
  let shown = -1;
  let countTimer: ReturnType<typeof setTimeout> | undefined;

  function extensions(): AnyExtension[] {
    return [
      StarterKit.configure({
        heading: { levels: [1, 2, 3, 4] },
        horizontalRule: false,
        codeBlock: false,
        link: {
          openOnClick: false,
          autolink: true,
          defaultProtocol: 'https',
          protocols: ['note'],
          isAllowedUri: (url) => /^(https?:|mailto:|note:)/i.test(url),
          HTMLAttributes: { target: null, rel: null, class: null },
        },
        dropcursor: { color: 'var(--accent)', width: 2 },
      }),
      SceneBreak,
      CodeBlock,
      TextAlign.configure({ types: ['heading', 'paragraph'] }),
      Marker,
      Subscript,
      Superscript,
      TaskList,
      TaskItem.configure({ nested: true }),
      TableKit.configure({ table: { resizable: true, lastColumnResizable: false } }),
      Placeholder.configure({ placeholder: ({ node }) => (node.type.name === 'paragraph' ? placeholder : '') }),
      Figure,
      Footnote,
      NoteEmbed.extend({
        addNodeView: () => ({ node }) => {
          const dom = document.createElement('div');
          dom.className = 'embed';
          const view = mount(EmbedView, { target: dom, props: { id: node.attrs.note } });
          return {
            dom,
            selectNode: () => dom.classList.add('selected'),
            deselectNode: () => dom.classList.remove('selected'),
            stopEvent: (event) => event.type !== 'dragstart' && event.type !== 'mousedown',
            ignoreMutation: () => true,
            destroy: () => void unmount(view),
          };
        },
      }),
      Comment,
      Ruby,
      Typing.configure({ quotes: () => settings.all.quotes, dashes: () => settings.all.dashes }),
      FocusLine.configure({ typewriter: () => settings.all.typewriter || workspace.focus }),
      Find,
      Insert.configure({ note: id, inBook: () => inBook, footnote: addFootnote }),
      MentionNote.configure({ note: id }),
      Paste,
    ];
  }

  /**
   * The editor is made once. What changes later, such as a property of the note,
   * reaches it through the effects below. Made anew, it would begin with the text
   * as it was last saved: without the caret, and without the words just written.
   */
  const start = (element: HTMLElement) => untrack(() => make(element));

  function make(element: HTMLElement) {
    const made = new Editor({
      element: { mount: element },
      extensions: extensions(),
      editable: !readonly,
      injectCSS: false,
      content: content.type ? (content as object) : { type: 'doc', content: [{ type: 'paragraph' }] },
      editorProps: {
        attributes: { class: 'ProseMirror manuscript', role: 'textbox', 'aria-multiline': 'true', 'aria-label': 'Text' },
        handleKeyDown: (view, event) => {
          // Tab would leave the page. In prose it does nothing instead.
          if (event.key !== 'Tab' || event.ctrlKey || event.altKey) return false;
          const at = view.state.selection.$from;
          return at.depth === 1 && !at.parent.type.spec.code;
        },
        handleClickOn: (_view, _pos, node, at, event) => {
          if (node.type.name === 'footnote' && !readonly) {
            margin = { kind: 'footnote', pos: at };
            return true;
          }
          const link = (event.target as HTMLElement).closest?.('a');
          const href = link?.getAttribute('href');
          if (!href || !(event.ctrlKey || event.metaKey || readonly)) return false;
          follow(href, event.shiftKey);
          return true;
        },
        handleClick: (view, pos, event) => {
          const id = (event.target as HTMLElement).closest?.<HTMLElement>('.comment')?.dataset.comment;
          margin = id !== undefined && view.state.selection.empty ? { kind: 'comment', pos, id } : null;
          return false;
        },
      },
      onUpdate: ({ editor, transaction }) => {
        if (!transaction.getMeta('outside')) onedit(() => editor.getJSON() as DocNode);
      },
      onTransaction: ({ transaction }) => {
        // The first transactions run while the editor is being mounted.
        untrack(() => turn++);
        if (transaction.docChanged || transaction.selectionSet) count();
      },
    });
    if (content.type && !understands(made, content)) {
      unknown = true;
      made.destroy();
      return;
    }
    shown = version;
    editor = made;
    count();
    jump(made);
    return () => {
      clearTimeout(countTimer);
      editor = undefined;
      made.destroy();
    };
  }

  function count() {
    clearTimeout(countTimer);
    countTimer = setTimeout(() => {
      if (!editor || editor.isDestroyed) return;
      const { doc, selection } = editor.state;
      const text = (from: number, to: number) => doc.textBetween(from, to, '\n', (node) => String(node.attrs.text ?? ' '));
      const selected = selection.empty ? 0 : countWords(text(selection.from, selection.to)).words;
      oncount?.({ ...countWords(text(0, doc.content.size)), selected });
    }, 200);
  }

  /** Goes to the place a search result or a comment pointed at. */
  function jump(to: Editor) {
    const target = workspace.jump;
    if (target?.id !== id) return;
    workspace.jump = null;
    finding = { text: target.text };
    requestAnimationFrame(() => !to.isDestroyed && search(to.view, { text: target.text, case: false, word: false }));
  }

  $effect(() => {
    if (workspace.jump?.id === id && editor) jump(editor);
  });

  // Another device or pane wrote.
  $effect(() => {
    if (!editor || version === shown) return;
    shown = version;
    if (content.type && !understands(editor, content)) unknown = true;
    else showContent(editor, content.type ? content : { type: 'doc', content: [{ type: 'paragraph' }] });
  });

  $effect(() => editor?.setEditable(!readonly, false));

  $effect(() => {
    if (!editor) return;
    const dom = editor.view.dom;
    dom.spellcheck = settings.all.spelling;
    if (language) dom.lang = language;
    dom.dataset.paragraphs = look.paragraphs;
    dom.dataset.divider = inBook ? 'scene' : 'line';
    dom.dataset.justify = String(look.justify);
    dom.classList.toggle('dim', settings.all.dim);
    dom.classList.toggle('typewriter', settings.all.typewriter || workspace.focus);
  });

  function follow(href: string, beside = false) {
    if (href.startsWith('note:')) workspace.open(href.slice(5), { where: beside ? 'beside' : 'here' });
    else void openOutside(href);
  }

  function addFootnote(to: Editor) {
    to.commands.insertContent({ type: 'footnote', attrs: { text: '' } });
    margin = { kind: 'footnote', pos: to.state.selection.from - 1 };
  }

  function addComment() {
    if (!editor || !inText) return;
    const { from, to } = editor.state.selection;
    // The selection may begin at the very end of the paragraph before.
    let pos = to;
    editor.state.doc.nodesBetween(from, to, (node, at) => {
      if (node.isText) pos = Math.min(pos, Math.max(from, at));
    });
    const id = crypto.randomUUID().slice(0, 8);
    // The caret goes behind the words. Still selected, they would give way to what is typed next.
    editor.chain().setComment({ id, text: '', at: Date.now() }).setTextSelection(to).run();
    margin = { kind: 'comment', pos, id };
  }

  function onkeydown(event: KeyboardEvent) {
    if (!editor) return;
    const mod = event.ctrlKey || event.metaKey;
    if (mod && !event.altKey && event.key.toLowerCase() === 'f' && !event.shiftKey) {
      const { from, to } = editor.state.selection;
      const picked = to - from < 80 ? editor.state.doc.textBetween(from, to) : '';
      finding = { text: picked || finding?.text || '' };
    } else if (mod && event.altKey && event.code === 'KeyM') {
      addComment();
    } else if (event.key === 'Escape' && finding) {
      closeFind();
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  function closeFind() {
    finding = null;
    if (!editor) return;
    search(editor.view, null);
    editor.commands.focus();
  }

  /** A press below the text puts the caret at its end. */
  function onpointerdown(event: PointerEvent) {
    if (!editor || readonly || event.target !== event.currentTarget) return;
    event.preventDefault();
    editor.commands.focus('end');
  }

  const root = $derived(editor && !editor.isDestroyed ? editor.view.dom : null);

  const selection = $derived.by(() => {
    void turn;
    return editor?.state.selection;
  });
  const inFigure = $derived(
    selection instanceof NodeSelection
      ? selection.node.type.name === 'figure'
      : selection?.$from.parent.type.name === 'figure',
  );
  const inText = $derived(selection instanceof TextSelection && !selection.empty);
</script>

{#if unknown}
  <p class="unknown">
    This note holds something this version of HuangNotes doesn't know. It is left as it is so that nothing gets lost. Update
    HuangNotes to open it.
  </p>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="editor" {onkeydown} {onpointerdown}>
    <div {@attach start}></div>
    {#if editor && !readonly}
      {#if finding}<FindBar {editor} {turn} text={finding.text} onclose={closeFind} />{/if}
      {#if inFigure}<FigureBar {editor} {turn} />{/if}
      {#if editor.isActive('table')}<TableBar {editor} {turn} />{/if}
      {#if inText && !inFigure && !finding}<FormatBar {editor} {turn} oncomment={addComment} />{/if}
      <!-- Another comment or footnote gets a window of its own. -->
      {#key margin}
        {const at = untrack(() => margin)}
        {#if at}<MarginNote {editor} {turn} {...at} onclose={() => (margin = null)} />{/if}
      {/key}
      <SuggestList />
    {/if}
    <NotePeek {root} onfollow={follow} />
  </div>
{/if}

<style>
  .editor {
    position: relative;
    flex: 1;
  }
  .unknown {
    max-width: 56ch;
    margin: 40px auto;
    padding: 0 24px;
    color: var(--ink-2);
  }
</style>
