/** How large cards and free texts are, known before they are drawn. */
import { pixels, ruler } from './board/type.svelte';
import type { Size } from './board/view';
import { wrap } from './board/wrap';

export const CARD = 168;
export const PICTURE = 104;
export const PAD = { x: 12, y: 9 };
/** Room for the icon in front of a title. */
const ICON = 23;
export const TEXT = { size: '--t-4', weight: 600, x: 8, y: 4 };
export const TITLE = { size: '--t-3', weight: 540 };
const LEADING = 1.35;
const MOST_LINES = 3;
const WIDEST = 300;
export const LABEL = { size: '--t-2', line: 20, widest: 190, x: 6 };

export interface Setting extends Size {
  lines: string[];
  /** Height of a line. */
  line: number;
}

export interface Typesetting {
  card: (title: string, icon: boolean, picture: boolean) => Setting;
  text: (text: string) => Setting;
  /** The label of a relation. */
  label: (text: string) => Size;
}

export function typesetting(): Typesetting {
  const [title, text] = [TITLE, TEXT].map(({ size, weight }) => {
    const px = pixels(size);
    return { width: ruler(weight, px), line: Math.round(px * LEADING) };
  }) as [{ width: (text: string) => number; line: number }, { width: (text: string) => number; line: number }];

  const label = ruler(400, pixels(LABEL.size));

  return {
    label: (words) => ({ width: words ? Math.min(LABEL.widest, Math.ceil(label(words)) + 1 + 2 * LABEL.x) : 16, height: words ? LABEL.line : 16 }),
    card(name, icon, picture) {
      const room = CARD - 2 * PAD.x - (icon ? ICON : 0);
      let lines = wrap(name, room, title.width);
      if (lines.length > MOST_LINES) {
        let last = lines[MOST_LINES - 1]!;
        while (last && title.width(`${last}…`) > room) last = last.slice(0, -1);
        lines = [...lines.slice(0, MOST_LINES - 1), `${last.trimEnd()}…`];
      }
      return { lines, line: title.line, width: CARD, height: 2 * PAD.y + lines.length * title.line + (picture ? PICTURE : 0) };
    },
    text(words) {
      const lines = wrap(words, WIDEST, text.width);
      const width = Math.max(20, Math.ceil(Math.max(...lines.map(text.width))) + 2) + 2 * TEXT.x;
      return { lines, line: text.line, width, height: lines.length * text.line + 2 * TEXT.y };
    },
  };
}
