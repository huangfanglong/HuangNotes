/** The tree as far as it has been unfolded, kept in step with the library. */
import { call } from '../api';
import type { Changes, Kind, Meta, Note, Place, Protection, Row, SyncStatus } from '../types';
import { settings } from './settings.svelte';

export interface TreeRow {
  /** The ids from the top down. A note with two places has two keys. */
  key: string;
  row: Row;
  depth: number;
  open: boolean;
}

class Library {
  /** Children by parent id, for every parent that was unfolded. */
  children = $state.raw<ReadonlyMap<string, Row[]>>(new Map());
  unfolded = $state.raw<ReadonlySet<string>>(new Set());
  /** The note the tree is narrowed to. */
  top = $state.raw<Note | null>(null);
  protection = $state<Protection>('unset');
  remotes = $state.raw<SyncStatus[]>([]);
  /** Rises with every change, for views that read more than the tree. */
  revision = $state(0);
  /** Notes that an import has brought in so far. */
  importing = $state(0);
  #listeners = new Set<(changes: Changes) => void>();
  #later: ReturnType<typeof setTimeout> | undefined;

  async start(): Promise<void> {
    const saved = settings.all.unfolded;
    this.unfolded = new Set(saved);
    await this.load([...new Set(['root', ...saved.map((key) => key.split('/').at(-1)!)])]);
    if (settings.all.shelf !== 'root') await this.narrow(settings.all.shelf).catch(() => this.narrow('root'));
    this.protection = await call<Protection>('protect.status');
    this.remotes = await call<SyncStatus[]>('sync.status');
  }

  async load(parents: string[]): Promise<void> {
    if (!parents.length) return;
    const loaded = await call<Record<string, Row[]>>('tree.open', { parents });
    const next = new Map(this.children);
    for (const [parent, rows] of Object.entries(loaded)) next.set(parent, rows);
    this.children = next;
  }

  /** The note whose children the tree begins with. */
  get shelf(): string {
    return this.top?.id ?? 'root';
  }

  /** Shows only what is inside a note, or everything again for `root`. */
  async narrow(id: string): Promise<void> {
    const note = id === 'root' ? null : await call<Note>('note.get', { id });
    const top = note?.trashed ? null : note;
    await this.load([top?.id ?? 'root']);
    this.top = top;
    settings.set('shelf', this.shelf);
  }

  /** The visible lines below `top`. */
  rows(top: string): TreeRow[] {
    const out: TreeRow[] = [];
    const walk = (parent: string, prefix: string, depth: number) => {
      for (const row of this.children.get(parent) ?? []) {
        const key = `${prefix}/${row.id}`;
        // A note can turn up inside itself only while a sync is settling.
        const open = row.hasChildren && this.unfolded.has(key) && !prefix.split('/').includes(row.id);
        out.push({ key, row, depth, open });
        if (open) walk(row.id, key, depth + 1);
      }
    };
    walk(top, top, 0);
    return out;
  }

  /** Whether the note on this line is inside a book. */
  inBook(key: string): boolean {
    const above = key.split('/').slice(0, -1).map((id) => this.find(id));
    const beyond = this.top ? [...(this.top.places[0] ?? []), this.top] : [];
    return [...beyond, ...above].some((note) => note?.kind === 'book');
  }

  async unfold(key: string, open: boolean): Promise<void> {
    const id = key.split('/').at(-1)!;
    if (open && !this.children.has(id)) await this.load([id]);
    const next = new Set(this.unfolded);
    if (open) next.add(key);
    else for (const k of next) if (k === key || k.startsWith(`${key}/`)) next.delete(k);
    this.unfolded = next;
    settings.set('unfolded', [...next]);
  }

  /** Unfolds the way to a note and returns its key under `top`. */
  async reveal(ids: string[], top: string): Promise<string> {
    const start = top === 'root' ? 0 : ids.indexOf(top) + 1;
    const inside = ids.slice(start);
    await this.load([top, ...inside.slice(0, -1)].filter((id) => !this.children.has(id)));
    const next = new Set(this.unfolded);
    let key = top;
    for (const [i, id] of inside.entries()) {
      key = `${key}/${id}`;
      if (i < inside.length - 1) next.add(key);
    }
    this.unfolded = next;
    settings.set('unfolded', [...next]);
    return key;
  }

  /** Any line of the tree that shows this note. */
  find(id: string): Row | undefined {
    for (const rows of this.children.values()) {
      const row = rows.find((r) => r.id === id);
      if (row) return row;
    }
    return undefined;
  }

  onChange(run: (changes: Changes) => void): () => void {
    this.#listeners.add(run);
    return () => this.#listeners.delete(run);
  }

  async apply(changes: Changes): Promise<void> {
    const stale = new Set<string>();
    if (changes.everything) for (const parent of this.children.keys()) stale.add(parent);
    for (const parent of changes.parents) if (this.children.has(parent)) stale.add(parent);
    // Lines show nothing that writing changes, so an autosave costs nothing here.
    const notes = new Set(changes.notes);
    if (notes.size) {
      for (const [parent, rows] of this.children) if (rows.some((row) => notes.has(row.id))) stale.add(parent);
      // A line shows whether its note has children, so its own parent is
      // stale too when that may have changed.
      for (const [parent, rows] of this.children) if (rows.some((row) => changes.parents.includes(row.id))) stale.add(parent);
    }
    for (const listener of this.#listeners) listener(changes);
    if (this.top && (changes.everything || notes.has(this.top.id))) await this.narrow(this.top.id).catch(() => this.narrow('root'));
    await this.load([...stale]);
    if (stale.size || notes.size || changes.settings.length) {
      this.revision++;
    } else {
      // Only text changed, perhaps every second. Lists beside it can wait.
      this.#later ??= setTimeout(() => {
        this.#later = undefined;
        this.revision++;
      }, 1500);
    }
  }

  /** The end of a note's list; in a book, the end of the manuscript. */
  async endOf(parent: string): Promise<Place> {
    if (!this.children.has(parent)) await this.load([parent]);
    const rows = this.children.get(parent) ?? [];
    const last = rows.findLast((row) => !row.outside);
    return last && last !== rows.at(-1) ? { after: last.id } : 'last';
  }

  create(parent: string, kind: Kind, title: string, options: { place?: Place; meta?: Meta; content?: object } = {}): Promise<string> {
    return call<string>('note.create', { note: { parent, kind, title, place: 'last', meta: {}, ...options } });
  }

  setMeta(id: string, changes: { [K in keyof Meta]: Meta[K] | null }): Promise<void> {
    return call('note.meta', { id, changes });
  }
}

export const library = new Library();
