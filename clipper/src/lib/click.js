/** What the browser tells about a click in its context menu. */

/** @typedef {import('../page/main.js').Found} Found */

/**
 * @typedef {object} Click
 * @property {string} menuItemId
 * @property {number} [frameId]
 * @property {string} [selectionText]
 * @property {string} [srcUrl]
 * @property {string} [linkUrl]
 * @property {string} [linkText]  only in Firefox
 */

/** @param {string} text */
const escape = (text) => text.replace(/[&<>"]/g, (sign) => `&#${sign.charCodeAt(0)};`);

/** @param {string} text @param {string} href */
const link = (text, href) => `<p><a href="${escape(href)}">${escape(text)}</a></p>`;

/**
 * All there is to save where the clipper can't read the page, as in PDF files
 * and in frames of other sites.
 * @param {Click} click
 * @param {{ title?: string, url?: string }} tab
 * @returns {Found}
 */
export function fromClick({ menuItemId, selectionText = '', srcUrl = '', linkUrl = '', linkText }, tab) {
  const onWeb = /^https?:/.test(tab.url ?? '') ? (tab.url ?? '') : '';
  const title = tab.title ?? '';
  switch (menuItemId) {
    case 'selection': {
      const lines = selectionText.split(/\s*\n\s*/).filter(Boolean);
      return { title, url: onWeb, html: lines.map((line) => `<p>${escape(line)}</p>`).join(''), pictures: [] };
    }
    case 'image':
      return { title, url: onWeb, html: `<img src="${escape(srcUrl)}">`, pictures: /^https?:/.test(srcUrl) ? [{ url: srcUrl }] : [] };
    case 'link':
      return { title: linkText || linkUrl, url: linkUrl, html: link(linkText || linkUrl, linkUrl), pictures: [] };
    default:
      return { title, url: onWeb, html: onWeb && link(title || onWeb, onWeb), pictures: [] };
  }
}
