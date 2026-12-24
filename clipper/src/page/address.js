/**
 * A complete address, or null for what means nothing outside the page it came
 * from: scripts, broken addresses, files of this computer.
 * @param {string | null | undefined} address
 * @param {string} base
 * @param {string[]} [schemes]
 * @returns {string | null}
 */
export function absolute(address, base, schemes = ['http:', 'https:']) {
  if (!address?.trim()) return null;
  try {
    const url = new URL(address, base);
    return schemes.includes(url.protocol) ? url.href : null;
  } catch {
    return null;
  }
}

/**
 * Where a link leads. A bare "#" is a button that a script listens to.
 * @param {string | null | undefined} address
 * @param {string} base
 */
export function linkTarget(address, base) {
  return address?.trim() === '#' ? null : absolute(address, base, ['http:', 'https:', 'mailto:']);
}

/**
 * The part after "#" if a link leads to a place on the page itself.
 * @param {string} address
 * @param {string} page
 * @returns {string | null}
 */
export function anchorOn(address, page) {
  const at = address.indexOf('#');
  const same = at >= 0 && address.slice(0, at) === page.split('#')[0];
  return same ? address.slice(at + 1) || null : null;
}

/**
 * The name of the file an address leads to.
 * @param {string} address
 */
export function fileName(address) {
  const name = new URL(address).pathname.split('/').pop() ?? '';
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}
