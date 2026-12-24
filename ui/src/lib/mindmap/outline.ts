/** Branches as indented text, which other programs understand. */
import { topic, type Topic } from './model';

/** One line for each topic, with a tab for every step inwards. */
export function toOutline(from: Topic, depth = 0): string {
  const line = '\t'.repeat(depth) + from.text.replace(/\s*\n\s*/g, ' ');
  return [line, ...from.children.map((child) => toOutline(child, depth + 1))].join('\n');
}

const TAB = 4;
const BULLET = /^(?:[-*+•◦▪‣–]|\d{1,3}[.)])\s+(?:\[[ xX]\]\s+)?/;
const HEADING = /^(#{1,6})\s+/;

/** How far a line is from the left. Headings of Markdown are above any text. */
function indent(space: string, heading: string | undefined): number {
  if (heading) return heading.length - 10;
  let column = 0;
  for (const c of space) column = c === '\t' ? (Math.floor(column / TAB) + 1) * TAB : column + 1;
  return column;
}

/** Reads indented lines, with or without bullets, as branches. */
export function fromOutline(text: string): Topic[] {
  const top: Topic[] = [];
  const above: { column: number; children: Topic[] }[] = [];
  for (const raw of text.split(/\r\n?|\n/)) {
    const line = raw.trim();
    if (!line) continue;
    const heading = HEADING.exec(line)?.[1];
    const column = indent(raw.slice(0, raw.length - raw.trimStart().length), heading);
    while (above.length && above.at(-1)!.column >= column) above.pop();
    const one = topic(line.replace(heading ? HEADING : BULLET, ''));
    (above.at(-1)?.children ?? top).push(one);
    above.push({ column, children: one.children });
  }
  return top;
}
