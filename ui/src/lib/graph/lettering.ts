/** What is written on a graph and where, and the ways its lines take. */
import { nameOf } from './board/names';
import { type Box, type Point } from './board/view';
import type { Dot, Line } from './force';
import { placeNames, placeOn, Room, roomOf } from './labels';
import { curve, inCircle, trim, type Route } from './routes';

/** Cuts a text to at most this many pixels. */
export type Fit = (font: 'name' | 'middle' | 'label', text: string, most: number) => { text: string; width: number };

export interface Request {
  dots: Dot[];
  lines: Line[];
  /** Scale of the view. */
  k: number;
  /** The note under the pointer, and it with its neighbours. */
  over: string | null;
  near: ReadonlySet<string>;
  selected: string | null;
  fit: Fit;
  /** Sizes of the type in pixels. */
  text: number;
  small: number;
}

/** All of it for a view that begins at zero, so it stays right while the view only moves. */
export interface Lettering {
  ways: { line: Line; route: Route }[];
  names: { dot: Dot; text: string; at: Point }[];
  labels: { line: Line; text: string; at: Point & { angle: number } }[];
}

/** Room between lines that connect the same two notes. */
const SPACING = 22;
/** Names are cut after this many pixels, and after fewer where there is no room. */
const LONGEST = 150;
const SHORT = 76;
/** With this many connections a note explains the ones around it, so it needs its name. */
const HUB = 6;

/** Dots grow less than the space between them, which leaves room for names. */
export function dotScale(k: number): number {
  return Math.sqrt(k);
}

function wayOf(line: Line, k: number): Route | null {
  const [from, to] = [line.source, line.target].map(({ x, y }) => ({ x: x * k, y: y * k })) as [Point, Point];
  const scale = dotScale(k);
  const gap = line.edge.kind === 'relation' ? 5 : 3;
  return trim(curve(from, to, line.step * SPACING), inCircle(from, line.source.radius * scale + 3), inCircle(to, line.target.radius * scale + gap));
}

/** Names what is near the pointer or the middle first, then as much as there is room for. */
export function letter({ dots, lines, k, over, near, selected, fit, text, small }: Request): Lettering {
  const scale = dotScale(k);
  // From far away there is only room for the names near the middle.
  const reach = k < 0.4 ? 0 : k < 0.65 ? 1 : Infinity;
  const rank = ({ id, note }: Dot) => (id === over ? 0 : id === selected ? 1 : over && near.has(id) ? 2 : 3 + note.depth);

  const ways = lines.flatMap((line) => {
    const route = wayOf(line, k);
    return route ? { line, route } : [];
  });
  const taken = { texts: new Room(), dots: new Room(), lines: roomOf(ways.map((way) => way.route)) };
  const boxes = new Map<Dot, Box>();
  const held = new Map<Dot, number>();
  for (const end of lines.flatMap((line) => [line.source, line.target])) held.set(end, (held.get(end) ?? 0) + 1);
  for (const dot of dots) {
    const radius = dot.radius * scale;
    const box = { x: dot.x * k - radius, y: dot.y * k - radius, width: 2 * radius, height: 2 * radius };
    boxes.set(dot, box);
    taken.dots.take(box);
  }

  const names: Lettering['names'] = [];
  /** Places the names of a group and returns the dots that got none. */
  const name = (group: Dot[], most: number) => {
    const fitted = group.map((dot) => fit(dot.note.depth ? 'name' : 'middle', nameOf(dot.note), most));
    const places = placeNames(
      group.map((dot, i) => ({
        id: dot.id,
        dot: boxes.get(dot)!,
        width: fitted[i]!.width + 4,
        height: text * 1.25,
        bold: (held.get(dot) ?? 0) >= HUB,
        must: rank(dot) < 2,
      })),
      taken,
    );
    return group.filter((dot, i) => {
      const box = places.get(dot.id);
      if (box) names.push({ dot, text: fitted[i]!.text, at: { x: box.x + box.width / 2, y: box.y + box.height / 2 } });
      return !box;
    });
  };

  const first = dots.toSorted((a, b) => rank(a) - rank(b) || b.radius - a.radius);
  name(first.filter((dot) => rank(dot) < 2 || !dot.note.depth), LONGEST);

  // A name can go to any side of its dot, but a label only has its line.
  const nearest = (line: Line) => Math.min(rank(line.source), rank(line.target));
  const labels = ways
    .filter(({ line }) => line.edge.label)
    .sort((a, b) => nearest(a.line) - nearest(b.line))
    .flatMap(({ line, route }) => {
      const label = fit('label', line.edge.label, LONGEST);
      const at = placeOn(route, { width: label.width + 8, height: small * 1.3 }, taken, nearest(line) === 0);
      return at ? { line, text: label.text, at } : [];
    });

  const rest = name(first.filter((dot) => rank(dot) >= 2 && dot.note.depth && (rank(dot) === 2 || dot.note.depth <= reach)), LONGEST);
  // The beginning of a name is better than none.
  name(rest, SHORT);
  return { ways, names, labels };
}
