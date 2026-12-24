/** What somebody selected on a page. */
import { copier } from './copy.js';
import { tidy } from './tidy.js';

/** Elements whose parts mean little without them: cells, entries, lines of code. */
const WHOLE = new Set('ul ol table thead tbody tfoot tr pre blockquote'.split(' '));

/**
 * The selection with what gives it its shape: words keep the italics, the link
 * and the reading they stand in.
 * @param {Document} page
 * @param {Document} doc  an empty, inert document
 * @returns {HTMLElement | null}
 */
export function copySelection(page, doc) {
  const selection = page.getSelection();
  // Firefox can select several places at once.
  for (let i = 0; i < (selection?.rangeCount ?? 0); i++) {
    const range = /** @type {Selection} */ (selection).getRangeAt(i);
    if (range.collapsed) continue;
    const common = range.commonAncestorContainer;
    const start = /** @type {Element | null} */ (common.nodeType === 1 ? common : common.parentElement);
    if (!start) continue;
    const { copy, copyChildren, lookOf } = copier(page, doc, range);
    let top = null;
    for (let at = /** @type {Element | null} */ (start); at && at !== page.body; at = at.parentElement) {
      const inLine = /^(inline|contents|ruby)/.test(page.defaultView?.getComputedStyle(at).display ?? '');
      if (!inLine && !WHOLE.has(at.localName)) break;
      top = at;
    }
    const part = doc.body.appendChild(doc.createElement('div'));
    if (top?.parentElement) copy(top, part, lookOf(top.parentElement));
    else copyChildren(start, part);
  }
  const root = tidy(doc.body, page.URL);
  return root.firstChild ? root : null;
}
