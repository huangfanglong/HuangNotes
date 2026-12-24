/** The ways lines take between notes, so that several between the same two stay apart. */
import { clamp, type Box, type Point } from './board/view';

/** A curve from one point to another that is pulled towards `via`. */
export interface Route {
  from: Point;
  via: Point;
  to: Point;
}

/**
 * How far each line keeps from the straight way, in steps. The first, third and
 * fifth of the lines between two notes get -1, 0 and 1. A line that runs the
 * other way sees left and right swapped, which the sign makes up for.
 */
export function fan(lines: { from: string; to: string }[]): number[] {
  const groups = new Map<string, number[]>();
  for (const [i, { from, to }] of lines.entries()) {
    const key = from < to ? `${from} ${to}` : `${to} ${from}`;
    groups.set(key, [...(groups.get(key) ?? []), i]);
  }
  const out = lines.map(() => 0);
  for (const group of groups.values()) {
    for (const [at, i] of group.entries()) {
      const { from, to } = lines[i]!;
      const step = at - (group.length - 1) / 2;
      out[i] = from < to || !step ? step : -step;
    }
  }
  return out;
}

/** A curve whose middle is `aside` away from the straight line, to its left. */
export function curve(from: Point, to: Point, aside: number): Route {
  const [dx, dy] = [to.x - from.x, to.y - from.y];
  const length = Math.hypot(dx, dy) || 1;
  // The middle of a curve is half as far out as the point that pulls it.
  const pull = (2 * aside) / length;
  return { from, via: { x: (from.x + to.x) / 2 + dy * pull, y: (from.y + to.y) / 2 - dx * pull }, to };
}

export function pointAt({ from, via, to }: Route, t: number): Point {
  const [a, b, c] = [(1 - t) ** 2, 2 * t * (1 - t), t ** 2];
  return { x: a * from.x + b * via.x + c * to.x, y: a * from.y + b * via.y + c * to.y };
}

/** The direction of the curve at `t`, as an angle. */
export function angleAt({ from, via, to }: Route, t: number): number {
  const x = (1 - t) * (via.x - from.x) + t * (to.x - via.x);
  const y = (1 - t) * (via.y - from.y) + t * (to.y - via.y);
  return Math.atan2(y, x);
}

/** The part of a curve between `t0` and `t1`, which is a curve of the same kind. */
function part(route: Route, t0: number, t1: number): Route {
  const { from, via, to } = route;
  const blend = (axis: 'x' | 'y') =>
    (1 - t0) * (1 - t1) * from[axis] + (t0 * (1 - t1) + t1 * (1 - t0)) * via[axis] + t0 * t1 * to[axis];
  return { from: pointAt(route, t0), via: { x: blend('x'), y: blend('y') }, to: pointAt(route, t1) };
}

/** Where along the curve it leaves a shape that it starts in. */
function exit(route: Route, inside: (p: Point) => boolean): number {
  let [low, high] = [0, 1];
  // Coarse steps first: a curve can touch the shape again further on.
  for (let i = 1; i <= 20; i++) {
    if (!inside(pointAt(route, i / 20))) {
      [low, high] = [(i - 1) / 20, i / 20];
      break;
    }
    low = i / 20;
  }
  for (let i = 0; i < 12; i++) {
    const half = (low + high) / 2;
    if (inside(pointAt(route, half))) low = half;
    else high = half;
  }
  return high;
}

/** Cuts off what lies inside the shapes at both ends. Null if nothing is left. */
export function trim(route: Route, atStart: (p: Point) => boolean, atEnd: (p: Point) => boolean): Route | null {
  const start = exit(route, atStart);
  const end = 1 - exit({ from: route.to, via: route.via, to: route.from }, atEnd);
  return end - start > 0.02 ? part(route, start, end) : null;
}

export function inCircle(centre: Point, radius: number): (p: Point) => boolean {
  return (p) => Math.hypot(p.x - centre.x, p.y - centre.y) < radius;
}

export function inBox(box: Box, gap: number): (p: Point) => boolean {
  return (p) => p.x > box.x - gap && p.x < box.x + box.width + gap && p.y > box.y - gap && p.y < box.y + box.height + gap;
}

/** The three corners of an arrow whose tip is where the curve ends. */
export function arrow(route: Route, length: number): [Point, Point, Point] {
  const angle = angleAt(route, 1);
  const corner = (turn: number) => ({
    x: route.to.x - length * Math.cos(angle + turn),
    y: route.to.y - length * Math.sin(angle + turn),
  });
  return [route.to, corner(0.42), corner(-0.42)];
}

export function pathOf({ from, via, to }: Route): string {
  const at = (p: Point) => `${Math.round(p.x * 10) / 10} ${Math.round(p.y * 10) / 10}`;
  return `M${at(from)}Q${at(via)} ${at(to)}`;
}

/**
 * Where along the curve a level label goes. Side by side, the labels of lines
 * that run across are above each other anyway. On upright lines they would be
 * next to each other and overlap, so there they also move up and down.
 */
export function labelAt({ from, to }: Route, step: number, spacing: number, height: number): number {
  const [dx, dy] = [to.x - from.x, to.y - from.y];
  const length = Math.hypot(dx, dy);
  const missing = height - (spacing * Math.abs(dx)) / length;
  if (!step || !length || missing <= 0 || Math.abs(dy) < 0.2 * length) return 0.5;
  // The way the curve itself moves its middle, so that both add up.
  const down = dx ? -Math.sign(step * dx) : Math.sign(step * dy);
  return clamp(0.5 + (down * Math.abs(step) * missing) / dy, 0.12, 0.88);
}
