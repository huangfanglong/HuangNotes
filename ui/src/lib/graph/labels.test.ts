import { describe, expect, it } from 'vitest';
import { touches } from './board/view';
import { placeNames, placeOn, placeTags, Room, roomOf, slanted, type Name, type Taken } from './labels';
import { curve } from './routes';

const name = (id: string, x: number, y: number, must = false): Name => ({ id, dot: { x: x - 8, y: y - 8, width: 16, height: 16 }, width: 60, height: 16, bold: false, must });
const taken = (): Taken => ({ texts: new Room(), dots: new Room(), lines: new Room() });

function place(names: Name[], on = taken()) {
  for (const { dot } of names) on.dots.take(dot);
  return placeNames(names, on);
}

describe('placeNames', () => {
  it('puts a name below its dot', () => {
    const at = place([name('a', 0, 0)]).get('a')!;
    expect(at).toEqual({ x: -30, y: 10, width: 60, height: 16 });
  });

  it('never lets two names meet', () => {
    const names = Array.from({ length: 80 }, (_, i) => name(String(i), (i % 9) * 40, Math.floor(i / 9) * 34));
    const placed = [...place(names).values()];
    expect(placed.length).toBeGreaterThan(5);
    expect(placed.length).toBeLessThan(80);
    for (const [i, a] of placed.entries()) for (const b of placed.slice(i + 1)) expect(touches(a, b)).toBe(false);
  });

  it('serves the first ones first and looks for another side', () => {
    const placed = place([name('a', 0, 0), name('b', 30, 0)]);
    expect(placed.get('a')!.y).toBe(10);
    expect(placed.get('b')!.y).toBeLessThan(0);
  });

  it('shows a name that must be seen even without room', () => {
    const crowd = Array.from({ length: 25 }, (_, i) => name(String(i), (i % 5) * 18, Math.floor(i / 5) * 18));
    expect(place(crowd).has('12')).toBe(false);
    expect(place(crowd.map((one) => ({ ...one, must: one.id === '12' }))).has('12')).toBe(true);
  });

  it('keeps clear of what was there before', () => {
    const on = taken();
    on.texts.take({ x: -10, y: 14, width: 20, height: 20 });
    expect(place([name('a', 0, 0)], on).get('a')!.y).toBeLessThan(0);
  });

  it('keeps off lines when it can', () => {
    const lines = roomOf([curve({ x: 0, y: 10 }, { x: 0, y: 90 }, 0)]);
    const beside = (names: Name[]) => place(names, { ...taken(), lines }).get('a')!;
    expect(beside([name('a', 0, 0)]).y).toBeLessThan(0);
    // With dots on the other sides it is better on the line than missing.
    expect(beside([name('a', 0, 0), name('b', 0, -30), name('c', 40, 0), name('d', -40, 0)]).y).toBe(10);
  });

  it('lets the name of a hub cover dots but no other name', () => {
    const crowd = (bold: boolean) => Array.from({ length: 25 }, (_, i) => ({ ...name(String(i), (i % 5) * 18, Math.floor(i / 5) * 18), bold: bold && i === 12 }));
    expect(place(crowd(false)).has('12')).toBe(false);
    const placed = place(crowd(true).toSorted((a, b) => Number(b.bold) - Number(a.bold)));
    expect(placed.has('12')).toBe(true);
    for (const [id, box] of placed) if (id !== '12') expect(touches(box, placed.get('12')!)).toBe(false);
  });

  it('shows more when there is more room between the dots', () => {
    const at = (k: number) => place(Array.from({ length: 49 }, (_, i) => name(String(i), (i % 7) * 30 * k, Math.floor(i / 7) * 30 * k))).size;
    expect(at(2.5)).toBeGreaterThan(at(1));
    expect(at(2.5)).toBe(49);
  });
});

describe('slanted', () => {
  it('covers the label along its line', () => {
    const boxes = slanted({ x: 0, y: 0 }, Math.PI / 2, { width: 60, height: 12 });
    expect(boxes).toHaveLength(5);
    expect(Math.min(...boxes.map((b) => b.y))).toBeCloseTo(-30);
    expect(Math.max(...boxes.map((b) => b.y + b.height))).toBeCloseTo(30);
    for (const box of boxes) expect(box.x).toBeCloseTo(-6);
  });
});

describe('placeOn', () => {
  const line = curve({ x: 0, y: 0 }, { x: 200, y: 0 }, 0);
  const size = { width: 60, height: 14 };
  it('goes to the middle, or near it, or is left out', () => {
    const on = taken();
    expect(placeOn(line, size, on, false)).toEqual({ x: 100, y: 0, angle: 0 });
    on.dots.take({ x: 40, y: -10, width: 120, height: 20 });
    expect(placeOn(line, size, on, false)).toBeNull();
    expect(placeOn(line, size, on, true)).not.toBeNull();
    expect(placeOn(curve({ x: 0, y: 50 }, { x: 40, y: 50 }, 0), size, on, false)).toBeNull();
  });

  it('is never upside down', () => {
    const { angle } = placeOn(curve({ x: 200, y: 0 }, { x: 0, y: 40 }, 0), size, taken(), false)!;
    expect(Math.abs(angle)).toBeLessThan(Math.PI / 2);
  });
});

describe('placeTags', () => {
  it('moves labels along their lines until none covers another', () => {
    const size = { width: 90, height: 20 };
    // Three steep lines next to each other, as between two cards.
    const tags = [-26, 0, 26].map((aside) => ({ route: curve({ x: 0, y: 0 }, { x: 20, y: 160 }, aside), t: 0.5, ...size }));
    const boxes = placeTags(tags, []).map((at) => ({ x: at.x - 45, y: at.y - 10, ...size }));
    for (const [i, a] of boxes.entries()) for (const b of boxes.slice(i + 1)) expect(touches(a, b)).toBe(false);
  });

  it('keeps off cards, and stays in the middle when nothing is free', () => {
    const tag = { route: curve({ x: 0, y: 0 }, { x: 300, y: 0 }, 0), t: 0.5, width: 40, height: 20 };
    expect(placeTags([tag], [{ x: 130, y: -20, width: 40, height: 40 }])[0]!.x).not.toBe(150);
    expect(placeTags([tag], [{ x: -50, y: -50, width: 400, height: 100 }])).toEqual([{ x: 150, y: 0 }]);
  });
});

describe('Room', () => {
  it('sees what crosses its squares', () => {
    const room = new Room();
    const wide = { x: -200, y: 0, width: 400, height: 10 };
    room.take(wide);
    expect(room.free({ x: 150, y: 5, width: 10, height: 10 })).toBe(false);
    expect(room.free({ x: 150, y: 12, width: 10, height: 10 })).toBe(true);
    expect(room.free({ x: 0, y: 0, width: 5, height: 5 }, wide)).toBe(true);
  });
});
