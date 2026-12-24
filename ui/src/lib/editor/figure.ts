/** A picture, video or sound with its caption. */
import { Node, mergeAttributes } from '@tiptap/core';
import type { Node as ProseNode } from '@tiptap/pm/model';
import type { EditorView, NodeView } from '@tiptap/pm/view';
import { call, mediaUrl } from '../api';
import type { FileInfo } from '../types';

export type FigureSize = 'small' | 'column' | 'wide' | 'full';
export type Media = 'image' | 'video' | 'audio';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    figure: {
      insertFigures: (files: FileInfo[], at?: number) => ReturnType;
    };
  }
}

export function mediaOf(mime: string): Media | null {
  const kind = mime.split('/')[0];
  return kind === 'image' || kind === 'video' || kind === 'audio' ? kind : null;
}

export function figureFrom(file: FileInfo) {
  const media = mediaOf(file.mime);
  if (!media) return null;
  return {
    type: 'figure',
    attrs: { file: file.hash, media, width: file.width, height: file.height, alt: '' },
  };
}

/** The widest copy the page can show sharply. */
const WIDEST = 1920;

export const Figure = Node.create({
  name: 'figure',
  group: 'block',
  content: 'inline*',
  marks: 'bold italic underline link subscript superscript ruby',
  draggable: true,
  isolating: true,

  addAttributes() {
    const text = (name: string, fallback: string) => ({
      default: fallback,
      parseHTML: (element: HTMLElement) => element.getAttribute(`data-${name}`) ?? fallback,
      renderHTML: (attrs: Record<string, unknown>) => ({ [`data-${name}`]: attrs[name] }),
    });
    const flag = (name: string) => ({
      default: false,
      parseHTML: (element: HTMLElement) => element.hasAttribute(`data-${name}`),
      renderHTML: (attrs: Record<string, unknown>) => (attrs[name] ? { [`data-${name}`]: '' } : {}),
    });
    const size = (name: string) => ({
      default: null,
      parseHTML: (element: HTMLElement) => Number(element.getAttribute(`data-${name}`)) || null,
      renderHTML: (attrs: Record<string, unknown>) => (attrs[name] ? { [`data-${name}`]: attrs[name] } : {}),
    });
    return {
      file: text('file', ''),
      media: text('media', 'image'),
      alt: text('alt', ''),
      size: text('size', 'column'),
      float: text('float', 'none'),
      width: size('width'),
      height: size('height'),
      loop: flag('loop'),
      autoplay: flag('autoplay'),
      muted: flag('muted'),
    };
  },

  parseHTML() {
    return [
      { tag: 'figure[data-file]', contentElement: 'figcaption' },
      // From other pages. paste.ts fetches the file and fills in its hash.
      { tag: 'img[src]', getAttrs: (img) => fromElsewhere(img, 'image') },
      { tag: 'video[src]', getAttrs: (video) => fromElsewhere(video, 'video') },
    ];
  },

  renderHTML({ node, HTMLAttributes }) {
    const { file, media, alt } = node.attrs;
    const src = mediaUrl(file);
    const inner = media === 'image' ? ['img', { src, alt }] : [media, { src, controls: '' }];
    return ['figure', mergeAttributes(HTMLAttributes), inner, ['figcaption', 0]];
  },

  addCommands() {
    return {
      insertFigures:
        (files, at) =>
        ({ chain, state }) => {
          const figures = files.map(figureFrom).filter((f) => f !== null);
          if (!figures.length) return false;
          // Room to go on writing below.
          const content = [...figures, { type: 'paragraph' }];
          return at === undefined
            ? chain().insertContent(content).run()
            : chain().insertContentAt(Math.min(at, state.doc.content.size), content).run();
        },
    };
  },

  addKeyboardShortcuts() {
    return {
      // Enter in a caption goes on below the picture.
      Enter: ({ editor }) => {
        const { $from } = editor.state.selection;
        if ($from.parent.type.name !== 'figure') return false;
        const after = $from.after();
        return editor.chain().insertContentAt(after, { type: 'paragraph' }).setTextSelection(after + 1).run();
      },
    };
  },

  addNodeView() {
    return ({ node, view, getPos }) => new FigureView(node, view, getPos as () => number | undefined);
  },
});

function fromElsewhere(element: HTMLElement, media: Media) {
  const src = element.getAttribute('src') ?? '';
  const tiny = Number(element.getAttribute('width') ?? 99) < 3;
  if (tiny || !/^(https?:|data:image\/)/.test(src)) return false;
  return { file: `fetch:${src}`, media, alt: element.getAttribute('alt') ?? '' };
}

class FigureView implements NodeView {
  dom = document.createElement('figure');
  contentDOM = document.createElement('figcaption');
  #frame = document.createElement('div');
  #shown = '';

  constructor(
    private node: ProseNode,
    private view: EditorView,
    private getPos: () => number | undefined,
  ) {
    this.#frame.className = 'media';
    this.#frame.contentEditable = 'false';
    this.dom.append(this.#frame, this.contentDOM);
    this.#draw();
  }

  update(node: ProseNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.#draw();
    return true;
  }

  #draw(): void {
    const { file, media, alt, size, float, width, height, loop, autoplay, muted } = this.node.attrs;
    this.dom.dataset.size = size;
    this.dom.dataset.float = float;
    this.dom.dataset.media = media;
    this.contentDOM.dataset.empty = this.node.childCount ? '' : 'Caption';
    const key = `${file} ${media}`;
    if (key !== this.#shown) {
      this.#shown = key;
      this.#frame.replaceChildren(this.#element(file, media));
    }
    const element = this.#frame.firstElementChild;
    if (element instanceof HTMLImageElement) {
      element.alt = alt;
      if (width) element.width = width;
      if (height) element.height = height;
    } else if (element instanceof HTMLMediaElement) {
      Object.assign(element, { loop, autoplay, muted: muted || autoplay });
      element.title = alt;
      if (element instanceof HTMLVideoElement && width && height) element.style.aspectRatio = `${width} / ${height}`;
    }
  }

  #element(file: string, media: Media): HTMLElement {
    if (file.startsWith('fetch:')) return this.#message('Fetching the picture…');
    const failed = async () => {
      const info = await call<FileInfo | null>('file.info', { hash: file }).catch(() => null);
      const why = info?.here ? "This file can't be shown. It may be damaged or of an unknown kind." : "This file isn't on this device yet.";
      this.#frame.replaceChildren(this.#message(why));
    };
    if (media === 'image') {
      const img = new Image();
      img.loading = 'lazy';
      img.decoding = 'async';
      img.draggable = false;
      img.onerror = failed;
      img.src = mediaUrl(file, WIDEST);
      return img;
    }
    const player = document.createElement(media);
    player.controls = true;
    player.preload = 'metadata';
    player.onerror = failed;
    if (player instanceof HTMLVideoElement) {
      player.playsInline = true;
      // The size isn't known when a video is added. Keep it once it is.
      player.onloadedmetadata = () => this.#keepSize(player.videoWidth, player.videoHeight);
    }
    player.src = mediaUrl(file);
    return player;
  }

  #keepSize(width: number, height: number): void {
    const pos = this.getPos();
    if (pos === undefined || !width || this.node.attrs.width || !this.view.editable) return;
    this.view.dispatch(
      this.view.state.tr.setNodeMarkup(pos, undefined, { ...this.node.attrs, width, height }).setMeta('addToHistory', false),
    );
  }

  #message(text: string): HTMLElement {
    const box = document.createElement('div');
    box.className = 'missing';
    box.textContent = text;
    if (!text.startsWith('Fetching')) {
      const again = document.createElement('button');
      again.type = 'button';
      again.textContent = 'Try again';
      again.onclick = () => {
        this.#shown = '';
        this.#draw();
      };
      box.append(again);
    }
    return box;
  }

  selectNode(): void {
    this.dom.classList.add('selected');
  }

  deselectNode(): void {
    this.dom.classList.remove('selected');
  }

  /** Controls of a player belong to the player. */
  stopEvent(event: Event): boolean {
    const target = event.target as HTMLElement;
    return target instanceof HTMLMediaElement || target instanceof HTMLButtonElement;
  }

  ignoreMutation(mutation: MutationRecord | { type: 'selection'; target: globalThis.Node }): boolean {
    return !this.contentDOM.contains(mutation.target);
  }
}
