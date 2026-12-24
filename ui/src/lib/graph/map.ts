/** A relation map as it is stored: where notes and free texts stand. */
import type { DocNode } from '../types';
import { around, touches, type Box, type Point, type Size } from './board/view';

/** A note on the map. The point is the middle of its card, which may grow. */
export interface Place extends Point {
  note: string;
}

/** Free text. The point is its upper left corner. */
export interface Text extends Point {
  id: string;
  text: string;
}

export interface Plan {
  places: Place[];
  texts: Text[];
}

const list = (value: unknown) => (Array.isArray(value) ? value : []).filter((one): one is Record<string, unknown> => !!one && typeof one === 'object');
const number = (value: unknown) => (typeof value === 'number' && Number.isFinite(value) ? value : 0);

/** Reads stored content. What this version doesn't know stays with its item. */
export function readMap(content: DocNode): Plan {
  const seen = new Set<unknown>(['', undefined]);
  // Relations belong to notes, so a note can only be here once.
  const fresh = (key: unknown) => typeof key === 'string' && !seen.has(key) && seen.add(key) !== undefined;
  return {
    places: list(content.places)
      .filter((one) => fresh(one.note))
      .map((one) => ({ ...one, note: one.note as string, x: number(one.x), y: number(one.y) })),
    texts: list(content.texts)
      .filter((one) => fresh(one.id))
      .map((one) => ({ ...one, id: one.id as string, x: number(one.x), y: number(one.y), text: typeof one.text === 'string' ? one.text : '' })),
  };
}

export function writeMap({ places, texts }: Plan, before: DocNode = {}): DocNode {
  return { ...before, type: 'map', places, texts, notes: places.map((place) => place.note) };
}

/** Moves the items with these ids. */
export function shifted(plan: Plan, ids: ReadonlySet<string>, by: Point): Plan {
  const move = <T extends Point>(id: string, one: T): T => (ids.has(id) ? { ...one, x: Math.round(one.x + by.x), y: Math.round(one.y + by.y) } : one);
  return { places: plan.places.map((one) => move(one.note, one)), texts: plan.texts.map((one) => move(one.id, one)) };
}

export function without(plan: Plan, ids: ReadonlySet<string>): Plan {
  return { places: plan.places.filter((one) => !ids.has(one.note)), texts: plan.texts.filter((one) => !ids.has(one.id)) };
}

/** Free places for new cards, the nearest to `at` first. */
export function freeSpots(count: number, at: Point, size: Size, taken: Box[]): Point[] {
  const out: Point[] = [];
  const [across, down] = [size.width + 32, size.height + 40];
  for (let ring = 0; out.length < count; ring++) {
    const cells: Point[] = [];
    for (let x = -ring; x <= ring; x++) {
      for (let y = -ring; y <= ring; y++) {
        if (Math.max(Math.abs(x), Math.abs(y)) === ring) cells.push({ x: at.x + x * across, y: at.y + y * down });
      }
    }
    cells.sort((a, b) => Math.hypot(a.x - at.x, a.y - at.y) - Math.hypot(b.x - at.x, b.y - at.y) || a.y - b.y || a.x - b.x);
    for (const { x, y } of cells) {
      const box = { x: x - size.width / 2, y: y - size.height / 2, ...size };
      if (out.length < count && !taken.some((other) => touches(other, box, 12))) out.push({ x: Math.round(x), y: Math.round(y) });
    }
  }
  return out;
}

export interface Guide {
  /** A line at this x runs down, one at this y runs across. */
  axis: 'x' | 'y';
  at: number;
  from: number;
  to: number;
}

/**
 * Lines a moved box up with others when it almost is: edges with the same
 * edges, middles with middles.
 */
export function snap(box: Box, others: Box[], reach: number): { by: Point; guides: Guide[] } {
  const edges = (one: Box, axis: 'x' | 'y') => {
    const length = axis === 'x' ? one.width : one.height;
    return [one[axis], one[axis] + length / 2, one[axis] + length];
  };
  const by = { x: 0, y: 0 };
  const found: { axis: 'x' | 'y'; edge: number }[] = [];
  for (const axis of ['x', 'y'] as const) {
    let least = reach;
    const own = edges(box, axis);
    for (const other of others) {
      for (const [i, edge] of edges(other, axis).entries()) {
        const gap = edge - own[i]!;
        if (Math.abs(gap) < least) [least, by[axis]] = [Math.abs(gap), gap];
      }
    }
    if (least < reach) for (const i of [0, 1, 2]) found.push({ axis, edge: i });
  }
  const moved = { ...box, x: box.x + by.x, y: box.y + by.y };
  const guides: Guide[] = [];
  for (const { axis, edge } of found) {
    const at = edges(moved, axis)[edge]!;
    const level = others.filter((other) => Math.abs(edges(other, axis)[edge]! - at) < 0.5);
    const span = around([moved, ...level]);
    if (!level.length || !span) continue;
    const [from, length] = axis === 'x' ? [span.y, span.height] : [span.x, span.width];
    guides.push({ axis, at, from, to: from + length });
  }
  return { by, guides };
}
