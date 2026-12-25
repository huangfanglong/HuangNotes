/** What is on screen: tabs with one page or two side by side, and the way back. */
import type { Editor } from '@tiptap/core';
import { call } from '../api';
import { noteIcon } from '../icons';
import type { Changes, Kind, Note, Revision, Row } from '../types';
import { library } from './library.svelte';

export type View =
  | { name: 'note'; id: string }
  | { name: 'read'; id: string }
  | { name: 'graph'; id: string }
  | { name: 'find'; id: string }
  | { name: 'trash' }
  | { name: 'settings'; section?: string }
  | { name: 'recent' };

/** What a view is called and its icon. A note has its own. */
export const VIEWS: Record<Exclude<View['name'], 'note'>, { title: string; icon: string }> = {
  read: { title: 'Read', icon: 'book-open-text' },
  graph: { title: 'Connections', icon: 'graph' },
  find: { title: 'Find and replace', icon: 'arrows-clockwise' },
  trash: { title: 'Trash', icon: 'trash' },
  settings: { title: 'Settings', icon: 'gear-six' },
  recent: { title: 'Recent notes', icon: 'clock' },
};

/** Where a note opens: on this page, on a second one beside it, or in a tab in front or behind. */
export type Where = 'here' | 'beside' | 'tab' | 'behind';

/** What the keys held during a click ask for, the same as in a browser. */
export function where(event: MouseEvent): Where {
  if (!event.ctrlKey && !event.metaKey && event.button !== 1) return 'here';
  return event.shiftKey ? 'tab' : 'behind';
}

let next = 1;

export class Pane {
  readonly number = next++;
  view = $state.raw<View>({ name: 'recent' });
  /** Title and icon of the note, for the tab. */
  title = $state('');
  icon = $state<string | null>(null);
  /** Line of the tree that stands for the note. A note with two places has two. */
  key = $state<string | null>(null);
  /** The text editor, while a text is open here. */
  editor = $state.raw<Editor | undefined>(undefined);
  /** Words in the selection. */
  selected = $state(0);
  /** An earlier version shown in place of the note. */
  version = $state.raw<Revision | null>(null);
  back = $state.raw<View[]>([]);
  forward = $state.raw<View[]>([]);

  go(view: View, key: string | null = null): void {
    if (same(view, this.view)) {
      if (key) this.key = key;
      return;
    }
    if (this.view.name !== 'recent') this.back = [...this.back.slice(-60), this.view];
    this.forward = [];
    this.#take(view, key);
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
    this.#take(next, null);
  }

  /** Forgets a note that is in the trash now. */
  leave(id: string, instead: View): void {
    const gone = (view: View) => 'id' in view && view.id === id;
    this.back = this.back.filter((view) => !gone(view));
    this.forward = this.forward.filter((view) => !gone(view));
    if (!gone(this.view)) return;
    this.#take(this.back.at(-1) ?? instead, null);
    this.back = this.back.slice(0, -1);
  }

  #take(view: View, key: string | null): void {
    this.version = null;
    this.key = key;
    this.view = view;
  }

  /** What the tab says while the page itself isn't built yet. */
  label(note: Note): void {
    this.title = note.locked ? 'Protected note' : note.title;
    this.icon = noteIcon({ kind: note.kind, icon: note.meta.icon });
  }
}

export class Tab {
  readonly number = next++;
  panes = $state<Pane[]>([]);
  active = $state(0);
  /** Pages are built when their tab is first looked at. From then on they stay as they are. */
  seen = $state(false);

  constructor(view?: View) {
    const pane = new Pane();
    if (view) pane.view = view;
    this.panes.push(pane);
  }

  get pane(): Pane {
    return this.panes[this.active] ?? this.panes[0]!;
  }

  /** The note this tab is about. */
  get noteId(): string | null {
    const { view } = this.pane;
    return 'id' in view ? view.id : null;
  }
}

function same(a: View, b: View): boolean {
  return a.name === b.name && ('id' in a ? a.id : '') === ('id' in b ? b.id : '');
}

class Workspace {
  tabs = $state<Tab[]>([new Tab()]);
  #tab = $state.raw<Tab>(this.tabs[0]!);
  /** Only the page is on screen. */
  focus = $state(false);
  switcher = $state(false);
  /** The book around the note in the active pane. */
  book = $state.raw<{ id: string } | null>(null);
  /** The note whose title should be ready for typing once it opens. */
  nameNext: string | null = null;
  /** Rises whenever a note is asked for, even if it is there already. */
  asked = $state(0);
  /** A place in the text to go to once the note opens. */
  jump = $state.raw<{ id: string; text: string; hit?: number } | null>(null);
  /** The tab that was opened behind this one last. The next one goes after it. */
  #behind: Tab | null = null;
  #closed = $state.raw<View[]>([]);

  constructor() {
    this.#tab.seen = true;
    library.onChange((changes) => this.#rename(changes));
  }

  get tab(): Tab {
    return this.#tab;
  }

  get panes(): Pane[] {
    return this.#tab.panes;
  }

  get active(): number {
    return this.#tab.active;
  }

  set active(index: number) {
    this.#tab.active = index;
  }

  get pane(): Pane {
    return this.#tab.pane;
  }

  get noteId(): string | null {
    return this.#tab.noteId;
  }

  /** Line of the tree that stands for the note in the active pane. */
  get selected(): string | null {
    return this.pane.key;
  }

  get reopens(): boolean {
    return this.#closed.length > 0;
  }

  open(id: string, options: { where?: Where; key?: string; jump?: string; hit?: number } = {}): void {
    if (options.where !== 'behind') this.jump = options.jump ? { id, text: options.jump, hit: options.hit } : null;
    this.asked++;
    this.show({ name: 'note', id }, options.where, options.key);
  }

  show(view: View, where: Where = 'here', key?: string): void {
    if (where === 'tab' || where === 'behind') {
      const tab = new Tab(view);
      tab.pane.key = key ?? null;
      this.tabs.splice(this.tabs.indexOf(this.#behind ?? this.#tab) + 1, 0, tab);
      if (where === 'tab') this.go(tab);
      else {
        this.#behind = tab;
        void this.#label(tab.pane);
      }
      return;
    }
    if (where === 'beside') {
      if (this.panes.length === 1) this.panes.push(new Pane());
      this.active = this.panes.length - 1;
    }
    this.pane.go(view, key);
  }

  /** Shows what isn't a note in a tab of its own, so that the note stays as it is. */
  visit(view: View): void {
    const there = this.tabs.find((tab) => tab.panes.length === 1 && tab.pane.view.name === view.name);
    if (there) {
      there.pane.view = view;
      this.go(there);
    } else {
      this.show(view, this.pane.view.name === 'recent' ? 'here' : 'tab');
    }
  }

  /** Closes one of two pages side by side. */
  close(index: number): void {
    if (this.panes.length === 1) return;
    this.panes.splice(index, 1);
    this.active = 0;
  }

  /** Brings a tab to the front. */
  go(tab: Tab): void {
    tab.seen = true;
    this.#behind = null;
    this.#tab = tab;
  }

  /** An empty tab at the end. */
  add(): void {
    const tab = new Tab();
    this.tabs.push(tab);
    this.go(tab);
  }

  /** Closes a tab. The last one stays, empty. */
  shut(tab: Tab = this.#tab): void {
    const at = this.tabs.indexOf(tab);
    if (at < 0) return;
    const { view } = tab.pane;
    if (view.name !== 'recent') this.#closed = [...this.#closed.slice(-30), view];
    if (this.#behind === tab) this.#behind = null;
    this.tabs.splice(at, 1);
    if (!this.tabs.length) this.tabs.push(new Tab());
    if (tab === this.#tab) this.go(this.tabs[Math.min(at, this.tabs.length - 1)]!);
  }

  reopen(): void {
    const view = this.#closed.at(-1);
    if (!view) return;
    this.#closed = this.#closed.slice(0, -1);
    this.show(view, 'tab');
  }

  /** The tab `by` places further, and round again at the end. */
  cycle(by: number): void {
    const count = this.tabs.length;
    this.go(this.tabs[(this.tabs.indexOf(this.#tab) + by + count) % count]!);
  }

  move(tab: Tab, to: number): void {
    this.tabs.splice(this.tabs.indexOf(tab), 1);
    this.tabs.splice(to, 0, tab);
  }

  /** Opens the tabs of last time. Notes that are gone since are left out. */
  async restore(ids: string[], front: number): Promise<void> {
    const notes = await Promise.all(ids.map((id) => call<Note>('note.get', { id }).catch(() => null)));
    const tabs = notes.map((note) => {
      if (!note || note.trashed) return null;
      const tab = new Tab({ name: 'note', id: note.id });
      tab.pane.label(note);
      return tab;
    });
    const there = tabs.filter((tab) => tab !== null);
    if (!there.length) return;
    this.tabs = there;
    this.go(tabs[front] ?? there[0]!);
  }

  async #label(pane: Pane): Promise<void> {
    const { view } = pane;
    if (!('id' in view)) return;
    const note = await call<Note>('note.get', { id: view.id }).catch(() => null);
    if (note) pane.label(note);
  }

  /** Pages that were built follow their notes by themselves. */
  #rename(changes: Changes): void {
    for (const tab of this.tabs) {
      if (!tab.seen && (changes.everything || changes.notes.includes(tab.noteId ?? ''))) void this.#label(tab.pane);
    }
  }

  /** Called when the note in the active pane is known. */
  async locate(note: Note): Promise<void> {
    const { pane } = this;
    const { view } = pane;
    if (!('id' in view) || view.id !== note.id) return;
    const path = note.places[0] ?? [];
    this.book = [...path, note].find((c) => c.kind === 'book') ?? null;
    if (library.shelf !== 'root' && note.id !== library.shelf && !path.some((c) => c.id === library.shelf)) {
      await library.narrow('root');
    }
    if (note.id !== library.shelf && pane.key?.endsWith(`/${note.id}`)) return;
    const key = note.id === library.shelf ? note.id : await library.reveal([...path.map((c) => c.id), note.id], library.shelf);
    // Another note may have been opened meanwhile.
    if (pane.view === view) pane.key = key;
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
      // In a tab behind nobody would see where the note went.
      for (const tab of this.tabs.filter((tab) => tab !== this.#tab && tab.noteId === row.id)) this.shut(tab);
      const parent: View = row.parent === 'root' ? { name: 'recent' } : { name: 'note', id: row.parent };
      for (const tab of this.tabs) for (const pane of tab.panes) pane.leave(row.id, parent);
    }
    return removed;
  }
}

export const workspace = new Workspace();
