/** Finds what is under the pointer and where an arrow key leads. */
import type { Point } from './board/view';
import type { Way } from './board/ways';

interface Round extends Point {
  id: string;
  radius: number;
}

/** The dot at `p`, or the nearest of those that are almost there. Dots are drawn `scale` times as large. */
export function dotAt<T extends Round>(dots: T[], p: Point, slack: number, scale = 1): T | null {
  let best: T | null = null;
  let least = slack;
  for (const dot of dots) {
    const beyond = Math.hypot(dot.x - p.x, dot.y - p.y) - dot.radius * scale;
    if (beyond <= least) [best, least] = [dot, beyond];
  }
  return best;
}

const AHEAD: Record<Way, [number, number]> = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] };

/** The next thing in a direction. Straight ahead counts for more than near. */
export function towards<T extends Point>(all: T[], from: Point, way: Way): T | null {
  const [x, y] = AHEAD[way];
  let best: T | null = null;
  let least = Infinity;
  for (const one of all) {
    const ahead = (one.x - from.x) * x + (one.y - from.y) * y;
    const aside = Math.abs((one.x - from.x) * y) + Math.abs((one.y - from.y) * x);
    if (one === from || ahead <= 0 || aside > 2 * ahead) continue;
    const far = ahead + 2 * aside;
    if (far < least) [best, least] = [one, far];
  }
  return best;
}
