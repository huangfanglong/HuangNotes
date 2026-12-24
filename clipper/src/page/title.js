/** What a page is called. */

/** @param {string | null | undefined} text */
export const oneLine = (text) => (text ?? '').replace(/\s+/g, ' ').trim();

/** Letters and digits without accents. @param {string} text */
const bare = (text) => text.toLowerCase().replaceAll('đ', 'd').normalize('NFD').replace(/[^\p{L}\p{N}]/gu, '');

/**
 * Takes the name of the site off a title. Cutting at the last dash would take
 * the number off "The Salt Road - Chapter 12".
 * @param {string} title
 * @param {string} site  its name, if the page gives one
 * @param {string} host
 */
export function withoutSite(title, site, host) {
  const names = [site, ...host.split('.')].map(bare).filter((name) => name.length > 2);
  const isSite = (/** @type {string} */ part) => names.includes(bare(part));
  // With what separates them at the odd places.
  const parts = oneLine(title).split(/(\s*[|｜_]\s*|\s+[-–—·•»:]+\s+)/);
  while (parts.length > 1 && isSite(parts.at(-1) ?? '')) parts.splice(-2);
  while (parts.length > 1 && isSite(parts[0] ?? '')) parts.splice(0, 2);
  return parts.join('');
}

/** @param {string} title @param {Document} page */
export function clean(title, page) {
  const site = page.querySelector('meta[property="og:site_name"], meta[name="application-name"]');
  return withoutSite(title, site?.getAttribute('content') ?? '', new URL(page.URL).hostname);
}

/** @param {Document} page */
export const titleOf = (page) => clean(page.title, page);

/**
 * Whether a page shows a title. Sites that change pages without loading them
 * keep the description of the first one, with its title, author and date.
 * @param {string} title
 * @param {Document} page
 */
export function shows(title, page) {
  const wanted = oneLine(title).toLowerCase();
  const places = [page.title, ...[...page.querySelectorAll('h1, h2')].map((heading) => heading.textContent)];
  return wanted !== '' && places.some((place) => oneLine(place).toLowerCase().includes(wanted));
}
