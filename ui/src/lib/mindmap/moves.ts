/** Where arrow keys and dragging lead on a laid out mind map. */
import { around, clamp, holds, middle, type Point } from '../graph/board/view';
import type { Way } from '../graph/board/ways';
import { branch, outer, type Layout, type Placed } from './layout';
import type { Side, Slot } from './model';

/** The first of the nearest. Positions are rounded, so a pixel makes no difference. */
function nearest(topics: Placed[], distance: (one: Placed) => number): Placed | undefined {
  let best: Placed | undefined;
  let least = Infinity;
  for (const one of topics) {
    const far = distance(one);
    if (far < least - 1) [best, least] = [one, far];
  }
  return best;
}

/** The edge the topics of one parent line up on. */
function column(of: Placed): number {
  return of.side === 'left' ? of.x + of.width : of.x;
}

/** The topic an arrow key leads to, by where things are on the map. */
export function neighbour(layout: Layout, id: string, way: Way): string | null {
  const from = layout.byId.get(id);
  if (!from) return null;
  const y = middle(from).y;
  if (way === 'left' || way === 'right') {
    if (from.side && from.side !== way) return from.parent;
    const inside = layout.topics.filter((one) => one.parent === id && one.side === way);
    return nearest(inside, (one) => Math.abs(middle(one).y - y))?.id ?? null;
  }
  const down = way === 'down';
  const there = layout.topics.filter((one) => (down ? middle(one).y > y : middle(one).y < y) && (!from.side || one.side === from.side));
  // Staying in the same column counts for more than being close.
  const aside = (one: Placed) => (from.side ? 2 * Math.abs(column(one) - column(from)) : 0.2 * Math.abs(middle(one).x));
  return nearest(there, (one) => (down ? one.y - from.y - from.height : from.y - one.y - one.height) + aside(one))?.id ?? null;
}

export interface Drop {
  slot: Slot;
  /** Dropped on a topic, not between two. */
  onto: boolean;
}

/** How far above the first and below the last topic a drop still joins them. */
const MARGIN = 14;
/** How far beyond its outer edge a topic without others inside takes a drop. */
const BEYOND = 60;

/** The other topics by parent and side, without the branch that is dragged. */
function rows(layout: Layout, dragged: string): { free: Placed[]; row: (parent: string, side: Side) => Placed[] } {
  const free: Placed[] = [];
  const byParent = new Map<string, Placed[]>();
  let skip = Infinity;
  for (const one of layout.topics) {
    if (one.depth > skip) continue;
    skip = one.id === dragged ? one.depth : Infinity;
    if (one.id === dragged) continue;
    free.push(one);
    if (!one.parent) continue;
    const key = one.parent + one.side;
    const row = byParent.get(key);
    if (row) row.push(one);
    else byParent.set(key, [one]);
  }
  return { free, row: (parent, side) => byParent.get(parent + side) ?? [] };
}

/** What letting go at `p` would do, or null where it would change nothing. */
export function dropAt(layout: Layout, p: Point, dragged: string): Drop | null {
  const own = layout.byId.get(dragged);
  if (!own?.parent) return null;
  const { free, row } = rows(layout, dragged);
  const place = (parent: string, side: Side | null, before: string | null, onto: boolean): Drop | null => {
    const atRoot = parent === layout.topics[0]!.id;
    const all = layout.topics.filter((one) => one.parent === parent && one.side === own.side);
    const next = all[all.indexOf(own) + 1]?.id ?? null;
    const same = parent === own.parent && (side ?? own.side) === own.side && before === next;
    return same ? null : { slot: { parent, before, ...(atRoot && side ? { side } : {}) }, onto };
  };

  const over = free.find((one) => holds(one, p, 2));
  if (over && !over.side) return place(over.id, p.x < middle(over).x ? 'left' : 'right', null, true);
  if (over?.parent) {
    const part = (p.y - over.y) / over.height;
    if (part > 0.28 && part < 0.72) return place(over.id, over.side, null, true);
    const beside = row(over.parent, over.side!);
    const before = part < 0.5 ? over : beside[beside.indexOf(over) + 1];
    return place(over.parent, over.side, before?.id ?? null, false);
  }

  let best: { parent: Placed; side: Side; row: Placed[] } | undefined;
  let least = Infinity;
  for (const parent of free) {
    for (const side of parent.side ? [parent.side] : (['right', 'left'] as const)) {
      const topics = row(parent.id, side);
      const box = around(topics);
      if (!box || !holds({ ...box, y: box.y - MARGIN, height: box.height + 2 * MARGIN }, p)) continue;
      const area = box.width * box.height;
      if (area < least) [best, least] = [{ parent, side, row: topics }, area];
    }
  }
  if (best) return place(best.parent.id, best.side, best.row.find((one) => middle(one).y > p.y)?.id ?? null, false);

  for (const one of free) {
    for (const side of one.side ? [one.side] : (['right', 'left'] as const)) {
      if (row(one.id, side).length) continue;
      const x = side === 'right' ? one.x + one.width : one.x - BEYOND;
      if (holds({ x, y: one.y, width: BEYOND, height: one.height }, p, 4)) return place(one.id, side, null, true);
    }
  }
  return null;
}

export interface Hint {
  /** The topic it will be inside of. */
  parent: Placed;
  /** A short line where it will be. */
  bar: Point & { width: number };
  curve: string;
}

export function hintFor(layout: Layout, { slot }: Drop, dragged: string): Hint | null {
  const parent = layout.byId.get(slot.parent);
  if (!parent) return null;
  const side = parent.side ?? slot.side ?? 'right';
  const row = rows(layout, dragged).row(parent.id, side);
  const at = slot.before ? row.findIndex((one) => one.id === slot.before) : row.length;
  const [above, below] = [row[at - 1], row[at]];
  const near = above ?? below;
  const from = outer(parent, side);
  const width = clamp(near?.width ?? 56, 36, 120);
  let y = from.y;
  if (above && below) y = (above.y + above.height + below.y) / 2;
  else if (above) y = above.y + above.height + 6;
  else if (below) y = below.y - 6;
  const edge = near ? column(near) : from.x + (side === 'right' ? 36 : -36);
  return { parent, bar: { x: side === 'right' ? edge : edge - width, y, width }, curve: branch(from, { x: edge, y }, parent.depth) };
}
