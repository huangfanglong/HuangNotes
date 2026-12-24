import { describe, expect, it } from 'vitest';
import { middle, touches } from './board/view';
import { freeSpots, readMap, shifted, snap, without, writeMap } from './map';
import { tidy } from './tidy';

const box = (id: string, x: number, y: number, width = 100, height = 40) => ({ id, x, y, width, height });

describe('reading and writing', () => {
  it('starts empty', () => {
    expect(readMap({})).toEqual({ places: [], texts: [] });
    expect(writeMap(readMap({}))).toEqual({ type: 'map', places: [], texts: [], notes: [] });
  });

  it('survives damaged content', () => {
    const plan = readMap({ places: [null, { note: 'a', x: 'far', y: 2 }, { note: 'a', x: 9, y: 9 }, { x: 1 }], texts: [{ id: 't', x: 1, y: 2, text: 5 }, 'x'] } as never);
    expect(plan).toEqual({ places: [{ note: 'a', x: 0, y: 2 }], texts: [{ id: 't', x: 1, y: 2, text: '' }] });
    expect(readMap({ places: 'none' } as never).places).toEqual([]);
  });

  it('keeps what it does not know and lists the notes', () => {
    const content = { type: 'map', later: true, places: [{ note: 'a', x: 1, y: 2, pinned: true }], texts: [{ id: 't', x: 3, y: 4, text: 'Harbour' }], notes: [] };
    expect(writeMap(readMap(content), content)).toEqual({ ...content, notes: ['a'] });
  });
});

describe('editing', () => {
  const plan = readMap({ places: [{ note: 'a', x: 0, y: 0 }, { note: 'b', x: 10, y: 10 }], texts: [{ id: 't', x: 5, y: 5, text: 'x' }] } as never);

  it('moves what is selected, to whole numbers', () => {
    expect(shifted(plan, new Set(['a', 't']), { x: 2.4, y: -1.2 })).toEqual({ places: [{ note: 'a', x: 2, y: -1 }, { note: 'b', x: 10, y: 10 }], texts: [{ id: 't', x: 7, y: 4, text: 'x' }] });
  });

  it('takes items off', () => {
    expect(without(plan, new Set(['a', 't']))).toEqual({ places: [{ note: 'b', x: 10, y: 10 }], texts: [] });
  });
});

describe('freeSpots', () => {
  const size = { width: 100, height: 40 };
  it('begins where it was asked to', () => {
    expect(freeSpots(1, { x: 7, y: 8 }, size, [])).toEqual([{ x: 7, y: 8 }]);
  });

  it('finds room around what is there', () => {
    const taken = [box('a', -50, -20)];
    const spots = freeSpots(12, { x: 0, y: 0 }, size, taken).map((p) => box('', p.x - 50, p.y - 20));
    expect(spots).toHaveLength(12);
    for (const [i, one] of spots.entries()) for (const other of [...taken, ...spots.slice(i + 1)]) expect(touches(one, other)).toBe(false);
  });
});

describe('snap', () => {
  const other = { x: 200, y: 100, width: 100, height: 40 };
  it('lines up middles and shows where', () => {
    const { by, guides } = snap({ x: 203, y: 300, width: 100, height: 40 }, [other], 6);
    expect(by).toEqual({ x: -3, y: 0 });
    expect(guides).toContainEqual({ axis: 'x', at: 250, from: 100, to: 340 });
    expect(guides.every((guide) => guide.axis === 'x')).toBe(true);
  });

  it('lines up edges of boxes of different size', () => {
    expect(snap({ x: 196, y: 0, width: 60, height: 20 }, [other], 6)).toMatchObject({ by: { x: 4, y: 0 }, guides: [{ axis: 'x', at: 200 }] });
    expect(snap({ x: 0, y: 118, width: 60, height: 20 }, [other], 6)).toMatchObject({ by: { x: 0, y: 2 }, guides: [{ axis: 'y', at: 140, from: 0, to: 300 }] });
  });

  it('takes the nearest and leaves the rest alone', () => {
    const near = { x: 205, y: 400, width: 100, height: 40 };
    expect(snap({ x: 204, y: 0, width: 100, height: 40 }, [other, near], 6).by.x).toBe(1);
    expect(snap({ x: 230, y: 0, width: 100, height: 40 }, [other, near], 6)).toEqual({ by: { x: 0, y: 0 }, guides: [] });
  });
});

describe('tidy', () => {
  const pile = Array.from({ length: 9 }, (_, i) => box(String(i), i % 3, Math.floor(i / 3), 168, i % 2 ? 140 : 38));
  const relation = (from: string, to: string, label = 'knows') => ({ from, to, label });
  const relations = [relation('0', '1'), relation('1', '0', 'owes money to'), relation('0', '1', 'taught to dive'), relation('0', '2'), relation('0', '3'), relation('4', '5')];
  const run = (fixed: ReturnType<typeof box>[] = []) => {
    const places = tidy(pile, relations, fixed);
    return pile.map((card) => ({ ...card, x: places.get(card.id)!.x - card.width / 2, y: places.get(card.id)!.y - card.height / 2 }));
  };
  const placed = run();
  const middleOf = (id: string) => middle(placed[Number(id)]!);

  it('puts no card on another', () => {
    for (const [i, a] of placed.entries()) for (const b of placed.slice(i + 1)) expect(touches(a, b, 20), `${a.id} ${b.id}`).toBe(false);
  });

  it('leaves room for the labels between related cards', () => {
    const [a, b] = [placed[0]!, placed[1]!];
    const across = Math.max(a.x, b.x) - Math.min(a.x + a.width, b.x + b.width);
    const down = Math.max(a.y, b.y) - Math.min(a.y + a.height, b.y + b.height);
    expect(across > 90 || down > 110, `${across} ${down}`).toBe(true);
  });

  it('keeps related cards closer than the others', () => {
    const far = (a: string, b: string) => Math.hypot(middleOf(a).x - middleOf(b).x, middleOf(a).y - middleOf(b).y);
    const related = relations.reduce((sum, { from, to }) => sum + far(from, to), 0) / relations.length;
    const others = [['1', '5'], ['2', '4'], ['3', '6'], ['7', '1'], ['8', '4']].map(([a, b]) => far(a!, b!));
    expect(related).toBeLessThan(others.reduce((a, b) => a + b) / others.length);
  });

  it('stays where the map was', () => {
    const mean = (boxes: ReturnType<typeof box>[]) => boxes.reduce((sum, one) => sum + middle(one).x, 0) / boxes.length;
    expect(mean(placed)).toBeCloseTo(mean(pile), 0);
  });

  it('keeps off free texts', () => {
    const text = box('t', 20, 10, 160, 30);
    for (const card of run([text])) expect(touches(card, text, 10)).toBe(false);
  });

  it('does nothing without cards', () => {
    expect(tidy([], []).size).toBe(0);
  });
});
