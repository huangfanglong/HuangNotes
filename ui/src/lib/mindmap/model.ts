/** The topics of a mind map. Every edit returns a new tree and leaves the old one to undo. */
import type { DocNode } from '../types';

export type Side = 'left' | 'right';
export type Mark = 1 | 2 | 3 | 4;

export interface Topic {
  id: string;
  text: string;
  /** Only the topics next to the root have a side. */
  side?: Side;
  color?: Mark;
  folded?: true;
  note?: string;
  children: Topic[];
}

/** A place in the tree: in front of a topic, or last. */
export interface Slot {
  parent: string;
  before: string | null;
  side?: Side;
}

/** `randomUUID` is missing where a server is reached without TLS. */
export function newId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(9));
  return btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_');
}

export function topic(text = '', more: Partial<Topic> = {}): Topic {
  return { id: newId(), text, children: [], ...more };
}

/** Sets an optional field, or takes it out so that nothing is stored for it. */
export function withField<K extends 'side' | 'color' | 'folded' | 'note'>(from: Topic, name: K, value: Topic[K] | undefined): Topic {
  const { [name]: _, ...rest } = from;
  return (value === undefined ? rest : { ...rest, [name]: value }) as Topic;
}

/** Reads stored content. Fields this version doesn't know stay with their topic. */
export function readMindmap(content: DocNode): Topic {
  const seen = new Set<string>();
  const read = (value: unknown, depth: number): Topic => {
    const from = (value && typeof value === 'object' ? value : {}) as Record<string, unknown>;
    const known = typeof from.id === 'string' && from.id && !seen.has(from.id);
    const id = known ? (from.id as string) : newId();
    seen.add(id);
    let out = { ...from, id, text: typeof from.text === 'string' ? from.text : '', children: [] } as Topic;
    if (depth !== 1 || (out.side !== 'left' && out.side !== 'right')) out = withField(out, 'side', undefined);
    if (![1, 2, 3, 4].includes(out.color!)) out = withField(out, 'color', undefined);
    // A folded root would leave nothing to unfold it with.
    if (out.folded !== true || !depth) out = withField(out, 'folded', undefined);
    if (typeof out.note !== 'string') out = withField(out, 'note', undefined);
    if (Array.isArray(from.children)) out.children = from.children.map((child) => read(child, depth + 1));
    return out;
  };
  return withSides(read(content.root, 0));
}

export function writeMindmap(root: Topic, before: DocNode = {}): DocNode {
  return { ...before, type: 'mindmap', root, notes: notesIn(root) };
}

export function* walk(from: Topic): Generator<Topic> {
  yield from;
  for (const child of from.children) yield* walk(child);
}

/** The notes the topics point to, each once. */
export function notesIn(root: Topic): string[] {
  const notes = new Set<string>();
  for (const { note } of walk(root)) if (note) notes.add(note);
  return [...notes];
}

/** How many topics are inside this one, at any depth. */
export function count(from: Topic): number {
  return from.children.reduce((sum, child) => sum + 1 + count(child), 0);
}

/** The topics from the root down to this one, or nothing if it isn't there. */
export function trail(root: Topic, id: string): Topic[] {
  if (root.id === id) return [root];
  for (const child of root.children) {
    const rest = trail(child, id);
    if (rest.length) return [root, ...rest];
  }
  return [];
}

export function find(root: Topic, id: string): Topic | undefined {
  return trail(root, id).at(-1);
}

export function parentOf(root: Topic, id: string): Topic | undefined {
  return trail(root, id).at(-2);
}

/** Changes one topic. Everything not on the way to it is shared with the old tree. */
export function change(root: Topic, id: string, edit: (from: Topic) => Topic): Topic {
  if (root.id === id) return edit(root);
  for (const [i, child] of root.children.entries()) {
    const next = change(child, id, edit);
    if (next !== child) return { ...root, children: root.children.with(i, next) };
  }
  return root;
}

export function remove(root: Topic, id: string): Topic {
  const parent = parentOf(root, id);
  if (!parent) return root;
  return change(root, parent.id, (from) => ({ ...from, children: from.children.filter((child) => child.id !== id) }));
}

/** Puts topics into a place and opens it, so that they can be seen. */
export function insert(root: Topic, slot: Slot, topics: Topic[]): Topic {
  const atRoot = slot.parent === root.id;
  // One more goes to the lighter side, while many are shared out over both.
  const side = slot.side ?? (topics.length === 1 ? lighterSide(root) : undefined);
  const next = change(root, slot.parent, (from) => {
    const at = from.children.findIndex((child) => child.id === slot.before);
    const placed = topics.map((one) => withField(one, 'side', atRoot ? side : undefined));
    const children = from.children.toSpliced(at < 0 ? from.children.length : at, 0, ...placed);
    return { ...withField(from, 'folded', undefined), children };
  });
  return withSides(next);
}

/** Moves a topic with everything inside it. It can't go into itself. */
export function move(root: Topic, id: string, slot: Slot): Topic {
  const from = find(root, id);
  if (!from || from === root || find(from, slot.parent) || slot.before === id) return root;
  return insert(remove(root, id), slot, [from]);
}

/** The children of the root on one side, or all children of any other topic. */
export function onSide(parent: Topic, side: Side | undefined): Topic[] {
  return side ? parent.children.filter((child) => child.side === side) : parent.children;
}

/** Lines a topic takes up, which is what makes a side heavy. */
function weight(from: Topic): number {
  if (from.folded || !from.children.length) return 1;
  return from.children.reduce((sum, child) => sum + weight(child), 0);
}

export function lighterSide(root: Topic): Side {
  const total = (side: Side) => onSide(root, side).reduce((sum, child) => sum + weight(child), 0);
  return total('left') < total('right') ? 'left' : 'right';
}

/** Gives a side to the main topics without one: the first half goes right. */
export function withSides(root: Topic): Topic {
  if (root.children.every((child) => child.side)) return root;
  const total = root.children.reduce((sum, child) => sum + weight(child), 0);
  let passed = 0;
  const children = root.children.map((child) => {
    // Its middle decides, so one long topic doesn't tip everything over.
    const side: Side = passed + weight(child) / 2 <= total / 2 || total < 3 ? 'right' : 'left';
    passed += weight(child);
    return child.side ? child : { ...child, side };
  });
  return { ...root, children };
}

/** A copy that can live next to the original. */
export function renewed(from: Topic): Topic {
  return { ...withField(from, 'side', undefined), id: newId(), children: from.children.map(renewed) };
}
