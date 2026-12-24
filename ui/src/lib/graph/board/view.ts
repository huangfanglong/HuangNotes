/** Geometry of a surface that is moved and scaled behind a window. */

export interface Point {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

export interface Box extends Point, Size {}

/** The point `p` of the surface appears in the window at `p * k + (x, y)`. */
export interface View extends Point {
  k: number;
}

export const SMALLEST = 0.1;
export const LARGEST = 4;

export function clamp(n: number, low: number, high: number): number {
  return Math.min(high, Math.max(low, n));
}

export function toWindow(view: View, p: Point): Point {
  return { x: p.x * view.k + view.x, y: p.y * view.k + view.y };
}

export function toSurface(view: View, p: Point): Point {
  return { x: (p.x - view.x) / view.k, y: (p.y - view.y) / view.k };
}

/** Scales to `k` while the surface under `at` stays where it is. */
export function zoomAt(view: View, at: Point, k: number): View {
  const next = clamp(k, SMALLEST, LARGEST);
  const by = next / view.k;
  return { x: at.x - (at.x - view.x) * by, y: at.y - (at.y - view.y) * by, k: next };
}

/**
 * How much one wheel event scales. A mouse sends about 100 for a notch and a
 * pinch on a trackpad a stream of small numbers; both should feel the same.
 */
export function wheelScale(delta: number): number {
  return Math.exp(-clamp(delta, -24, 24) * 0.0095);
}

/** The view that puts `p` in the middle of the window. */
export function centreOn(p: Point, window: Size, k: number): View {
  return { x: window.width / 2 - p.x * k, y: window.height / 2 - p.y * k, k };
}

/** Shows all of the box, no larger than `largest`. */
export function fit(box: Box, window: Size, margin = 48, largest = 1): View {
  const room = (length: number) => Math.max(1, length - 2 * margin);
  const k = Math.min(room(window.width) / Math.max(1, box.width), room(window.height) / Math.max(1, box.height));
  return centreOn(middle(box), window, clamp(k, SMALLEST, largest));
}

/** Moves as little as it takes to bring the box into the window. */
export function reveal(view: View, box: Box, window: Size, margin = 32): View {
  const shift = (at: number, length: number, room: number) => {
    const [start, end] = [at, at + length];
    // Something larger than the window shows its beginning.
    if (start < margin || length > room - 2 * margin) return margin - start;
    return end > room - margin ? room - margin - end : 0;
  };
  const at = toWindow(view, box);
  const x = shift(at.x, box.width * view.k, window.width);
  const y = shift(at.y, box.height * view.k, window.height);
  return x || y ? { x: view.x + x, y: view.y + y, k: view.k } : view;
}

/** Part of the way from one view to another. Every point moves in a straight line. */
export function between(from: View, to: View, t: number): View {
  const mix = (a: number, b: number) => a + (b - a) * t;
  return { x: mix(from.x, to.x), y: mix(from.y, to.y), k: mix(from.k, to.k) };
}

export function middle(box: Box): Point {
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

export function holds(box: Box, p: Point, slack = 0): boolean {
  return p.x >= box.x - slack && p.x <= box.x + box.width + slack && p.y >= box.y - slack && p.y <= box.y + box.height + slack;
}

export function touches(a: Box, b: Box, gap = 0): boolean {
  return a.x < b.x + b.width + gap && b.x < a.x + a.width + gap && a.y < b.y + b.height + gap && b.y < a.y + a.height + gap;
}

/** The box between two corners, in whichever order they come. */
export function spanning(a: Point, b: Point): Box {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(a.x - b.x), height: Math.abs(a.y - b.y) };
}

/** The smallest box around all of them. */
export function around(boxes: Iterable<Box>): Box | null {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const box of boxes) {
    left = Math.min(left, box.x);
    top = Math.min(top, box.y);
    right = Math.max(right, box.x + box.width);
    bottom = Math.max(bottom, box.y + box.height);
  }
  return left <= right ? { x: left, y: top, width: right - left, height: bottom - top } : null;
}
