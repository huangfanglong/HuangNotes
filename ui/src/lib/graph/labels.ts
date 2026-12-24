/** Finds room for names and labels, so that they don't cover each other. */
import { clamp, touches, type Box, type Point, type Size } from './board/view';
import { angleAt, pointAt, type Route } from './routes';

const CELL = 72;

/** Boxes that are taken, sorted into squares so that few have to be compared. */
export class Room {
  #cells = new Map<string, Box[]>();

  #each(box: Box, run: (key: string) => boolean | void): boolean {
    for (let x = Math.floor(box.x / CELL); x <= Math.floor((box.x + box.width) / CELL); x++) {
      for (let y = Math.floor(box.y / CELL); y <= Math.floor((box.y + box.height) / CELL); y++) {
        if (run(`${x} ${y}`)) return true;
      }
    }
    return false;
  }

  take(box: Box): void {
    this.#each(box, (key) => {
      const cell = this.#cells.get(key);
      if (cell) cell.push(box);
      else this.#cells.set(key, [box]);
    });
  }

  /** True if nothing is there but what belongs to `own`. */
  free(box: Box, own?: Box): boolean {
    return !this.#each(box, (key) => this.#cells.get(key)?.some((other) => other !== own && touches(other, box)));
  }
}

/** The room that lines take up, which names should keep off when they can. */
export function roomOf(routes: Route[]): Room {
  const room = new Room();
  for (const route of routes) {
    const steps = Math.ceil(Math.hypot(route.to.x - route.from.x, route.to.y - route.from.y) / 12);
    for (let i = 0; i <= steps; i++) {
      const { x, y } = pointAt(route, i / steps);
      room.take({ x: x - 1, y: y - 1, width: 2, height: 2 });
    }
  }
  return room;
}

/** What is on a graph already, by how much it matters to stay off it. */
export interface Taken {
  texts: Room;
  dots: Room;
  lines: Room;
}

export interface Name extends Size {
  id: string;
  /** The box of the dot it belongs to, which has been taken before. */
  dot: Box;
  /** May cover dots, as the name of a note that many hang on. */
  bold: boolean;
  /** Shown even where there is no room. */
  must: boolean;
}

/** Places names around their dots, the first ones first. Those without room are left out. */
export function placeNames(names: Name[], { texts, dots, lines }: Taken): Map<string, Box> {
  const out = new Map<string, Box>();
  for (const { id, dot, width, height, bold, must } of names) {
    const [x, y] = [dot.x + dot.width / 2, dot.y + dot.height / 2];
    const all = [
      { x: x - width / 2, y: dot.y + dot.height + 2 },
      { x: x - width / 2, y: dot.y - 2 - height },
      { x: dot.x + dot.width + 5, y: y - height / 2 },
      { x: dot.x - 5 - width, y: y - height / 2 },
    ].map((at) => ({ ...at, width, height }));
    const legible = all.filter((box) => texts.free(box));
    const free = legible.filter((box) => dots.free(box, dot));
    const spot = free.find((box) => lines.free(box)) ?? free[0] ?? (bold || must ? legible[0] : undefined) ?? (must ? all[0] : undefined);
    if (!spot) continue;
    texts.take(spot);
    out.set(id, spot);
  }
  return out;
}

/** The small boxes that a slanted label covers. */
export function slanted(at: Point, angle: number, { width, height }: Size): Box[] {
  const parts = Math.max(1, Math.ceil(width / height));
  return Array.from({ length: parts }, (_, i) => {
    const along = ((i + 0.5) / parts - 0.5) * width;
    return { x: at.x + along * Math.cos(angle) - height / 2, y: at.y + along * Math.sin(angle) - height / 2, width: height, height };
  });
}

/** Where a label goes along its line: in the middle, or near it where that is taken. */
export function placeOn(route: Route, size: Size, { texts, dots }: Taken, must: boolean): (Point & { angle: number }) | null {
  const spot = (t: number) => {
    const angle = angleAt(route, t);
    // Never upside down.
    return { ...pointAt(route, t), angle: Math.abs(angle) > Math.PI / 2 ? angle - Math.PI * Math.sign(angle) : angle };
  };
  const length = Math.hypot(route.to.x - route.from.x, route.to.y - route.from.y);
  if (length > size.width + 8) {
    for (const at of [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74].map(spot)) {
      const boxes = slanted(at, at.angle, size);
      if (!boxes.every((box) => texts.free(box) && dots.free(box))) continue;
      for (const box of boxes) texts.take(box);
      return at;
    }
  }
  return must ? spot(0.5) : null;
}

/** A level label whose middle should be at `t` along a line. */
export interface Tag extends Size {
  route: Route;
  t: number;
}

/** Places level labels on their lines, moved along until they are clear of each other. */
export function placeTags(tags: Tag[], taken: Box[]): Point[] {
  const room = new Room();
  for (const box of taken) room.take(box);
  return tags.map(({ route, t, width, height }) => {
    const box = (at: Point) => ({ x: at.x - width / 2, y: at.y - height / 2, width, height });
    let best = pointAt(route, t);
    for (let i = 0; i < 13; i++) {
      // By turns to one side and the other, further away each time.
      const at = pointAt(route, clamp(t + Math.ceil(i / 2) * (i % 2 ? 0.06 : -0.06), 0.08, 0.92));
      if (!room.free(box(at))) continue;
      best = at;
      break;
    }
    room.take(box(best));
    return best;
  });
}
