import { describe, expect, it } from 'vitest';
import { LARGEST, SMALLEST, around, between, fit, reveal, spanning, toSurface, toWindow, touches, wheelScale, zoomAt } from './view';

const window = { width: 800, height: 600 };

describe('zoomAt', () => {
  it('keeps the surface under the pointer in place', () => {
    const view = { x: 37, y: -12, k: 0.8 };
    const at = { x: 210, y: 340 };
    const before = toSurface(view, at);
    const after = toSurface(zoomAt(view, at, 1.9), at);
    expect(after.x).toBeCloseTo(before.x);
    expect(after.y).toBeCloseTo(before.y);
  });

  it('stops at the limits without drifting', () => {
    const view = { x: 10, y: 20, k: LARGEST };
    expect(zoomAt(view, { x: 300, y: 200 }, 99)).toEqual(view);
    expect(zoomAt(view, { x: 0, y: 0 }, 0.0001).k).toBe(SMALLEST);
  });
});

describe('wheelScale', () => {
  it('takes even steps from a mouse wheel and fine ones from a pinch', () => {
    expect(wheelScale(100)).toBe(wheelScale(120));
    expect(wheelScale(100) * wheelScale(-100)).toBeCloseTo(1);
    expect(wheelScale(-2)).toBeGreaterThan(1);
    expect(wheelScale(-2)).toBeLessThan(1.03);
  });
});

describe('fit', () => {
  it('shows a large box whole and centred', () => {
    const box = { x: -2000, y: 100, width: 3000, height: 500 };
    const view = fit(box, window, 50);
    const [a, b] = [toWindow(view, box), toWindow(view, { x: 1000, y: 600 })];
    expect(a.x).toBeCloseTo(50);
    expect(b.x).toBeCloseTo(750);
    expect(a.y + b.y).toBeCloseTo(600);
  });

  it('does not blow up a small one', () => {
    expect(fit({ x: 0, y: 0, width: 10, height: 10 }, window)).toEqual({ x: 395, y: 295, k: 1 });
  });
});

describe('reveal', () => {
  const view = { x: 0, y: 0, k: 1 };
  it('leaves the view alone when the box can be seen', () => {
    expect(reveal(view, { x: 100, y: 100, width: 50, height: 20 }, window)).toBe(view);
  });
  it('moves by the shortest way', () => {
    expect(reveal(view, { x: 790, y: 100, width: 50, height: 20 }, window, 10)).toEqual({ x: -50, y: 0, k: 1 });
    expect(reveal(view, { x: 100, y: -30, width: 50, height: 20 }, window, 10)).toEqual({ x: 0, y: 40, k: 1 });
  });
  it('shows the beginning of what does not fit', () => {
    expect(reveal(view, { x: 300, y: 100, width: 2000, height: 20 }, window, 10).x).toBe(-290);
  });
});

describe('boxes', () => {
  it('go around several', () => {
    expect(around([{ x: 0, y: 0, width: 10, height: 10 }, { x: -5, y: 20, width: 5, height: 5 }])).toEqual({ x: -5, y: 0, width: 15, height: 25 });
    expect(around([])).toBeNull();
  });
  it('span two corners in any order', () => {
    expect(spanning({ x: 5, y: 9 }, { x: 1, y: 2 })).toEqual({ x: 1, y: 2, width: 4, height: 7 });
  });
  it('touch when nearer than the gap', () => {
    const [a, b] = [{ x: 0, y: 0, width: 10, height: 10 }, { x: 14, y: 0, width: 10, height: 10 }];
    expect(touches(a, b)).toBe(false);
    expect(touches(a, b, 5)).toBe(true);
  });
});

it('glides between views in a straight line', () => {
  const [from, to] = [{ x: 0, y: 0, k: 1 }, { x: 100, y: 50, k: 2 }];
  const p = { x: 30, y: 40 };
  const [a, half, b] = [toWindow(from, p), toWindow(between(from, to, 0.5), p), toWindow(to, p)];
  expect(half.x).toBeCloseTo((a.x + b.x) / 2);
  expect(half.y).toBeCloseTo((a.y + b.y) / 2);
});
