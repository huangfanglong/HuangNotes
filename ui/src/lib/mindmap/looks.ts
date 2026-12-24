/** How topics are set at each depth, and how large that makes them. */
import { pixels, ruler } from '../graph/board/type.svelte';
import type { Size } from '../graph/board/view';
import { balance, wrap } from '../graph/board/wrap';

export interface Look {
  /** Size token. */
  size: string;
  weight: number;
  leading: number;
  /** Room around the text. */
  x: number;
  y: number;
}

const LOOKS: Look[] = [
  { size: '--t-5', weight: 640, leading: 1.3, x: 20, y: 12 },
  { size: '--t-4', weight: 560, leading: 1.35, x: 13, y: 7 },
  { size: '--t-3', weight: 400, leading: 1.42, x: 8, y: 4 },
];

export function look(depth: number): Look {
  return LOOKS[Math.min(depth, LOOKS.length - 1)]!;
}

/** Shown in the root while it has no text. */
const UNNAMED = 'Central topic';
/** Room for the sign of a linked note, after the text. */
export const SIGN = 22;
const WIDEST = 260;
/** An empty topic still has to be seen. */
const EMPTY = 28;

export interface Setting extends Size {
  lines: string[];
  /** Height of a line. */
  line: number;
}

export interface Text {
  text: string;
  linked: boolean;
  /** While it is written, the lines break where the field breaks them. */
  open?: boolean;
}

/** Sets topics in the app's type, or in a font family that is given. */
export function typesetter(family?: string): (text: Text, depth: number) => Setting {
  const fonts = LOOKS.map(({ size, weight }) => {
    const px = pixels(size);
    return { px, width: ruler(weight, px, family) };
  });
  const known = new Map<string, Setting>();
  return ({ text, linked, open = false }, depth) => {
    const level = Math.min(depth, LOOKS.length - 1);
    const key = `${level}${Number(linked)}${Number(open)}${text}`;
    const before = known.get(key);
    if (before) return before;
    const { x, y, leading } = LOOKS[level]!;
    const { px, width } = fonts[level]!;
    const shown = text || (level ? '' : UNNAMED);
    const room = WIDEST - 2 * x - (linked ? SIGN : 0);
    const lines = (open ? wrap : balance)(shown, room, width);
    const line = Math.round(px * leading);
    const set = {
      lines,
      line,
      // One more pixel, because browsers round text up here and there.
      width: (shown ? Math.ceil(Math.max(...lines.map(width))) + 1 : EMPTY) + 2 * x + (linked ? SIGN : 0),
      height: Math.max(1, lines.length) * line + 2 * y,
    };
    known.set(key, set);
    return set;
  };
}
