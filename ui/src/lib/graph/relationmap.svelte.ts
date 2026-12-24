/** What a writer does to a relation map. MapEditor draws it and passes on the pointer. */
import { call } from '../api';
import type { DocNode, GraphEdge } from '../types';
import { Known } from './board/known.svelte';
import { Undo } from './board/undo.svelte';
import type { Box, Point } from './board/view';
import { newId } from '../mindmap/model';
import { CARD } from './cards';
import { freeSpots, readMap, shifted, without, writeMap, type Plan, type Text } from './map';

type Ends = Pick<GraphEdge, 'from' | 'to' | 'label'>;

/** Arrow keys pressed within this time are one step to undo. */
const TOGETHER = 900;

export class RelationMap {
  plan = $state.raw<Plan>({ places: [], texts: [] });
  /** Selected notes and texts, by their ids. */
  picked = $state.raw<ReadonlySet<string>>(new Set());
  /** The selected relation. */
  relation = $state<string | null>(null);
  /** The free text that is being written. */
  writing = $state.raw<Text | null>(null);
  readonly known = new Known();
  readonly undo = new Undo();
  #stored: DocNode = {};
  /** Relations that were removed and came back have a new id. */
  #renewed = new Map<string, string>();
  #nudged = 0;

  constructor(
    content: DocNode,
    readonly changed: () => void,
  ) {
    this.read(content);
  }

  read(content: DocNode): void {
    this.#stored = content;
    this.plan = readMap(content);
    // Undoing further would take back what another device did.
    this.undo.clear();
    const here = new Set([...this.plan.places.map((one) => one.note), ...this.plan.texts.map((one) => one.id)]);
    this.picked = new Set([...this.picked].filter((id) => here.has(id)));
  }

  /** The content to store, with the text that is still being written. */
  content(): DocNode {
    return writeMap(this.writing ? this.#with(this.writing) : this.plan, this.#stored);
  }

  has(note: string): boolean {
    return this.plan.places.some((place) => place.note === note);
  }

  get relations(): GraphEdge[] {
    return this.known.edges.filter((edge) => edge.kind === 'relation' && edge.id !== null);
  }

  pick(ids: Iterable<string>): void {
    this.relation = null;
    this.picked = new Set(ids);
  }

  /** Adds one to the selection or takes it out. */
  toggle(id: string): void {
    this.relation = null;
    this.picked = new Set(this.picked.has(id) ? [...this.picked].filter((one) => one !== id) : [...this.picked, id]);
  }

  pickRelation(id: string | null): void {
    this.picked = new Set();
    this.relation = id;
  }

  #show(plan: Plan, picked: ReadonlySet<string>): void {
    this.plan = plan;
    this.picked = picked;
    this.#nudged = 0;
    this.changed();
  }

  #apply(plan: Plan, picked = this.picked, join = false): void {
    const [before, was] = [this.plan, this.picked];
    this.#show(plan, picked);
    const redo = () => this.#show(plan, picked);
    if (join) this.undo.extend(redo);
    else this.undo.push({ undo: () => this.#show(before, was), redo });
  }

  /** Puts notes on the map, near `at` where there is room. Returns the new ones. */
  add(notes: string[], at: Point, taken: Box[]): string[] {
    const fresh = [...new Set(notes)].filter((note) => !this.has(note));
    const spots = freeSpots(fresh.length, at, { width: CARD, height: 60 }, taken);
    if (fresh.length) {
      const places = fresh.map((note, i) => ({ note, ...spots[i]! }));
      this.#apply({ ...this.plan, places: [...this.plan.places, ...places] }, new Set(fresh));
    } else {
      this.pick(notes);
    }
    return fresh;
  }

  move(by: Point): void {
    if (by.x || by.y) this.#apply(shifted(this.plan, this.picked, by));
  }

  /** Moves by a step of the arrow keys. */
  nudge(by: Point): void {
    if (!this.picked.size) return;
    this.#apply(shifted(this.plan, this.picked, by), this.picked, Date.now() - this.#nudged < TOGETHER && this.undo.canUndo);
    this.#nudged = Date.now();
  }

  /** Puts cards where they were computed to be. */
  arrange(middles: ReadonlyMap<string, Point>): void {
    this.#apply({ ...this.plan, places: this.plan.places.map((place) => ({ ...place, ...middles.get(place.note) })) });
  }

  /** Takes what is selected off the map and returns how many cards there were. */
  remove(): number {
    const cards = this.plan.places.filter((place) => this.picked.has(place.note)).length;
    if (this.picked.size) this.#apply(without(this.plan, this.picked), new Set());
    return cards;
  }

  /** The plan with a text as it is written now. Without words it is gone. */
  #with({ text, ...rest }: Text): Plan {
    const [words, { texts }] = [text.trim(), this.plan];
    const at = texts.findIndex((one) => one.id === rest.id);
    if (!words) return at < 0 ? this.plan : without(this.plan, new Set([rest.id]));
    if (texts[at]?.text === words) return this.plan;
    const next = { ...rest, text: words };
    return { ...this.plan, texts: at < 0 ? [...texts, next] : texts.with(at, next) };
  }

  /** Starts writing a new text at this place. */
  addText({ x, y }: Point): void {
    this.finishText();
    this.writing = { id: newId(), text: '', x: Math.round(x), y: Math.round(y) };
  }

  editText(id: string): void {
    this.finishText();
    this.writing = this.plan.texts.find((one) => one.id === id) ?? null;
  }

  write(text: string): void {
    if (!this.writing) return;
    this.writing = { ...this.writing, text };
    this.changed();
  }

  /** Keeps what was written. True if that changed something. */
  finishText(): boolean {
    const now = this.writing;
    if (!now) return false;
    this.writing = null;
    const plan = this.#with(now);
    if (plan === this.plan) return false;
    this.#apply(plan, new Set(plan.texts.some((one) => one.id === now.id) ? [now.id] : []));
    return true;
  }

  /** Goes back to the text from before. Redo brings back what was written. */
  cancelText(): void {
    if (this.finishText()) void this.undo.undo();
  }

  // Relations belong to the notes. They are changed in the library, not in the
  // content, but undo treats them like everything else here.

  #current(id: string): string {
    let now = id;
    for (let next = this.#renewed.get(now); next; next = this.#renewed.get(now)) now = next;
    return now;
  }

  async #bring(ends: Ends, before?: string): Promise<string> {
    this.#nudged = 0;
    const id = await call<string>('relation.add', { from: ends.from, to: ends.to, label: ends.label });
    if (before) this.#renewed.set(this.#current(before), id);
    await this.known.refresh();
    return id;
  }

  async #take(id: string): Promise<void> {
    await call('relation.remove', { id: this.#current(id) });
    if (this.relation === this.#current(id)) this.relation = null;
    await this.known.refresh();
  }

  async #call(id: string, label: string): Promise<void> {
    await call('relation.rename', { id: this.#current(id), label });
    await this.known.refresh();
  }

  async relate(ends: Ends): Promise<void> {
    const id = await this.#bring(ends);
    this.pickRelation(id);
    this.undo.push({ undo: () => this.#take(id), redo: () => this.#bring(ends, id) });
  }

  async rename({ id, label: before }: GraphEdge, label: string): Promise<void> {
    if (!id || label === before) return;
    await this.#call(id, label);
    this.undo.push({ undo: () => this.#call(id, before), redo: () => this.#call(id, label) });
  }

  async unrelate(edge: GraphEdge): Promise<void> {
    const { id } = edge;
    if (!id) return;
    await this.#take(id);
    this.undo.push({ undo: () => this.#bring(edge, id), redo: () => this.#take(id) });
  }

  /** Lets a relation start at its other end. */
  async turn(edge: GraphEdge): Promise<void> {
    const { id, from, to, label } = edge;
    if (!id) return;
    const swap = async (ends: Ends) => {
      const old = this.#current(id);
      this.relation = await this.#bring(ends, id);
      await call('relation.remove', { id: old });
      await this.known.refresh();
    };
    const [there, back] = [{ from: to, to: from, label }, { from, to, label }];
    await swap(there);
    this.undo.push({ undo: () => swap(back), redo: () => swap(there) });
  }
}
