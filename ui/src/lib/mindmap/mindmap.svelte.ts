/** What a writer does to a mind map. MindmapEditor draws it and passes on keys. */
import { Undo } from '../graph/board/undo.svelte';
import type { Way } from '../graph/board/ways';
import type { DocNode } from '../types';
import { change, find, insert, move, onSide, parentOf, readMindmap, remove, renewed, topic, trail, withField, withSides, writeMindmap, type Mark, type Slot, type Topic } from './model';

export class Mindmap {
  root = $state.raw<Topic>(topic());
  selected = $state('');
  /** The text while it is written into the selected topic. */
  draft = $state<string | null>(null);
  readonly undo = new Undo();
  /** As it was stored, for whatever else is in there. */
  #stored: DocNode = {};
  /** The topic that was just added. Left without text it goes away again. */
  #fresh = '';

  constructor(
    content: DocNode,
    readonly changed: () => void,
  ) {
    this.read(content);
  }

  /** Takes in content from the library and stays with the topic that was selected. */
  read(content: DocNode): void {
    const way = trail(this.root, this.selected).toReversed();
    this.#stored = content;
    this.root = readMindmap(content);
    // Undoing further would take back what another device wrote.
    this.undo.clear();
    this.#fresh = '';
    const still = way.find((one) => find(this.root, one.id));
    if (this.draft !== null) this.draft = still && still === way[0] ? find(this.root, still.id)!.text : null;
    this.selected = still?.id ?? this.root.id;
  }

  /** The content to store, with the text that is still being written. */
  content(): DocNode {
    const text = this.draft;
    const root = text === null ? this.root : change(this.root, this.selected, (from) => ({ ...from, text }));
    return writeMindmap(root, this.#stored);
  }

  get topic(): Topic {
    return find(this.root, this.selected) ?? this.root;
  }

  /** Nothing in it yet but the root. */
  get bare(): boolean {
    return !this.root.children.length;
  }

  #show(root: Topic, selected: string): void {
    this.root = root;
    this.selected = selected;
    this.draft = null;
    this.changed();
  }

  #apply(root: Topic, selected = this.selected): void {
    if (root === this.root) return;
    const [before, was] = [this.root, this.selected];
    this.#show(root, selected);
    this.undo.push({ undo: () => this.#show(before, was), redo: () => this.#show(root, selected) });
  }

  select(id: string): void {
    if (id === this.selected) return;
    this.commit();
    if (find(this.root, id)) this.selected = id;
  }

  /** Starts writing with the text that is there, or with another one. */
  edit(text = this.topic.text): void {
    this.draft ??= text;
  }

  write(text: string): void {
    this.draft = text;
    this.changed();
  }

  /** Keeps what was written. */
  commit(): void {
    if (this.draft === null) return;
    const text = this.draft.replace(/[^\S\n]+$/gm, '').trim();
    const { id, text: before } = this.topic;
    const added = this.#fresh === id;
    this.draft = null;
    this.#fresh = '';
    if (added && !text) {
      this.undo.drop();
    } else if (text !== before) {
      const root = change(this.root, id, (from) => ({ ...from, text }));
      if (!added) return this.#apply(root);
      this.#show(root, id);
      this.undo.extend(() => this.#show(root, id));
    }
  }

  /** Goes back to the text from before. Redo brings back what was written. */
  cancel(): void {
    const wrote = this.draft !== null && this.draft.trim() !== this.topic.text;
    this.commit();
    if (wrote) void this.undo.undo();
  }

  /** Adds a topic and waits for its text. The root has nothing next to it. */
  add(where: 'inside' | 'after'): void {
    this.commit();
    const [at, parent] = [this.topic, parentOf(this.root, this.selected)];
    const one = topic();
    const slot = where === 'after' && parent ? this.#after(parent, at) : { parent: at.id, before: null };
    this.#apply(insert(this.root, slot, [one]), one.id);
    this.#fresh = one.id;
    this.draft = '';
  }

  #after(parent: Topic, at: Topic): Slot {
    const row = onSide(parent, at.side);
    return { parent: parent.id, before: row[row.indexOf(at) + 1]?.id ?? null, side: at.side };
  }

  remove(): void {
    const [at, parent] = [this.topic, parentOf(this.root, this.selected)];
    if (!parent) return;
    const row = onSide(parent, at.side);
    const i = row.indexOf(at);
    this.#apply(remove(this.root, at.id), (row[i + 1] ?? row[i - 1] ?? parent).id);
  }

  /** Hides or shows what is inside. That is only a way of looking, so undo skips it. */
  fold(id = this.selected): void {
    const at = find(this.root, id);
    if (!at?.children.length || at === this.root) return;
    this.commit();
    const root = change(this.root, id, (from) => withField(from, 'folded', from.folded ? undefined : true));
    this.#show(root, trail(at, this.selected).length ? id : this.selected);
  }

  /** Up and down among its neighbours, inwards next to its parent, outwards into the one above. */
  shift(way: Way): void {
    const [root, ...rest] = trail(this.root, this.selected);
    const [at, parent] = [rest.at(-1), rest.at(-2) ?? root];
    if (!at || !root || !parent) return;
    const row = onSide(parent, at.side);
    const i = row.indexOf(at);
    let slot: Slot | null = null;
    if (way === 'up') {
      if (i > 0) slot = { parent: parent.id, before: row[i - 1]!.id, side: at.side };
    } else if (way === 'down') {
      if (row[i + 1]) slot = { parent: parent.id, before: row[i + 2]?.id ?? null, side: at.side };
    } else if (way === rest[0]!.side) {
      if (i > 0) slot = { parent: row[i - 1]!.id, before: null };
    } else if (parent === root) {
      slot = { parent: root.id, before: null, side: way };
    } else {
      slot = this.#after(rest.at(-3) ?? root, parent);
    }
    if (slot) this.move(at.id, slot);
  }

  move(id: string, slot: Slot): void {
    this.commit();
    this.#apply(move(this.root, id, slot), id);
  }

  colour(mark: Mark | undefined): void {
    this.commit();
    if (this.topic.color !== mark) this.#apply(change(this.root, this.selected, (from) => withField(from, 'color', mark)));
  }

  /** Points the topic to a note. One without text takes the note's title. */
  link(note: string | undefined, title = ''): void {
    this.commit();
    this.#apply(change(this.root, this.selected, (from) => withField({ ...from, text: from.text || title }, 'note', note)));
  }

  /** Puts copies inside the selected topic. An empty map starts from them. */
  paste(topics: Topic[]): void {
    this.commit();
    const [first, ...others] = topics.map(renewed);
    if (!first) return;
    if (this.bare && !this.root.text && !others.length) {
      this.#apply(withSides({ ...this.root, ...first, id: this.root.id }));
    } else {
      this.#apply(insert(this.root, { parent: this.selected, before: null }, [first, ...others]), first.id);
    }
  }
}
