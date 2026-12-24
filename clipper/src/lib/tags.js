/**
 * Tags as they are typed. Vietnamese and Chinese keyboards write commas of
 * their own, and the same tag twice is a slip.
 * @param {string} text
 * @returns {string[]}
 */
export function splitTags(text) {
  const found = new Map();
  for (const part of text.split(/[,，、]/)) {
    const tag = part.replace(/^[\s#]+/, '').replace(/\s+/g, ' ').trim();
    if (tag && !found.has(tag.toLowerCase())) found.set(tag.toLowerCase(), tag);
  }
  return [...found.values()];
}
