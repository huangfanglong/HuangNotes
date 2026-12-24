import { describe, expect, it } from 'vitest';
import { middle, touches } from '../graph/board/view';
import { arrange, branch, inner, outer, thickness, type Layout, type Placed } from './layout';
import type { Topic } from './model';
import { dropAt, hintFor, neighbour } from './moves';

type Plain = [id: string, ...Plain[]];

function tree([id, ...children]: Plain, sides: Record<string, Partial<Topic>> = {}): Topic {
  return { id, text: id, children: children.map((child) => tree(child, sides)), ...sides[id] };
}

/** Every topic is 80 wide and 20 high, or as given. */
const measure = (sizes: Record<string, [number, number]> = {}) => (topic: Topic) => {
  const [width, height] = sizes[topic.id] ?? [80, 20];
  return { width, height };
};

const R = { side: 'right' as const };
const L = { side: 'left' as const };
const at = (layout: Layout, id: string): Placed => layout.byId.get(id)!;
const y = (layout: Layout, id: string) => middle(at(layout, id)).y;

const book = tree(['r', ['a', ['a1'], ['a2', ['x'], ['y'], ['z']]], ['b'], ['c', ['c1'], ['c2']], ['d']], { a: R, b: R, c: L, d: L });

describe('arrange', () => {
  const layout = arrange(book, measure());

  it('keeps every topic clear of the others', () => {
    for (const one of layout.topics) for (const other of layout.topics) if (one !== other) expect(touches(one, other), `${one.id} ${other.id}`).toBe(false);
  });

  it('puts topics on their side, further out with every step', () => {
    expect(middle(at(layout, 'r'))).toEqual({ x: 0, y: 0 });
    expect(at(layout, 'a').x).toBeGreaterThan(at(layout, 'r').x + 80);
    expect(at(layout, 'a1').x).toBeGreaterThan(at(layout, 'a').x + 80);
    expect(at(layout, 'c').x + 80).toBeLessThan(at(layout, 'r').x);
    expect(at(layout, 'c1').x + 80).toBeLessThan(at(layout, 'c').x);
  });

  it('keeps the order from top to bottom and puts parents in the middle', () => {
    expect(y(layout, 'a1')).toBeLessThan(y(layout, 'a2'));
    expect(y(layout, 'x')).toBeLessThan(y(layout, 'y'));
    expect(y(layout, 'a2')).toBe(y(layout, 'y'));
    // Places are whole pixels, so a middle can be half of one off.
    expect(Math.abs(y(layout, 'c') - (y(layout, 'c1') + y(layout, 'c2')) / 2)).toBeLessThan(1);
    expect(Math.abs(y(layout, 'a') + y(layout, 'b')) / 2).toBeLessThan(1);
  });

  it('lines up topics of different widths on the side of their parent', () => {
    const wide = arrange(tree(['r', ['a', ['p'], ['q']], ['b', ['s'], ['t']]], { a: R, b: L }), measure({ p: [200, 20], s: [200, 20] }));
    expect(at(wide, 'p').x).toBe(at(wide, 'q').x);
    expect(at(wide, 's').x + 200).toBe(at(wide, 't').x + 80);
  });

  it('gives a tall topic the room it needs', () => {
    const tall = arrange(tree(['r', ['a', ['p']], ['b']], { a: R, b: R }), measure({ a: [80, 120], p: [80, 20] }));
    expect(y(tall, 'p')).toBe(y(tall, 'a'));
    expect(at(tall, 'b').y).toBeGreaterThanOrEqual(at(tall, 'a').y + 120);
  });

  it('leaves out what is folded and counts it', () => {
    const folded = arrange(tree(['r', ['a', ['a1'], ['a2', ['x']]]], { a: { ...R, folded: true } }), measure());
    expect(folded.topics.map((one) => one.id)).toEqual(['r', 'a']);
    expect(at(folded, 'a').hidden).toBe(3);
  });

  it('is as large as what it holds', () => {
    const { bounds } = arrange(tree(['r', ['a']], { a: R }), measure());
    expect(bounds).toEqual({ x: -40, y: -10, width: 80 + 64 + 80, height: 20 });
  });
});

describe('branch', () => {
  it('starts and ends where it should and gets thinner', () => {
    const path = branch({ x: 0, y: 0 }, { x: 60, y: 40 }, 0);
    const numbers = path.match(/-?[\d.]+/g)!.map(Number);
    expect(numbers.slice(0, 2)).toEqual([0, -thickness(0) / 2]);
    expect(numbers.slice(6, 8)).toEqual([60, 40 - Math.round((thickness(1) / 2) * 100) / 100]);
    expect(thickness(1)).toBeLessThan(thickness(0));
    expect(thickness(9)).toBeGreaterThan(1);
  });

  it('goes from the outer edge of one topic to the inner edge of the next', () => {
    const box = { x: 10, y: 10, width: 80, height: 20 };
    expect(outer(box, 'left')).toEqual({ x: 10, y: 20 });
    expect(inner(box, 'left')).toEqual({ x: 90, y: 20 });
  });
});

describe('neighbour', () => {
  const layout = arrange(book, measure());
  const go = (id: string, ...ways: ('left' | 'right' | 'up' | 'down')[]) => ways.reduce<string | null>((from, way) => from && neighbour(layout, from, way), id);

  it('goes outwards to the nearest topic and inwards to the parent', () => {
    expect(go('a', 'right')).toBe('a1');
    expect(go('a2', 'right')).toBe('y');
    expect(go('y', 'left')).toBe('a2');
    expect(go('c', 'left')).toBe('c1');
    expect(go('c1', 'right', 'right')).toBe('r');
    expect(go('b', 'right')).toBeNull();
  });

  it('leaves the root on both sides', () => {
    expect(['a', 'b']).toContain(go('r', 'right'));
    expect(['c', 'd']).toContain(go('r', 'left'));
  });

  it('stays in the column going up and down, across branches', () => {
    const wide = arrange(tree(['r', ['a', ['a1'], ['a2']], ['b', ['b1'], ['b2']]], { a: R, b: R }), measure());
    const down = (id: string) => neighbour(wide, id, 'down');
    expect([down('a'), down('a1'), down('a2'), down('b1'), down('b2')]).toEqual(['b', 'a2', 'b1', 'b2', null]);
    expect(neighbour(wide, 'b1', 'up')).toBe('a2');
  });
});

describe('dropAt', () => {
  const layout = arrange(book, measure());
  const over = (id: string, part = 0.5) => ({ x: at(layout, id).x + 30, y: at(layout, id).y + at(layout, id).height * part });

  it('puts a topic into the one it is dropped on', () => {
    expect(dropAt(layout, over('b'), 'x')).toEqual({ slot: { parent: 'b', before: null }, onto: true });
  });

  it('puts it above or below near the edges', () => {
    expect(dropAt(layout, over('b', 0.1), 'x')?.slot).toEqual({ parent: 'r', before: 'b', side: 'right' });
    expect(dropAt(layout, over('b', 0.9), 'x')?.slot).toEqual({ parent: 'r', before: null, side: 'right' });
    expect(dropAt(layout, over('x', 0.9), 'b')?.slot).toEqual({ parent: 'a2', before: 'y' });
  });

  it('takes a drop in the gap between two topics', () => {
    const gap = { x: at(layout, 'c').x + 20, y: (y(layout, 'c') + y(layout, 'd')) / 2 };
    expect(dropAt(layout, gap, 'x')).toEqual({ slot: { parent: 'r', before: 'd', side: 'left' }, onto: false });
  });

  it('chooses the side of the root', () => {
    const root = at(layout, 'r');
    expect(dropAt(layout, { x: root.x + 5, y: 0 }, 'x')?.slot).toEqual({ parent: 'r', before: null, side: 'left' });
    expect(dropAt(layout, { x: root.x + 75, y: 0 }, 'x')?.slot).toEqual({ parent: 'r', before: null, side: 'right' });
  });

  it('takes a drop just beyond a topic without others inside', () => {
    const b = at(layout, 'b');
    expect(dropAt(layout, { x: b.x + b.width + 30, y: middle(b).y }, 'x')?.slot).toEqual({ parent: 'b', before: null });
  });

  it('does nothing on itself, inside itself, where it is, or far away', () => {
    expect(dropAt(layout, over('a2'), 'a2')).toBeNull();
    expect(dropAt(layout, over('y'), 'a2')).toBeNull();
    expect(dropAt(layout, over('x', 0.9), 'y')).toBeNull();
    expect(dropAt(layout, over('y', 0.1), 'x')).toBeNull();
    expect(dropAt(layout, { x: 5000, y: 0 }, 'x')).toBeNull();
    expect(dropAt(layout, over('a'), 'r')).toBeNull();
  });

  it('shows a line between the two topics', () => {
    const hint = hintFor(layout, dropAt(layout, over('x', 0.9), 'b')!, 'b')!;
    expect(hint.parent.id).toBe('a2');
    expect(hint.bar.y).toBeGreaterThan(at(layout, 'x').y + 20);
    expect(hint.bar.y).toBeLessThan(at(layout, 'y').y);
    expect(hint.bar.x).toBe(at(layout, 'x').x);
  });
});
