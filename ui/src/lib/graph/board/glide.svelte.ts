import { tween } from './motion';
import type { Point } from './view';

/** Beyond this many a movement would only stutter. */
const MOST = 600;

/** Lets things move to where they belong instead of jumping there. */
export class Glide {
  /** Where everything is now. */
  at = $state.raw<ReadonlyMap<string, Point>>(new Map());
  #stop = () => {};

  /** `origin` tells where something new comes from. */
  to(goal: ReadonlyMap<string, Point>, still = false, origin?: (id: string) => Point | undefined): void {
    this.#stop();
    const from = new Map<string, Point>();
    let moving = 0;
    for (const [id, place] of goal) {
      const start = this.at.get(id) ?? origin?.(id) ?? place;
      from.set(id, start);
      if (start.x !== place.x || start.y !== place.y) moving++;
    }
    if (still || !moving || moving > MOST) {
      this.at = goal;
      return;
    }
    this.#stop = tween((t) => {
      if (t === 1) {
        this.at = goal;
        return;
      }
      const now = new Map<string, Point>();
      for (const [id, place] of goal) {
        const start = from.get(id)!;
        now.set(id, { x: start.x + (place.x - start.x) * t, y: start.y + (place.y - start.y) * t });
      }
      this.at = now;
    });
    // The first frame is still to come, and new things need a place until then.
    if (this.at !== goal) this.at = from;
  }

  /** Puts things somewhere else at once, as when they were dragged there. */
  carry(ids: ReadonlySet<string>, by: Point): void {
    this.#stop();
    const now = new Map(this.at);
    for (const id of ids) {
      const from = now.get(id);
      if (from) now.set(id, { x: from.x + by.x, y: from.y + by.y });
    }
    this.at = now;
  }
}
