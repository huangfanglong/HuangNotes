/** Measures text in the interface's own type before it is drawn. */
import { isWide, type Width } from './wrap';

/** Rises when a font arrives, for whatever was measured without it. */
export const fonts = $state({ loaded: 0 });

const inPage = typeof document !== 'undefined';

if (inPage) {
  // Vietnamese letters come in a file of their own, loaded when first used.
  document.fonts.addEventListener('loadingdone', () => fonts.loaded++);
}

/** What `--sans` falls back to, for pictures that can't use the app's fonts. */
export const PLAIN = "'Segoe UI', system-ui, 'Microsoft YaHei UI', 'PingFang SC', 'Noto Sans CJK SC', sans-serif";

export function token(name: string, at: Element = document.documentElement): string {
  return getComputedStyle(at).getPropertyValue(name).trim();
}

/** A size token in pixels. */
export function pixels(name: string): number {
  if (!inPage) return 14;
  return parseFloat(token(name)) * parseFloat(getComputedStyle(document.documentElement).fontSize);
}

let pen: CanvasRenderingContext2D | null = null;
let held = '';

/** Measures text of this weight and size in pixels. */
export function ruler(weight: number, size: number, family = inPage ? token('--sans') : PLAIN): Width {
  if (!inPage) return (text) => estimate(text) * size;
  const font = `${weight} ${size}px ${family}`;
  return (text) => {
    pen ??= document.createElement('canvas').getContext('2d')!;
    if (held !== font) pen.font = held = font;
    return pen.measureText(text).width;
  };
}

/** Without a page there is nothing to measure with. Close enough for tests. */
function estimate(text: string): number {
  let sum = 0;
  for (const c of text) sum += isWide(c) ? 1 : /\p{M}/u.test(c) ? 0 : /[\p{Lu}mw@]/u.test(c) ? 0.72 : /[ .,:;'!|ijlft]/.test(c) ? 0.28 : 0.54;
  return sum;
}
