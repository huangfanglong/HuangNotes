/** The four markers. Notes store their number, counted from 1. */
export const MARKS = ['Green', 'Blue', 'Rose', 'Sand'] as const;

/**
 * The number of the marker nearest to a colour from elsewhere. White, black and
 * greys come along with copied text and mean nothing. crates/doc does the same
 * with imported files.
 */
export function nearestMark(red: number, green: number, blue: number): string | null {
  const max = Math.max(red, green, blue);
  const spread = max - Math.min(red, green, blue);
  if (max < 128 || spread < 16) return null;
  const sixth = max === red ? (green - blue) / spread : max === green ? 2 + (blue - red) / spread : 4 + (red - green) / spread;
  const hue = (sixth * 60 + 360) % 360;
  if (hue >= 20 && hue < 70) return '4';
  if (hue >= 70 && hue < 165) return '1';
  return hue >= 165 && hue < 265 ? '2' : '3';
}

/** The marker of a pasted element, by its number or by its background. */
export function markOf(element: HTMLElement): string | null {
  const own = element.dataset.color ?? '';
  if (/^[1-4]$/.test(own)) return own;
  const pen = document.createElement('canvas').getContext('2d');
  if (!pen || !element.style.backgroundColor) return null;
  // The canvas knows every way of writing a colour.
  pen.fillStyle = element.style.backgroundColor;
  const [, r, g, b] = /^#(..)(..)(..)$/.exec(pen.fillStyle) ?? [];
  return r && g && b ? nearestMark(parseInt(r, 16), parseInt(g, 16), parseInt(b, 16)) : null;
}
