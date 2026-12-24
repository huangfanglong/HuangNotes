import { describe, expect, it } from 'vitest';
import { angleAt, arrow, curve, fan, inBox, inCircle, labelAt, pathOf, pointAt, trim } from './routes';

const SPACING = 24;

describe('fan', () => {
  it('leaves a single line straight', () => {
    expect(fan([{ from: 'a', to: 'b' }, { from: 'b', to: 'c' }])).toEqual([0, 0]);
  });

  it('spreads lines between the same two notes, whichever way they run', () => {
    const lines = [{ from: 'a', to: 'b' }, { from: 'b', to: 'a' }, { from: 'a', to: 'b' }];
    const ends = { a: { x: 0, y: 0 }, b: { x: 300, y: 0 } };
    const steps = fan(lines);
    const middles = lines.map(({ from, to }, i) => pointAt(curve(ends[from as 'a'], ends[to as 'b'], steps[i]! * SPACING), 0.5).y);
    expect(middles.sort((a, b) => a - b)).toEqual([-SPACING, 0, SPACING].map((y) => expect.closeTo(y)));
  });

  it('keeps two lines clear of each other', () => {
    expect(fan([{ from: 'a', to: 'b' }, { from: 'a', to: 'b' }])).toEqual([-0.5, 0.5]);
    expect(fan([{ from: 'a', to: 'b' }, { from: 'b', to: 'a' }])).toEqual([-0.5, -0.5]);
  });
});

describe('a curve', () => {
  it('is as far aside in the middle as asked', () => {
    const route = curve({ x: 0, y: 0 }, { x: 100, y: 0 }, 20);
    expect(pointAt(route, 0.5)).toEqual({ x: 50, y: -20 });
    expect(angleAt(route, 0.5)).toBeCloseTo(0);
    expect(pathOf(route)).toBe('M0 0Q50 -40 100 0');
  });

  it('is cut at the edges of circles and boxes', () => {
    const [a, b] = [{ x: 0, y: 0 }, { x: 200, y: 0 }];
    const round = trim(curve(a, b, 0), inCircle(a, 10), inCircle(b, 25))!;
    expect(round.from.x).toBeCloseTo(10, 0);
    expect(round.to.x).toBeCloseTo(175, 0);

    const bent = curve(a, { x: 300, y: 160 }, 30);
    const [from, to] = [{ x: -40, y: -20, width: 80, height: 40 }, { x: 260, y: 140, width: 80, height: 40 }];
    const square = trim(bent, inBox(from, 4), inBox(to, 6))!;
    expect(inBox(from, 3.5)(square.from)).toBe(false);
    expect(inBox(from, 5)(square.from)).toBe(true);
    expect(inBox(to, 5.5)(square.to)).toBe(false);
    expect(inBox(to, 7)(square.to)).toBe(true);
    // What is left is still the same curve.
    const [p, away] = [pointAt(square, 0.3), (t: number) => Math.hypot(pointAt(bent, t).x - p.x, pointAt(bent, t).y - p.y)];
    expect(Math.min(...Array.from({ length: 1001 }, (_, i) => away(i / 1000)))).toBeLessThan(0.3);
  });

  it('is gone when the shapes overlap', () => {
    const [a, b] = [{ x: 0, y: 0 }, { x: 20, y: 0 }];
    expect(trim(curve(a, b, 0), inCircle(a, 15), inCircle(b, 15))).toBeNull();
    expect(trim(curve(a, a, 0), inCircle(a, 15), inCircle(a, 15))).toBeNull();
  });

  it('ends in an arrow that points along it', () => {
    const [tip, left, right] = arrow(curve({ x: 0, y: 0 }, { x: 0, y: 50 }, 0), 10);
    expect(tip).toEqual({ x: 0, y: 50 });
    expect(left.y).toBeCloseTo(right.y);
    expect(left.y).toBeLessThan(45);
    expect(left.x + right.x).toBeCloseTo(0);
  });
});

describe('labelAt', () => {
  const places = (dx: number, dy: number) => {
    const lines = [{ from: 'a', to: 'b' }, { from: 'b', to: 'a' }, { from: 'a', to: 'b' }];
    const ends = { a: { x: 0, y: 0 }, b: { x: dx, y: dy } };
    return fan(lines).map((step, i) => {
      const route = curve(ends[lines[i]!.from as 'a'], ends[lines[i]!.to as 'b'], step * SPACING);
      return pointAt(route, labelAt(route, step, SPACING, 22));
    });
  };

  it.each([
    [300, 0],
    [0, 300],
    [0, -300],
    [160, 260],
    [-160, 260],
    [260, -90],
  ])('keeps labels above each other on lines towards %i, %i', (dx, dy) => {
    const heights = places(dx, dy).map((p) => p.y).sort((a, b) => a - b);
    expect(heights[1]! - heights[0]!).toBeGreaterThan(17);
    expect(heights[2]! - heights[1]!).toBeGreaterThan(17);
  });

  it('puts a single label in the middle', () => {
    expect(labelAt(curve({ x: 0, y: 0 }, { x: 0, y: 90 }, 0), 0, SPACING, 22)).toBe(0.5);
  });
});
