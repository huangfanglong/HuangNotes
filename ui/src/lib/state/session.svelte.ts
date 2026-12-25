/**
 * An open note. Every view of it shares one session, which saves what was
 * written and takes in what other devices wrote.
 */
import { CallError, call, reason, today } from '../api';
import { readLook, type Look, type OwnLook } from '../look';
import type { Changes, DocNode, Meta, Note, Saved } from '../types';
import { library } from './library.svelte';
import { settings } from './settings.svelte';
import { toasts } from './toasts.svelte';

const QUIET = 700;
const LONGEST = 3000;
const RETRY = 5000;

export class NoteSession {
  note = $state.raw<Note | null>(null);
  title = $state('');
  meta = $state.raw<Meta>({});
  words = $state(0);
  chars = $state(0);
  /** Rises when the content was replaced from outside the editor. */
  version = $state(0);
  dirty = $state(false);
  /** Why the last save failed. It is tried again. */
  failed = $state<string | null>(null);
  missing = $state(false);
  /** Text settings that are being tried out and not chosen yet. */
  trying = $state.raw<Partial<Look> | null>(null);
  uses = 0;

  content: DocNode = {};
  #hash: string | null = null;
  #read: (() => DocNode) | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #since = 0;
  #saving: Promise<void> | null = null;
  #titleTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(readonly id: string) {}

  /** A chapter or scene: text in a book that isn't kept beside the manuscript. */
  get chapter(): boolean {
    if (this.note?.kind !== 'text' || this.meta.include === false) return false;
    return this.note.places.some((path) => path.some((c) => c.kind === 'book') && !path.some((c) => c.outside));
  }

  /** The note's own text settings. */
  get own(): OwnLook {
    return readLook(this.meta.look);
  }

  /** The note above that decides how this one is set, where it doesn't itself. */
  get model(): { id: string; title: string } | null {
    return this.note?.places[0]?.findLast((c) => c.look) ?? null;
  }

  /** How the text is set now. The nearest note with a say wins. */
  get look(): Look {
    const above = (this.note?.places[0] ?? []).map((c) => readLook(c.look));
    const usual = settings.look(this.chapter || this.note?.kind === 'book');
    return Object.assign(usual, ...above, this.own, this.trying);
  }

  /** Changes text settings of the note. One without a value is as usual again. */
  async setLook(changes: { [K in keyof OwnLook]: OwnLook[K] | undefined }): Promise<void> {
    const next = Object.entries({ ...this.own, ...changes }).filter(([, value]) => value !== undefined);
    await this.set({ look: next.length ? Object.fromEntries(next) : null });
  }

  async load(): Promise<void> {
    try {
      this.#take(await call<Note>('note.get', { id: this.id }));
      await this.#recoverDraft();
    } catch (e) {
      if (e instanceof CallError && e.code === 'missing') this.missing = true;
      else throw e;
    }
  }

  #take(note: Note): void {
    this.note = note;
    this.missing = false;
    if (this.#titleTimer === undefined) this.title = note.title;
    this.meta = note.meta;
    if (!this.dirty && (note.hash !== this.#hash || note.locked)) {
      this.content = note.content ?? {};
      this.#hash = note.hash;
      this.words = note.words;
      this.chars = note.chars;
      this.version++;
    }
  }

  /** The editor changed. `read` is called when it is time to save. */
  edit(read: () => DocNode): void {
    this.#read = read;
    if (!this.dirty) {
      this.dirty = true;
      this.#since = Date.now();
    }
    this.#schedule(Math.min(QUIET, Math.max(0, this.#since + LONGEST - Date.now())));
  }

  #schedule(wait: number): void {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.flush(), wait);
  }

  /** Saves now. Resolves when everything written so far is stored. */
  async flush(): Promise<void> {
    clearTimeout(this.#timer);
    if (this.#titleTimer !== undefined) await this.#saveTitle();
    while (this.#saving) await this.#saving;
    if (!this.dirty || !this.#read) return;
    this.#saving = this.#save(this.#read);
    await this.#saving;
    this.#saving = null;
  }

  async #save(read: () => DocNode): Promise<void> {
    const content = read();
    this.content = content;
    this.dirty = false;
    try {
      const saved = await call<Saved>('note.save', { id: this.id, content, base: this.#hash, day: today() });
      this.#hash = saved.hash;
      this.failed = null;
      forgetDraft(this.id);
      if (!this.dirty) {
        this.words = saved.words;
        this.chars = saved.chars;
      }
      if (saved.merged && !this.dirty) {
        this.content = saved.merged;
        this.version++;
      } else if (saved.merged) {
        // More was typed meanwhile. The next save merges that on top.
        this.#hash = null;
      }
      if (saved.conflict) {
        toasts.show('Another device changed the same words. Its version is in the history.');
      }
    } catch (e) {
      this.dirty = true;
      this.failed = reason(e);
      // A draft is plain text in the browser's storage, which a protected note
      // must never become. It stays in this window only.
      if (!this.note?.protected) keepDraft(this.id, this.#hash, content);
      this.#schedule(RETRY);
    }
  }

  /** Writing that could not be saved before the window closed. */
  async #recoverDraft(): Promise<void> {
    const draft = readDraft(this.id);
    if (!draft) return;
    this.#hash = draft.base;
    this.dirty = true;
    this.#read = () => draft.content;
    this.content = draft.content;
    this.version++;
    await this.flush();
  }

  rename(title: string): void {
    this.title = title;
    clearTimeout(this.#titleTimer);
    this.#titleTimer = setTimeout(() => void this.#saveTitle(), 600);
  }

  async #saveTitle(): Promise<void> {
    clearTimeout(this.#titleTimer);
    this.#titleTimer = undefined;
    try {
      await call('note.rename', { id: this.id, title: this.title });
    } catch (e) {
      toasts.error(e);
    }
  }

  async set(changes: { [K in keyof Meta]: Meta[K] | null }): Promise<void> {
    const next: Meta = { ...this.meta };
    for (const [name, value] of Object.entries(changes)) {
      if (value === null) delete next[name];
      else next[name] = value;
    }
    this.meta = next;
    try {
      await library.setMeta(this.id, changes);
    } catch (e) {
      toasts.error(e);
    }
  }

  async follow(changes: Changes): Promise<void> {
    const hash = changes.content[this.id];
    if (!changes.everything && hash === undefined && !changes.notes.includes(this.id) && !this.#moved(changes)) return;
    // The answer to a save that is under way tells whether this is its echo.
    while (this.#saving) await this.#saving;
    if (hash !== undefined && hash === this.#hash && !changes.notes.includes(this.id)) return;
    if (this.dirty && hash !== undefined && hash !== this.#hash) return this.flush();
    await this.load().catch((e) => toasts.error(e));
  }

  #moved(changes: Changes): boolean {
    return this.note?.places.some((path) => path.some((c) => changes.notes.includes(c.id))) ?? false;
  }
}

const DRAFT = 'huangnotes draft ';

function keepDraft(id: string, base: string | null, content: DocNode): void {
  try {
    localStorage.setItem(DRAFT + id, JSON.stringify({ base, content }));
  } catch {
    // Full or not allowed. The text is still in this window.
  }
}

function readDraft(id: string): { base: string | null; content: DocNode } | null {
  const text = localStorage.getItem(DRAFT + id);
  return text ? JSON.parse(text) : null;
}

function forgetDraft(id: string): void {
  localStorage.removeItem(DRAFT + id);
}

class Sessions {
  #open = new Map<string, NoteSession>();

  /** Every call needs one call of `release`. */
  use(id: string): NoteSession {
    let session = this.#open.get(id);
    if (!session) {
      session = new NoteSession(id);
      this.#open.set(id, session);
      session.load().catch((e) => toasts.error(e));
    }
    session.uses++;
    return session;
  }

  async release(session: NoteSession): Promise<void> {
    session.uses--;
    await session.flush();
    if (session.uses === 0) this.#open.delete(session.id);
  }

  get(id: string): NoteSession | undefined {
    return this.#open.get(id);
  }

  async flushAll(): Promise<void> {
    await Promise.all([...this.#open.values()].map((s) => s.flush()));
  }

  get unsaved(): boolean {
    return [...this.#open.values()].some((s) => s.dirty);
  }

  start(): void {
    library.onChange((changes) => {
      for (const session of this.#open.values()) void session.follow(changes);
    });
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) void this.flushAll();
    });
    window.addEventListener('blur', () => void this.flushAll());
    window.addEventListener('beforeunload', (event) => {
      void this.flushAll();
      if (this.unsaved && [...this.#open.values()].some((s) => s.failed)) event.preventDefault();
    });
  }
}

export const sessions = new Sessions();
