/** How a text is set. What a note leaves open comes from a note above it or from the settings. */
import { faceCss, faceScale, readFace, type Face } from './faces';

export interface Look {
  face: Face;
  /** Size of the letters in pixels. */
  size: number;
  /** Height of a line in sizes. */
  leading: number;
  /** Characters in a line, or `full` for a text as wide as its page. */
  measure: number | 'full';
  /** How a paragraph is told from the one before. */
  paragraphs: 'indent' | 'space';
  justify: boolean;
  /** Words that aren't in a dictionary are marked. */
  spelling: boolean;
}

/** What a note has chosen for itself. */
export interface OwnLook extends Partial<Look> {
  /** Also for the notes inside. For a book that goes without saying. */
  inside?: boolean;
}

/** Smallest, largest and step. A line can have more characters than any window holds. */
export const RANGES = { size: [13, 32, 1], leading: [1.3, 2.2, 0.05], measure: [45, 1000, 1] } as const;

/** What can be used of text settings that may come from another device. */
export function readLook(value: unknown): OwnLook {
  const given = (value ?? {}) as Record<string, unknown>;
  const out: OwnLook = {};
  const face = readFace(given.face);
  if (face) out.face = face;
  for (const name of ['size', 'leading', 'measure'] as const) {
    const [min, max] = RANGES[name];
    const number = given[name];
    if (typeof number === 'number' && Number.isFinite(number)) out[name] = Math.max(min, Math.min(max, number));
  }
  if (given.measure === 'full') out.measure = 'full';
  if (given.paragraphs === 'indent' || given.paragraphs === 'space') out.paragraphs = given.paragraphs;
  for (const name of ['justify', 'spelling', 'inside'] as const) if (typeof given[name] === 'boolean') out[name] = given[name];
  return out;
}

/** What styles/manuscript.css goes by. */
export function lookVars({ face, size, leading, measure }: Look): [string, string][] {
  return [
    ['--face', faceCss(face)],
    ['--text-size', `${Math.round(size * faceScale(face) * 100) / 100}px`],
    ['--leading', String(leading)],
    // Far too many for a page, so that only its edges count.
    ['--measure', measure === 'full' ? '9999' : String(measure)],
  ];
}

/** The same for a `style` attribute. */
export const lookStyle = (look: Look): string => lookVars(look).map(([name, value]) => `${name}: ${value}`).join('; ');

/** What a text can take of a page this wide, in pixels. The numbers are those of styles/manuscript.css. */
const room = (page: number): number => page - 2 * Math.max(28, Math.min(64, page * 0.05));
const letter = ({ face, size }: Look): number => 0.468 * size * faceScale(face);

/** The characters in a line that goes from edge to edge of a page. */
export const widest = (page: number, look: Look): number => Math.floor(room(page) / letter(look));

/** How wide a text is on a page, in pixels. */
export const textWidth = (page: number, look: Look): number =>
  Math.min(look.measure === 'full' ? Infinity : look.measure * letter(look), room(page));

/** What makes a text this wide. The numbers end where the page does. */
export function measureFor(width: number, page: number, look: Look): Look['measure'] {
  const characters = width / letter(look);
  return characters >= widest(page, look) ? 'full' : Math.max(RANGES.measure[0], characters);
}
