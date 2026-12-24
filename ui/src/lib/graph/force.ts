/** Places notes so that connected ones are near each other, with one held in the middle. */
import { forceCollide, forceLink, forceManyBody, forceRadial, forceSimulation, type Simulation, type SimulationLinkDatum, type SimulationNodeDatum } from 'd3-force';
import { noteIcon } from '../icons';
import type { Graph, GraphEdge, GraphNode } from '../types';
import { clamp, type Point } from './board/view';
import { fan } from './routes';

export interface Dot extends SimulationNodeDatum {
  id: string;
  note: GraphNode;
  radius: number;
  x: number;
  y: number;
}

export interface Line extends SimulationLinkDatum<Dot> {
  source: Dot;
  target: Dot;
  edge: GraphEdge;
  /** How far it keeps from the straight way, so that lines side by side don't meet. */
  step: number;
}

const LENGTH = { relation: 84, link: 62, inside: 46 };
const RING = 120;
/** Room one note takes up on its ring, name included. */
const AREA = 3400;

/** Grows with the length of the text, but a book of a million words still fits. */
export function radiusOf(note: GraphNode): number {
  const least = noteIcon(note) || note.locked ? 11 : 6.5;
  return clamp(least + 2.1 * Math.log(1 + note.words / 250), least, 22) + (note.depth ? 0 : 3);
}

/** Distances from the middle by steps, further apart where there are many notes. */
export function rings(depths: number[]): number[] {
  const counts: number[] = [];
  for (const depth of depths) counts[depth] = (counts[depth] ?? 0) + 1;
  const out = [0];
  for (let i = 1; i < counts.length; i++) {
    const inner = out[i - 1]!;
    out.push(Math.max(inner + RING, Math.sqrt(inner ** 2 + ((counts[i] ?? 0) * AREA) / Math.PI)));
  }
  return out;
}

/** The note one step nearer to the middle that each note hangs on. */
export function holders(nodes: GraphNode[], edges: GraphEdge[]): Map<string, string> {
  const depth = new Map(nodes.map((node) => [node.id, node.depth]));
  const out = new Map<string, string>();
  for (const { from, to } of edges) {
    for (const [one, other] of [[from, to], [to, from]] as const) {
      if (!out.has(one) && depth.get(one) === depth.get(other)! + 1) out.set(one, other);
    }
  }
  return out;
}

/** Places to start from: every branch gets a slice of the circle by its size. */
export function seed(nodes: GraphNode[], edges: GraphEdge[]): Map<string, Point> {
  const holder = holders(nodes, edges);
  const middle = nodes.find((node) => !node.depth)?.id ?? '';
  const above = (id: string) => holder.get(id) ?? middle;
  const weight = new Map<string, number>();
  // Notes come nearest first, so backwards every branch is complete when it counts.
  for (const { id } of nodes.toReversed()) {
    const own = weight.get(id) ?? 1;
    weight.set(id, own);
    if (id !== middle) weight.set(above(id), (weight.get(above(id)) ?? 0) + own);
  }
  const radii = rings(nodes.map((node) => node.depth));
  const slice = new Map([[middle, { start: 0, size: 2 * Math.PI, used: 0 }]]);
  const out = new Map<string, Point>([[middle, { x: 0, y: 0 }]]);
  for (const { id, depth } of nodes) {
    if (id === middle) continue;
    const from = slice.get(above(id)) ?? slice.get(middle)!;
    const size = (from.size * weight.get(id)!) / weight.get(above(id))!;
    const angle = from.start + from.used + size / 2;
    slice.set(id, { start: from.start + from.used, size, used: 0 });
    from.used += size;
    out.set(id, { x: radii[depth]! * Math.cos(angle), y: radii[depth]! * Math.sin(angle) });
  }
  return out;
}

export interface Field {
  dots: Dot[];
  lines: Line[];
  /** Where a movement to the new places starts. */
  start: Map<string, Point>;
  /** How far everything was shifted to put another note into the middle. */
  shift: Point;
  simulation: Simulation<Dot, Line>;
}

/** Runs until it has come to rest. No timer goes on by itself. */
function settle(simulation: Simulation<Dot, Line>, alpha: number): void {
  simulation.alpha(alpha);
  while (simulation.alpha() > simulation.alphaMin()) simulation.tick();
}

/** From edge to edge. The label of a relation has to fit on its line. */
function lengthOf({ kind, label }: GraphEdge): number {
  return LENGTH[kind] + 6 * Math.min(label.length, 22);
}

function simulate(dots: Dot[], lines: Line[]): Simulation<Dot, Line> {
  const radii = rings(dots.map((dot) => dot.note.depth));
  return forceSimulation<Dot, Line>(dots)
    .stop()
    .alphaDecay(0.045)
    .alphaMin(0.004)
    .force('lines', forceLink<Dot, Line>(lines).distance((line) => lengthOf(line.edge) + line.source.radius + line.target.radius))
    .force('space', forceManyBody<Dot>().strength((dot) => -160 - 14 * dot.radius).distanceMax(600))
    .force('room', forceCollide<Dot>((dot) => dot.radius + 16).iterations(2))
    .force('rings', forceRadial<Dot>((dot) => radii[dot.note.depth]!).strength((dot) => (dot.note.depth ? 0.07 : 0)));
}

/**
 * Places a graph. Notes that had a place before keep it when `keep` is set, as
 * after a change somewhere in the library; otherwise they start from it.
 */
export function spread(graph: Graph, before: Dot[], keep: boolean): Field {
  const middle = graph.nodes.find((node) => !node.depth)?.id ?? '';
  const places = new Map(before.map((dot) => [dot.id, dot]));
  const own = places.get(middle);
  const shift = own ? { x: -own.x, y: -own.y } : { x: 0, y: 0 };
  const start = own ? new Map<string, Point>() : seed(graph.nodes, graph.edges);
  const holder = holders(graph.nodes, graph.edges);
  const old = (id: string) => own !== undefined && places.has(id);
  if (own) {
    for (const [i, { id }] of graph.nodes.entries()) {
      const place = places.get(id);
      const near = start.get(holder.get(id) ?? middle) ?? { x: 0, y: 0 };
      // New notes begin just outside of the one they hang on.
      const angle = Math.atan2(near.y, near.x) + (near.x || near.y ? (i % 5) * 0.4 - 0.8 : i * 2.4);
      start.set(id, place ? { x: place.x + shift.x, y: place.y + shift.y } : { x: near.x + 50 * Math.cos(angle), y: near.y + 50 * Math.sin(angle) });
    }
  }

  const dots = graph.nodes.map<Dot>((note) => ({ id: note.id, note, radius: radiusOf(note), ...start.get(note.id)! }));
  const byId = new Map(dots.map((dot) => [dot.id, dot]));
  const edges = graph.edges.filter((edge) => byId.has(edge.from) && byId.has(edge.to));
  const steps = fan(edges);
  const lines = edges.map((edge, i) => ({ source: byId.get(edge.from)!, target: byId.get(edge.to)!, edge, step: steps[i]! }));

  const pinned = dots.filter((dot) => !dot.note.depth || (keep && old(dot.id)));
  for (const dot of pinned) [dot.fx, dot.fy] = [dot.x, dot.y];
  const simulation = simulate(dots, lines);
  if (pinned.length < dots.length) settle(simulation, own ? 0.6 : 1);
  for (const dot of pinned) if (dot.note.depth) dot.fx = dot.fy = null;
  return { dots, lines, start, shift, simulation };
}
