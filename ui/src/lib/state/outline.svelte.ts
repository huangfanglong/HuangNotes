/** Outlines of books that are on screen, read again when the book changes. */
import { call } from '../api';
import type { OutlineRow } from '../types';
import { library } from './library.svelte';

class Outline {
  rows = $state.raw<OutlineRow[]>([]);
  loaded = $state(false);
  uses = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor(readonly id: string) {}

  /** The manuscript: text, in reading order. */
  manuscript = $derived(this.rows.filter((row) => !row.outside && row.kind === 'text'));
  words = $derived(this.manuscript.reduce((sum, row) => sum + row.words, 0));

  async load(): Promise<void> {
    this.rows = await call<OutlineRow[]>('book.outline', { id: this.id }).catch(() => []);
    this.loaded = true;
  }

  loadSoon(): void {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.load(), 250);
  }
}

class Outlines {
  #all = new Map<string, Outline>();

  constructor() {
    library.onChange((changes) => {
      for (const outline of this.#all.values()) {
        const inside = (id: string) => id === outline.id || outline.rows.some((row) => row.id === id);
        const touched = [...changes.notes, ...Object.keys(changes.content), ...changes.parents];
        if (changes.everything || touched.some(inside)) outline.loadSoon();
      }
    });
  }

  use(id: string): Outline {
    let outline = this.#all.get(id);
    if (!outline) {
      outline = new Outline(id);
      this.#all.set(id, outline);
      void outline.load();
    }
    outline.uses++;
    return outline;
  }

  release(outline: Outline): void {
    if (--outline.uses === 0) this.#all.delete(outline.id);
  }
}

export const outlines = new Outlines();
export type { Outline };
