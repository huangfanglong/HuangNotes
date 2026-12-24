/** What is on screen: one page or two side by side, and the way back. */
import type { Editor } from '@tiptap/core';
import { call } from '../api';
import type { Crumb, Kind, Note, Revision, Row } from '../types';
import { library } from './library.svelte';
import { settings } from './settings.svelte';

export type View =
  | { name: 'note'; id: string }
  | { name: 'read'; id: string }
  | { name: 'graph'; id: string }
  | { name: 'find'; id: string }
  | { name: 'trash' }
  | { name: 'settings'; section?: string }
  | { name: 'start' };

export class Pane {
  view = $state.raw<View>({ name: 'start' });
  /** The text editor, while a text is open here. */
  editor = $state.raw<Editor | undefined>(undefined);
  /** Words in the selection. */
  selected = $state(0);
  /** An earlier version shown in place of the note. */
  version = $state.raw<Revision | null>(null);
  back = $state.raw<View[]>([]);
  forward = $state.raw<View[]>([]);

  constructor(readonly number: number) {}

  go(view: View): void {
    if (same(view, this.view)) return;
    if (this.view.name !== 'start') this.back = [...this.back.slice(-60), this.view];
    this.forward = [];
    this.version = null;
    this.view = view;
  }

  step(direction: 'back' | 'forward'): void {
    const from = direction === 'back' ? this.back : this.forward;
    const next = from.at(-1);
    if (!next) return;
    if (direction === 'back') {
      this.back = from.slice(0, -1);
      this.forward = [...this.forward, this.view];
    } else {
      this.forward = from.slice(0, -1);
      this.back = [...this.back, this.view];
    }
    this.version = null;
    this.view = next;
  }
}

function same(a: View, b: View): boolean {
  return a.name === b.name && ('id' in a ? a.id : '') === ('id' in b ? b.id : '');
}

class Workspace {
  panes = $state<Pane[]>([new Pane(1)]);
  active = $state(0);
  /** Only the page is on screen. */
  focus = $state(false);
  switcher = $state(false);
  /** The book around the note in the active pane. */
  book = $state.raw<Crumb | null>(null);
  /** Line of the tree that stands for the note in the active pane. */
  selected = $state<string | null>(null);
  /** The note whose title should be ready for typing once it opens. */
  nameNext: string | null = null;
  /** A place in the text to go to once the note opens. */
  jump = $state.raw<{ id: string; text: string; hit?: number } | null>(null);
  #next = 2;

  get pane(): Pane {
    return this.panes[this.active] ?? this.panes[0]!;
  }

  get noteId(): string | null {
    const view = this.pane.view;
    return 'id' in view ? view.id : null;
  }

  open(id: string, options: { beside?: boolean; key?: string; jump?: string; hit?: number } = {}): void {
    this.selected = options.key ?? null;
    this.jump = options.jump ? { id, text: options.jump, hit: options.hit } : null;
    this.show({ name: 'note', id }, options.beside);
    settings.set('lastNote', id);
  }

  show(view: View, beside = false): void {
    if (beside) {
      if (this.panes.length === 1) this.panes.push(new Pane(this.#next++));
      this.active = this.panes.length - 1;
    }
    this.pane.go(view);
  }

  close(index: number): void {
    if (this.panes.length === 1) return;
    this.panes.splice(index, 1);
    this.active = 0;
  }

  /** Called when the note in the active pane is known. */
  async locate(note: Note): Promise<void> {
    if (note.id !== this.noteId) return;
    const path = note.places[0] ?? [];
    const own: Crumb = { id: note.id, title: note.title, kind: note.kind, color: note.meta.color ?? null, outside: false };
    this.book = [...path, own].find((c) => c.kind === 'book') ?? null;
    const top = settings.all.shelf;
    const inShelf = top === 'root' || path.some((c) => c.id === top);
    if (!inShelf && note.id !== top) settings.set('shelf', 'root');
    if (note.id === settings.all.shelf) {
      this.selected = note.id;
      return;
    }
    const known = this.selected?.endsWith(`/${note.id}`) || this.selected === note.id;
    if (!known) this.selected = await library.reveal([...path.map((c) => c.id), note.id], settings.all.shelf);
  }

  /** Makes a note next to or inside another and opens it for naming. */
  async create(parent: string, kind: Kind = 'text', after?: string): Promise<string> {
    const names: Record<Kind, string> = {
      root: '',
      text: '',
      book: 'Untitled book',
      sheet: 'Untitled sheet',
      mindmap: 'Untitled mind map',
      sketch: 'Untitled sketch',
      map: 'Untitled map',
    };
    const id = await library.create(parent, kind, names[kind], { place: after ? { after } : await library.endOf(parent) });
    this.nameNext = id;
    this.open(id);
    return id;
  }

  /** What was removed can come back with `undo`. */
  async remove(row: Pick<Row, 'id' | 'parent'>): Promise<{ trashed: boolean; inside: number }> {
    const removed = await call<{ trashed: boolean; inside: number }>('note.remove', { id: row.id, parent: row.parent });
    if (removed.trashed) {
      for (const pane of this.panes) {
        const gone = (v: View) => 'id' in v && v.id === row.id;
        pane.back = pane.back.filter((v) => !gone(v));
        pane.forward = pane.forward.filter((v) => !gone(v));
        if (gone(pane.view)) {
          const parent = row.parent !== 'root' ? ({ name: 'note', id: row.parent } as const) : undefined;
          pane.view = pane.back.at(-1) ?? parent ?? { name: 'start' };
          pane.back = pane.back.slice(0, -1);
        }
      }
      this.selected = null;
    }
    return removed;
  }
}

export const workspace = new Workspace();
