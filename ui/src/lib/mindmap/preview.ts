import { PLAIN } from '../graph/board/type.svelte';
import { shape } from '../icons';
import type { DocNode } from '../types';
import { arrange, branch, inner, outer } from './layout';
import { look, SIGN, typesetter } from './looks';
import { readMindmap } from './model';

const MARGIN = 6;

function escaped(text: string): string {
  return text
    .replace(/[^\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]/gu, '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

/**
 * The map as a picture of its own, in one colour. It brings no styles along and
 * names only fonts that are on the device, because an SVG in an image can't use
 * those of the page.
 */
export function mindmapPreview(content: DocNode): string {
  const root = readMindmap(content);
  const set = typesetter(PLAIN);
  const setting = (id: string) => {
    const { topic, depth } = map.byId.get(id)!;
    return set({ text: topic.text, linked: !!topic.note }, depth);
  };
  const map = arrange(root, (topic, depth) => set({ text: topic.text, linked: !!topic.note }, depth));

  const branches = map.topics.flatMap((one) => {
    if (!one.parent) return [];
    const parent = map.byId.get(one.parent)!;
    return branch(outer(parent, one.side!), inner(one, one.side!), parent.depth);
  });

  const topics = map.topics.map((one) => {
    const { topic, depth, x, y, width, height, side, hidden } = one;
    const { size: _, weight, y: above, x: aside } = look(depth);
    const { lines, line } = setting(one.id);
    const px = line / look(depth).leading;
    const parts: string[] = [];
    if (depth < 2 || topic.color) {
      const fill = topic.color ? 0.13 : depth ? 0.06 : 0;
      parts.push(`<rect x="${x}" y="${y}" width="${width}" height="${height}" rx="4" fill="currentColor" fill-opacity="${fill}"${depth ? '' : ' stroke="currentColor" stroke-width="1.5"'}/>`);
    }
    // Letters stand about a third of their size below the middle of a line.
    const baseline = y + above + line / 2 + px * 0.35;
    const spans = lines.map((text, i) => `<tspan x="${x + aside}" y="${Math.round((baseline + i * line) * 10) / 10}">${escaped(text)}</tspan>`);
    const quiet = topic.text ? '' : ' opacity="0.5"';
    parts.push(`<text font-size="${Math.round(px * 10) / 10}" font-weight="${weight}"${quiet}>${spans.join('')}</text>`);
    if (topic.note) parts.push(`<g transform="translate(${x + width - aside - SIGN + 7} ${y + height / 2 - 7}) scale(0.055)" opacity="0.7">${shape('link-simple')}</g>`);
    if (hidden) {
      const at = outer(one, side ?? 'right');
      parts.push(`<text x="${at.x + (side === 'left' ? -6 : 6)}" y="${at.y + 4}" font-size="12" opacity="0.65"${side === 'left' ? ' text-anchor="end"' : ''}>+${hidden}</text>`);
    }
    return parts.join('');
  });

  const { x, y, width, height } = map.bounds;
  // Counts of folded topics stand outside of them.
  const beside = map.topics.some((one) => one.hidden) ? 34 : 0;
  const box = [x - MARGIN - beside, y - MARGIN, width + 2 * (MARGIN + beside), height + 2 * MARGIN];
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box.join(' ')}" width="${box[2]}" height="${box[3]}" role="img" fill="currentColor" font-family="${PLAIN}">` +
    `<title>${escaped(root.text || 'Mind map')}</title>` +
    `<g opacity="0.45">${branches.map((d) => `<path d="${d}"/>`).join('')}</g>` +
    `${topics.join('')}</svg>`
  );
}
