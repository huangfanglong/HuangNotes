/**
 * Breaks text into lines the way a browser would. The boxes on a map are laid
 * out before they are drawn, and an SVG doesn't wrap text at all.
 */

export type Width = (text: string) => number;

/** Han, Kana, Hangul and full-width signs. A line may break between any two. */
const WIDE = /[\u2E80-\u9FFF\uA000-\uA4CF\uAC00-\uD7AF\uF900-\uFAFF\uFE30-\uFE4F\uFF00-\uFFEF\u{20000}-\u{3FFFF}]/u;
const NOT_FIRST = new Set('、。，．,.!！?？:：;；)）]］}｝」』】》〉〕…‥・ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ%％”’〜～\u3099\u309A');
const NOT_LAST = new Set('(（[［{｛「『【《〈〔“‘');
/** Spaces a line may break after, so none of the no-break kind. */
const SPACE = /[ \t\u2000-\u2006\u2008-\u200A\u3000]/;
const HYPHEN = /[\p{L}\p{N}][-‐–—]$/u;
const LETTER = /\p{L}/u;

export function isWide(character: string): boolean {
  return WIDE.test(character);
}

function mayBreak(before: string, last: string, next: string): boolean {
  if (SPACE.test(next)) return false;
  if (SPACE.test(last)) return true;
  if (WIDE.test(last) || WIDE.test(next)) return !NOT_FIRST.has(next) && !NOT_LAST.has(last);
  return HYPHEN.test(before) && LETTER.test(next);
}

/** The parts of a line that have to stay together, each with the space after it. */
function pieces(line: string): string[] {
  const out: string[] = [];
  let piece = '';
  let last = '';
  for (const next of line) {
    if (piece && mayBreak(piece, last, next)) {
      out.push(piece);
      piece = '';
    }
    piece += next;
    last = next;
  }
  if (piece) out.push(piece);
  return out;
}

const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

/** How many characters fit, at least one. Accents stay on their letters. */
function fitting(text: string, room: number, width: Width): number {
  let end = 0;
  for (const { index, segment } of graphemes.segment(text)) {
    const next = index + segment.length;
    if (end && width(text.slice(0, next)) > room) break;
    end = next;
  }
  return end;
}

function wrapLine(line: string, room: number, width: Width): string[] {
  if (width(line.trimEnd()) <= room) return [line];
  const out: string[] = [];
  let now = '';
  for (const piece of pieces(line)) {
    if (width((now + piece).trimEnd()) <= room) {
      now += piece;
      continue;
    }
    if (now) out.push(now.trimEnd());
    now = piece;
    while (width(now.trimEnd()) > room) {
      const cut = fitting(now, room, width);
      out.push(now.slice(0, cut));
      now = now.slice(cut);
    }
  }
  if (now) out.push(now);
  return out;
}

/** Lines no wider than `room`. */
export function wrap(text: string, room: number, width: Width): string[] {
  return text.split('\n').flatMap((line) => wrapLine(line, room, width));
}

/** Like `wrap`, but the lines come out about equally long. */
export function balance(text: string, room: number, width: Width): string[] {
  let best = wrap(text, room, width);
  if (best.length < 2 || best.length > 6) return best;
  const widest = Math.max(...text.split('\n').flatMap(pieces).map((piece) => width(piece.trimEnd())));
  // Narrower than its longest word, the text would be cut inside that word.
  let low = Math.min(room, Math.max(room / 2, widest));
  let high = room;
  while (high - low > 3) {
    const half = (low + high) / 2;
    const lines = wrap(text, half, width);
    if (lines.length === best.length) {
      best = lines;
      high = half;
    } else {
      low = half;
    }
  }
  return best;
}
