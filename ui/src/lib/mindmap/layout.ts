/**
 * Places the topics of a mind map on both sides of the root. Every branch gets
 * a strip of its own, so what stands in one line belongs together.
 */
import { around, type Box, type Point, type Size } from '../graph/board/view';
import { count, onSide, type Side, type Topic } from './model';

export interface Placed extends Box {
  id: string;
  topic: Topic;
  parent: string | null;
  /** Null for the root. */
  side: Side | null;
  depth: number;
  /** Topics inside that can't be seen because it is folded. */
  hidden: number;
}

export interface Layout {
  /** From the root down, each branch in one piece. */
  topics: Placed[];
  byId: ReadonlyMap<string, Placed>;
  bounds: Box;
}

export type Measure = (topic: Topic, depth: number) => Size;

/** Room for the curve between a topic and those inside it, by its depth. */
const ACROSS = [64, 46, 36];
/** Room between neighbours, by their depth. */
const BETWEEN = [0, 22, 9, 4];

const step = (sizes: number[], depth: number) => sizes[Math.min(depth, sizes.length - 1)]!;

interface Strip {
  topic: Topic;
  size: Size;
  depth: number;
  inner: Strip[];
  height: number;
  /** The middle of the topic, from the top of the strip. */
  middle: number;
  /** The top of the first strip inside, from the top of this one. */
  start: number;
}

/** Puts strips below each other. `middle` is halfway between the first and the last topic. */
function stack(strips: Strip[]): { height: number; middle: number } {
  const [first, last] = [strips[0], strips.at(-1)];
  if (!first || !last) return { height: 0, middle: 0 };
  const height = strips.reduce((sum, strip) => sum + strip.height, 0) + step(BETWEEN, first.depth) * (strips.length - 1);
  return { height, middle: (first.middle + height - last.height + last.middle) / 2 };
}

function strip(topic: Topic, depth: number, measure: Measure): Strip {
  const size = measure(topic, depth);
  const inner = topic.folded ? [] : topic.children.map((child) => strip(child, depth + 1, measure));
  const inside = stack(inner);
  const middle = Math.max(inside.middle, size.height / 2);
  const below = Math.max(inside.height - inside.middle, size.height / 2);
  return { topic, size, depth, inner, height: middle + below, middle, start: middle - inside.middle };
}

export function arrange(root: Topic, measure: Measure): Layout {
  const topics: Placed[] = [];

  /** `edge` is where the topics begin, seen from the root. */
  const place = (strips: Strip[], parent: string, side: Side, edge: number, top: number) => {
    let y = top;
    for (const { topic, size, depth, inner, height, middle, start } of strips) {
      const x = side === 'right' ? edge : edge - size.width;
      topics.push({ id: topic.id, topic, parent, side, depth, x, y: Math.round(y + middle - size.height / 2), ...size, hidden: topic.folded ? count(topic) : 0 });
      place(inner, topic.id, side, side === 'right' ? edge + size.width + step(ACROSS, depth) : x - step(ACROSS, depth), y + start);
      y += height + step(BETWEEN, depth);
    }
  };

  const size = measure(root, 0);
  const own: Placed = { id: root.id, topic: root, parent: null, side: null, depth: 0, x: -Math.round(size.width / 2), y: -Math.round(size.height / 2), ...size, hidden: 0 };
  topics.push(own);
  for (const side of ['right', 'left'] as const) {
    const strips = onSide(root, side).map((child) => strip(child, 1, measure));
    const edge = side === 'right' ? own.x + own.width + step(ACROSS, 0) : own.x - step(ACROSS, 0);
    place(strips, root.id, side, edge, -stack(strips).middle);
  }
  return { topics, byId: new Map(topics.map((one) => [one.id, one])), bounds: around(topics)! };
}

/** Where a branch leaves a topic for that side. */
export function outer(of: Box, side: Side): Point {
  return { x: side === 'right' ? of.x + of.width : of.x, y: of.y + of.height / 2 };
}

/** Where a branch arrives at a topic. */
export function inner(of: Box, side: Side): Point {
  return outer(of, side === 'right' ? 'left' : 'right');
}

/** How thick a branch is where it leaves a topic of this depth. */
export function thickness(depth: number): number {
  return Math.max(1.3, 5.2 * 0.6 ** depth);
}

/** A curve that gets thinner on its way, as the outline of a filled shape. */
export function branch(from: Point, to: Point, depth: number): string {
  const [thick, thin] = [thickness(depth) / 2, thickness(depth + 1) / 2];
  const bend = (to.x - from.x) / 2;
  const x = from.x + bend;
  // On a steep curve moving the edges up and down makes no width. The same
  // amount to the side, by how much it leans, keeps the middle as thick.
  const lean = Math.atan2(2 * (to.y - from.y), Math.abs(2 * bend));
  const aside = ((thick + thin) / 1.5) * Math.tan(lean / 2) * Math.sign(bend);
  const at = (px: number, py: number) => `${round(px)} ${round(py)}`;
  return (
    `M${at(from.x, from.y - thick)}` +
    `C${at(x + aside, from.y - thick)} ${at(x + aside, to.y - thin)} ${at(to.x, to.y - thin)}` +
    `L${at(to.x, to.y + thin)}` +
    `C${at(x - aside, to.y + thin)} ${at(x - aside, from.y + thick)} ${at(from.x, from.y + thick)}Z`
  );
}

function round(n: number): number {
  return Math.round(n * 100) / 100;
}
