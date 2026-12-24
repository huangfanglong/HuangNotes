/** Runs in the page once somebody opens the clipper there or picks it from a menu. */
import { countWords } from '../../../ui/src/lib/words.ts';
import { LIMITS, getPicture } from '../lib/pictures.js';
import { findArticle } from './article.js';
import { copier } from './copy.js';
import { notice } from './notice.js';
import { copySelection } from './selection.js';
import { plainText, tidy } from './tidy.js';
import { oneLine, titleOf } from './title.js';

/** @typedef {import('../lib/pictures.js').Picture} Picture */
/** @typedef {'article' | 'page' | 'selection' | 'link'} What */
/** @typedef {{ words: number, pictures: number }} Size */
/** @typedef {{ title: string, url: string, html: string, pictures: Picture[] }} Found */
/** @typedef {{ title: string, first: What, sizes: Partial<Record<What, Size>> }} Survey */

/** A document that runs no scripts and loads nothing. */
const inert = () => document.implementation.createHTMLDocument('');

/** The page as one sees it, under a head that says what the page says about itself. */
function copyPage() {
  const doc = inert();
  doc.head.appendChild(doc.createElement('base')).href = document.baseURI;
  for (const node of document.querySelectorAll('meta[content], script[type="application/ld+json"]')) {
    doc.head.append(doc.importNode(node, true));
  }
  if (document.body) copier(document, doc).copyChildren(document.body, doc.body);
  return doc;
}

/** @param {HTMLElement | null | undefined} root @returns {Size | undefined} */
function sizeOf(root) {
  if (!root) return undefined;
  const size = { words: countWords(plainText(root)).words, pictures: root.querySelectorAll('img').length };
  return size.words + size.pictures > 0 ? size : undefined;
}

/** A front page has articles on it but is none. */
function isFrontPage() {
  const kind = document.querySelector('meta[property="og:type"]')?.getAttribute('content');
  return location.pathname === '/' && !location.search && kind !== 'article';
}

/**
 * What there is to save, with how much it is.
 * @returns {Survey}
 */
function survey() {
  const doc = copyPage();
  const page = sizeOf(tidy(/** @type {HTMLElement} */ (doc.body.cloneNode(true)), document.URL));
  const article = findArticle(doc, document);
  const selection = sizeOf(copySelection(document, inert()));
  /** @type {What} */
  let first = 'link';
  if (article && !isFrontPage()) first = 'article';
  else if (selection) first = 'selection';
  else if (document.contentType.startsWith('image/')) first = 'page';
  return {
    title: article?.title ?? titleOf(document),
    first,
    sizes: { article: sizeOf(article?.root), page, selection },
  };
}

/** @param {string} address */
const onWeb = (address) => (/^https?:/.test(address) ? address : '');

/**
 * Lists the pictures of what was copied and writes it down.
 * @param {HTMLElement} root
 * @param {string} title
 * @param {string} [url]
 * @returns {Promise<Found>}
 */
async function found(root, title, url = document.URL) {
  /** @type {Map<string, Picture>} */
  const pictures = new Map();
  for (const img of root.querySelectorAll('img')) {
    const src = img.getAttribute('src') ?? '';
    const { other } = img.dataset;
    img.removeAttribute('data-other');
    if (src.startsWith('blob:')) {
      // Only this page knows what is behind such an address.
      const file = await getPicture(src, LIMITS.each);
      if (typeof file === 'string') img.remove();
      else img.setAttribute('src', `data:${file.type};base64,${file.data}`);
    } else if (src.startsWith('data:')) {
      if (src.length * 0.75 > LIMITS.each) img.remove();
    } else if (!pictures.has(src)) {
      pictures.set(src, other ? { url: src, other } : { url: src });
    }
  }
  return { title, url: onWeb(url), html: root.innerHTML, pictures: [...pictures.values()] };
}

/** @param {string} text @param {string} href */
function linkLine(text, href) {
  const doc = inert();
  const link = doc.body.appendChild(doc.createElement('p')).appendChild(doc.createElement('a'));
  link.setAttribute('href', href);
  link.textContent = text;
  return doc.body;
}

/**
 * @param {What | 'best'} what
 * @returns {Promise<Found>}
 */
async function extract(what) {
  const title = titleOf(document);
  if (what === 'link') return found(linkLine(title || document.URL, document.URL), title);
  if (what === 'selection') {
    const root = copySelection(document, inert());
    if (!root) throw new Error('Nothing is selected on this page.');
    return found(root, title);
  }
  if (what === 'article' || (what === 'best' && !isFrontPage())) {
    const article = findArticle(copyPage(), document);
    if (article) return found(article.root, article.title);
    if (what === 'article') throw new Error('There is no article on this page. Save the whole page or a selection.');
  }
  const root = tidy(copyPage().body, document.URL);
  // A PDF file or a player has nothing in it to copy.
  return root.firstChild ? found(root, title) : extract('link');
}

/**
 * One picture, with its caption.
 * @param {string} src  as the page shows it
 */
function picture(src) {
  const img = [...document.images].find((one) => one.currentSrc === src || one.src === src);
  const doc = inert();
  const figure = doc.body.appendChild(doc.createElement('figure'));
  const made = figure.appendChild(doc.createElement('img'));
  const url = (img && copier(document, doc).addresses(img).url) || src;
  made.setAttribute('src', url);
  if (url !== src) made.dataset.other = src;
  const alt = oneLine(img?.alt);
  if (alt) made.setAttribute('alt', alt);
  const caption = oneLine(img?.closest('figure')?.querySelector('figcaption')?.textContent);
  if (caption) figure.appendChild(doc.createElement('figcaption')).textContent = caption;
  return found(doc.body, alt || titleOf(document));
}

/** @param {string} href */
function link(href) {
  const text = oneLine([...document.links].find((one) => one.href === href)?.textContent) || href;
  return found(linkLine(text, href), text, href);
}

/** The clipper calls these by name from outside; see lib/page.js. */
Object.assign(globalThis, { huangnotesClipper: { survey, extract, picture, link, getPicture, notice } });
