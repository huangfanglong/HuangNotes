import { describe, expect, it, vi } from 'vitest';
import type { Graph, GraphEdge, GraphNode } from '../types';
import { dotAt, towards } from './hit';
import { holders, radiusOf, rings, seed, spread, type Dot } from './force';

// Icons are bundled by Vite and there are none to look at here.
vi.mock('../icons', () => ({ noteIcon: (note: { icon: string | null }) => note.icon }));

const node = (id: string, depth: number, more: Partial<GraphNode> = {}): GraphNode => ({ id, title: id, kind: 'text', color: null, icon: null, cover: null, words: 500, locked: false, depth, ...more });
const link = (from: string, to: string): GraphEdge => ({ id: null, from, to, kind: 'link', label: '' });

/** A middle with `n` neighbours, each with two of its own. */
function flower(n: number): Graph {
  const nodes = [node('m', 0)];
  const edges: GraphEdge[] = [];
  for (let i = 0; i < n; i++) {
    nodes.push(node(`a${i}`, 1));
    edges.push(link('m', `a${i}`));
  }
  for (let i = 0; i < n; i++) {
    for (const j of [0, 1]) {
      nodes.push(node(`b${i}${j}`, 2));
      edges.push(link(`b${i}${j}`, `a${i}`));
    }
  }
  return { nodes, edges, more: false };
}

const place = (dots: Dot[], id: string) => {
  const { x, y } = dots.find((dot) => dot.id === id)!;
  return { x, y };
};

describe('size', () => {
  it('grows with the words but not without end', () => {
    const size = (words: number, more = {}) => radiusOf(node('a', 1, { words, ...more }));
    expect(size(0)).toBeLessThan(size(2000));
    expect(size(2000) - size(0)).toBeLessThan(size(100_000) - size(0));
    expect(size(1e9)).toBe(22);
    expect(size(0, { icon: 'user' })).toBeGreaterThan(size(0));
  });
});

describe('starting places', () => {
  it('puts rings further apart when they hold many', () => {
    expect(rings([0, 1, 1, 2])).toEqual([0, 120, 240]);
    expect(rings([0, ...Array(300).fill(1)])[1]).toBeGreaterThan(500);
  });

  it('knows what each note hangs on', () => {
    const { nodes, edges } = flower(2);
    expect(holders(nodes, edges).get('b11')).toBe('a1');
    expect(holders(nodes, edges).get('m')).toBeUndefined();
  });

  it('starts every branch in its own direction', () => {
    const { nodes, edges } = flower(4);
    const at = seed(nodes, edges);
    expect(at.get('m')).toEqual({ x: 0, y: 0 });
    const angle = (id: string) => Math.atan2(at.get(id)!.y, at.get(id)!.x);
    expect(Math.abs(angle('b00') - angle('a0'))).toBeLessThan(0.8);
    expect(new Set([...at.values()].map((p) => `${p.x.toFixed(3)} ${p.y.toFixed(3)}`)).size).toBe(nodes.length);
  });
});

describe('spread', () => {
  it('comes to rest with the middle in place and nothing on top of another', () => {
    const { dots, simulation } = spread(flower(12), [], false);
    expect(place(dots, 'm')).toEqual({ x: 0, y: 0 });
    expect(simulation.alpha()).toBeLessThanOrEqual(simulation.alphaMin());
    for (const [i, a] of dots.entries()) {
      for (const b of dots.slice(i + 1)) expect(Math.hypot(a.x - b.x, a.y - b.y)).toBeGreaterThan(a.radius + b.radius);
    }
  });

  it('is the same every time', () => {
    const [one, two] = [spread(flower(5), [], false), spread(flower(5), [], false)];
    expect(one.dots.map(({ x, y }) => [x, y])).toEqual(two.dots.map(({ x, y }) => [x, y]));
  });

  it('keeps the places when the library changes', () => {
    const before = spread(flower(4), [], false).dots;
    const graph = flower(4);
    graph.nodes.push(node('new', 2));
    graph.edges.push(link('new', 'a1'));
    const { dots } = spread(graph, before, true);
    for (const { id, x, y } of before) expect(place(dots, id)).toEqual({ x, y });
    const [a, fresh] = [place(dots, 'a1'), place(dots, 'new')];
    expect(Math.hypot(a.x - fresh.x, a.y - fresh.y)).toBeLessThan(220);
    expect(dots.filter((dot) => dot.fx != null).map((dot) => dot.id)).toEqual(['m']);
  });

  it('shifts everything when another note comes into the middle', () => {
    const before = spread(flower(3), [], false).dots;
    const was = place(before, 'a1');
    const graph: Graph = { nodes: [node('a1', 0), node('m', 1), node('b10', 1)], edges: [link('m', 'a1'), link('b10', 'a1')], more: false };
    const { dots, start, shift } = spread(graph, before, false);
    expect(shift).toEqual({ x: -was.x, y: -was.y });
    expect(start.get('m')).toEqual({ x: -was.x, y: -was.y });
    expect(place(dots, 'a1')).toEqual({ x: 0, y: 0 });
  });

  it('leaves out lines to notes that are not there', () => {
    const graph: Graph = { nodes: [node('m', 0)], edges: [link('m', 'gone')], more: false };
    expect(spread(graph, [], false).lines).toEqual([]);
  });
});

describe('dotAt', () => {
  const dots = [{ id: 'a', x: 0, y: 0, radius: 10 }, { id: 'b', x: 24, y: 0, radius: 10 }];
  it('takes the dot under the pointer, then the nearest within reach', () => {
    expect(dotAt(dots, { x: 3, y: 4 }, 4)?.id).toBe('a');
    expect(dotAt(dots, { x: 13, y: 0 }, 4)?.id).toBe('b');
    expect(dotAt(dots, { x: 0, y: 13 }, 4)?.id).toBe('a');
    expect(dotAt(dots, { x: 0, y: 15 }, 4)).toBeNull();
  });
});

describe('towards', () => {
  const at = (id: string, x: number, y: number) => ({ id, x, y });
  const all = [at('m', 0, 0), at('right', 100, 10), at('near', 40, 60), at('up', -10, -80)];
  it('goes ahead rather than aside', () => {
    expect(towards(all, all[0]!, 'right')?.id).toBe('right');
    expect(towards(all, all[0]!, 'down')?.id).toBe('near');
    expect(towards(all, all[0]!, 'up')?.id).toBe('up');
    expect(towards(all, all[0]!, 'left')).toBeNull();
  });
});
