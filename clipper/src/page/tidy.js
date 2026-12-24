/**
 * Brings a copied page into the few elements that HuangNotes reads. It looks
 * for the main part of a page by itself and stops at a depth that modern pages
 * exceed, so what only groups other elements has to go.
 */
import { anchorOn } from './address.js';

/** Elements that group others or, with nothing but text inside, are paragraphs. */
const GROUPS = new Set(
  'div article section main header footer aside address center hgroup details summary body'.split(' '),
);

/** Inline elements that say nothing about their text. */
const MUTE = new Set('span font small abbr time'.split(' '));

const BLOCKS = new Set([
  ...GROUPS,
  ...('p h1 h2 h3 h4 h5 h6 ul ol li dl dt dd blockquote pre figure figcaption table caption thead tbody tfoot tr td ' +
    'th hr').split(' '),
]);
const ANY_BLOCK = [...BLOCKS].join(',');

/** Elements that are something even when they are empty. */
const SOLID = new Set('img hr br td th'.split(' '));

/** Roles that say what an element is. The others are for finding one's way on the page. */
const ROLES = /^(presentation|none|heading|doc-noteref|doc-backlink|doc-endnote)$/;

/** @type {Record<string, string[]>} */
const ATTRIBUTES = {
  a: ['href'],
  img: ['src', 'alt', 'data-other'],
  li: ['data-checked'],
  ol: ['start'],
  td: ['colspan', 'rowspan'],
  th: ['colspan', 'rowspan'],
};

/** @param {Node} node */
const isBlank = (node) => node.nodeType === 3 && !/[^ \t\r\n\f]/.test(node.textContent ?? '');

/** @param {Node} node @param {string} name */
const isElement = (node, name) => node.nodeType === 1 && /** @type {Element} */ (node).localName === name;

/** @param {Node} node */
function isBlock(node) {
  if (node.nodeType !== 1) return false;
  const element = /** @type {Element} */ (node);
  return BLOCKS.has(element.localName) || element.querySelector(ANY_BLOCK) !== null;
}

/**
 * Puts all children of an element in its place.
 * @param {Element} element
 */
function unwrap(element) {
  const children = element.ownerDocument.createDocumentFragment();
  while (element.firstChild) children.append(element.firstChild);
  element.replaceWith(children);
}

/** @param {Element} element @param {string} name */
function rename(element, name) {
  if (element.localName === name) return element;
  const made = element.ownerDocument.createElement(name);
  for (const { name, value } of element.attributes) made.setAttribute(name, value);
  while (element.firstChild) made.append(element.firstChild);
  element.replaceWith(made);
  return made;
}

/**
 * Gives text that stands between blocks a paragraph of its own. Without it the
 * text would run into what comes before the group once the group is gone.
 * @param {Element} group
 */
export function wrapLooseText(group) {
  /** @type {Node[]} */
  let loose = [];
  const close = () => {
    // Line breaks alone are distance, and that is for the note to keep.
    if (loose.some((node) => !isBlank(node) && !isElement(node, 'br'))) {
      const paragraph = group.ownerDocument.createElement('p');
      group.insertBefore(paragraph, loose[0] ?? null);
      for (const node of loose) paragraph.append(node);
    } else {
      for (const node of loose) /** @type {ChildNode} */ (node).remove();
    }
    loose = [];
  };
  for (const node of [...group.childNodes]) {
    if (isBlock(node)) close();
    else loose.push(node);
  }
  close();
}

/**
 * Links to a place on the page itself: notes keep them if the place came along,
 * because that is how footnotes are found. Returns the ids they lead to.
 * @param {Element} root
 * @param {string} page
 */
function keepAnchors(root, page) {
  const ids = new Set([...root.querySelectorAll('[id]')].map((element) => element.id));
  const used = new Set();
  for (const link of root.querySelectorAll('a[href*="#"]')) {
    const anchor = anchorOn(link.getAttribute('href') ?? '', page);
    if (!anchor) continue;
    let id = anchor;
    try {
      id = decodeURIComponent(anchor);
    } catch {
      // A "%" that is part of the id.
    }
    const found = [anchor, id].find((name) => ids.has(name));
    if (!found) continue;
    link.setAttribute('href', `#${anchor}`);
    used.add(found);
  }
  return used;
}

/** @param {Element} element @param {boolean} isTarget */
function stripAttributes(element, isTarget) {
  const kept = ['class', ...(isTarget ? ['id'] : []), ...(ATTRIBUTES[element.localName] ?? [])];
  const role = element.getAttribute('role') ?? '';
  if (ROLES.test(role)) kept.push('role', 'aria-level');
  const { align } = /** @type {HTMLElement} */ (element).dataset;
  for (const { name } of [...element.attributes]) if (!kept.includes(name)) element.removeAttribute(name);
  if (align && BLOCKS.has(element.localName)) element.setAttribute('align', align);
}

/**
 * @template {Element} T
 * @param {T} root
 * @param {string} page  its address
 * @returns {T}
 */
export function tidy(root, page) {
  const targets = keepAnchors(root, page);
  // From the inside out: what is empty or a paragraph shows in the children.
  for (const element of [...root.querySelectorAll('*')].reverse()) {
    const name = element.localName;
    const isTarget = targets.has(element.id);
    if (!SOLID.has(name) && !isTarget && [...element.childNodes].every(isBlank)) {
      // The space between two words may be all there is in it.
      if (element.textContent && !BLOCKS.has(name)) unwrap(element);
      else element.remove();
    } else if ((MUTE.has(name) || (name === 'a' && !element.hasAttribute('href'))) && !isTarget) {
      unwrap(element);
    } else if (GROUPS.has(name) || name === 'p') {
      const holdsBlocks = [...element.childNodes].some(isBlock);
      const { align } = /** @type {HTMLElement} */ (element).dataset;
      // The number of a footnote and its text belong together.
      const isNote = isTarget || [...element.children].some((child) => targets.has(child.id));
      if (holdsBlocks && !isNote) {
        wrapLooseText(element);
        for (const child of align ? element.children : []) {
          if (!child.hasAttribute('align')) child.setAttribute('align', align ?? '');
        }
      }
      if (holdsBlocks && !isNote) unwrap(element);
      else stripAttributes(rename(element, holdsBlocks ? 'div' : 'p'), isTarget);
    } else {
      stripAttributes(element, isTarget);
    }
  }
  wrapLooseText(root);
  return root;
}

/**
 * The text with a line for each block, so that words don't run together.
 * @param {Node} node
 * @returns {string}
 */
export function plainText(node) {
  if (node.nodeType === 3) return node.textContent ?? '';
  const inner = [...node.childNodes].map(plainText).join('');
  if (isElement(node, 'br')) return '\n';
  return node.nodeType === 1 && BLOCKS.has(/** @type {Element} */ (node).localName) ? `\n${inner}\n` : inner;
}
