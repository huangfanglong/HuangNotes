/** Sketches as other notes show them, without the drawing tool. */
import { faceCss, readFace } from '../faces';
import type { DocNode } from '../types';

const SVG = 'http://www.w3.org/2000/svg';
const PARTS = new Set(['svg', 'defs', 'g', 'path', 'rect', 'text', 'clipPath', 'mask']);
const TRAITS =
  /^(id|viewBox|width|height|x|y|rx|ry|d|transform|opacity|clip-path|mask|direction|text-anchor|dominant-baseline|font-(family|size)|fill(-rule|-opacity)?|stroke(-width|-opacity|-linecap|-linejoin|-dasharray|-dashoffset)?)$/;

/** Shapes and words, and nothing that could run, load something or lead elsewhere. */
function copy(from: Element): SVGElement | null {
  // A shape with a link keeps its shape.
  const name = from.localName === 'a' ? 'g' : from.localName;
  if (!PARTS.has(name)) return null;
  const to = document.createElementNS(SVG, name) as SVGElement;
  for (const { name, value } of from.attributes) {
    if (TRAITS.test(name) && !/url\((?!["']?#)/i.test(value)) to.setAttribute(name, value);
  }
  if (name === 'text') to.textContent = from.textContent;
  else to.append(...[...from.children].flatMap((child) => copy(child) ?? []));
  return to;
}

/**
 * The picture that a sketch has of itself, as a part of the page. An SVG in an
 * image couldn't use the fonts of the page, and all texts would look the same.
 */
export function sketchPicture(content: DocNode): SVGElement | null {
  // Fonts that came with the sketch have to be known before they are named.
  for (const face of Array.isArray(content.fonts) ? content.fonts.map(readFace) : []) if (face) faceCss(face);
  const drawn = new DOMParser().parseFromString(String(content.preview ?? ''), 'text/html').querySelector('svg');
  return drawn && copy(drawn);
}
