/** The article on a page, without what stands around it. */
import { Readability } from '@mozilla/readability';
import { anchorOn } from './address.js';
import { plainText, tidy } from './tidy.js';
import { clean, oneLine, shows, titleOf } from './title.js';

const CJK = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff]/g;

/**
 * Author and date, unless the text opens with them.
 * @param {string} author
 * @param {string | null | undefined} published
 * @param {string} text
 */
function origin(author, published, text) {
  const name = oneLine(author).replace(/^by\s+/i, '');
  const known = name.length < 100 && !/^https?:/.test(name) ? name : '';
  if (known && oneLine(text.slice(0, 600)).toLowerCase().includes(known.toLowerCase())) return '';
  const day = new Date(published ?? NaN);
  // A day without an hour is the same day everywhere.
  const timeZone = /T|:/.test(published ?? '') ? undefined : 'UTC';
  const date = Number.isNaN(day.getTime()) ? '' : day.toLocaleDateString(undefined, { dateStyle: 'long', timeZone });
  return [known, date].filter(Boolean).join(', ');
}

/** "1", "[12]", "³", "*" */
const MARK = /^\W*([\d¹²³⁰⁴-⁹]{1,3}|[a-z*†‡])\W*$/i;

/**
 * Readability drops short blocks at the end of a text, and footnotes are just
 * that. This remembers them and returns a function that puts back what is
 * missing.
 * @param {Document} doc
 * @param {string} page  its address
 */
function rememberNotes(doc, page) {
  /** @param {ParentNode} root @returns {string[]} */
  const wanted = (root) =>
    [...root.querySelectorAll('a[href*="#"]')]
      .filter((link) => MARK.test(link.textContent))
      .flatMap((link) => anchorOn(link.getAttribute('href') ?? '', page) ?? []);
  /** @type {Map<string, Element>} */
  const notes = new Map();
  for (const id of wanted(doc)) {
    const note = doc.getElementById(id)?.closest('li, p, div, aside, dd');
    if (note && note.textContent.length < 5000) notes.set(id, /** @type {Element} */ (note.cloneNode(true)));
  }
  return (/** @type {Element} */ root) => {
    for (const id of new Set(wanted(root))) {
      const note = notes.get(id);
      // One paragraph can hold several notes and has to come only once.
      const isThere = [...root.querySelectorAll('[id]')].some((element) => element.id === id);
      if (note && !isThere) root.append(note);
    }
  };
}

/**
 * @param {Document} doc  a copy of the page, which is used up. It has no title,
 *   because Readability would cut it at the last dash.
 * @param {Document} page  the page itself, for what it calls itself
 * @returns {{ title: string, root: HTMLElement } | null}
 */
export function findArticle(doc, page) {
  const text = doc.body.textContent;
  // A sign of Chinese or Japanese says as much as a few letters.
  const dense = (text.match(CJK)?.length ?? 0) * 3 > text.length;
  const enough = dense ? 150 : 400;
  const putNotesBack = rememberNotes(doc, page.URL);
  const reader = new Readability(doc, {
    keepClasses: true,
    charThreshold: enough,
    serializer: (node) => /** @type {HTMLElement} */ (node),
  });
  let found;
  try {
    found = reader.parse();
  } catch {
    // It stumbles over some pages. They can still be saved whole.
  }
  if (!found?.content) return null;
  putNotesBack(found.content);
  const root = tidy(found.content, page.URL);
  const words = plainText(root).trim();
  const linked = [...root.querySelectorAll('a')].reduce((sum, link) => sum + link.textContent.length, 0);
  if (words.length - linked < enough) return null;

  const known = shows(found.title ?? '', page);
  const title = known ? clean(found.title ?? '', page) : titleOf(page);
  // The note has the title already.
  const heading = root.querySelector('h1, h2, h3');
  if (heading && oneLine(heading.textContent).toLowerCase() === title.toLowerCase()) heading.remove();
  const from = known || !found.title ? origin(found.byline ?? '', found.publishedTime, words) : '';
  if (from) {
    const line = root.ownerDocument.createElement('p');
    line.textContent = from;
    root.prepend(line);
  }
  return { title, root };
}
