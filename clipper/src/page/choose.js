/** Which of a picture's many addresses to take. */

/**
 * @typedef {object} Candidate
 * @property {string} url
 * @property {number} [width]    in pixels, when the page says so
 * @property {number} [density]  2 for twice the pixels of the place it fills
 */

/** Enough for a printed page. A camera original would only fill the library. */
const WIDE = 1600;
/** Page builders cut at 1536, 1920 or 2000 as well. */
const ABOUT_WIDE = WIDE * 1.25;
/** The width of a text column, for pictures nobody measured. */
const COLUMN = 800;

/** Word and many e-readers can't show these. */
const RARE = /avif|jxl|heic|heif|jp2/i;

/**
 * Reads a `srcset`. Addresses may contain commas, so only a comma at the end
 * of one, or after its size, starts the next.
 * @param {string | null | undefined} text
 * @returns {Candidate[]}
 */
export function parseSrcset(text) {
  const found = [];
  let rest = text ?? '';
  while ((rest = rest.replace(/^[\s,]+/, ''))) {
    const [word] = /^\S+/.exec(rest) ?? [''];
    rest = rest.slice(word.length);
    let size = '';
    if (!word.endsWith(',')) {
      [size] = /^[^,]*/.exec(rest) ?? [''];
      rest = rest.slice(size.length);
    }
    const [, number, unit] = /([\d.]+)([wx])/.exec(size) ?? [];
    /** @type {Candidate} */
    const candidate = { url: word.replace(/,+$/, '') };
    if (unit === 'w') candidate.width = Number(number);
    if (unit === 'x') candidate.density = Number(number);
    found.push(candidate);
  }
  return found;
}

/**
 * The largest up to about 1600 pixels, or the smallest if all are larger.
 * @param {Candidate[]} candidates
 * @param {number} [shown]  how wide the page shows the picture
 * @returns {{ url: string, width: number } | null}
 */
export function best(candidates, shown) {
  let found = null;
  for (const { url, width: known, density = 1 } of candidates) {
    const width = known ?? density * (shown || COLUMN);
    const better =
      !found ||
      (width <= ABOUT_WIDE ? found.width > ABOUT_WIDE || width > found.width : width < found.width);
    if (better) found = { url, width };
  }
  return found;
}

/**
 * @typedef {object} Source  A `<source>` of a `<picture>` that fits the window
 * @property {string} type
 * @property {boolean} crop  whether it is for certain windows only
 * @property {Candidate[]} set
 */

/**
 * @param {Candidate[]} own  what the `<img>` itself offers
 * @param {Source[]} sources
 * @param {number} [shown]
 * @returns {string | null}
 */
export function choose(own, sources, shown) {
  const common = sources.filter((source) => !RARE.test(source.type));
  // Sources for certain windows are different cuts of the picture. The first
  // that fits is the one on the page, and the <img> is for small screens.
  const cut = common.find((source) => source.crop);
  // At the same size the first wins, and what the <img> has opens everywhere.
  const offered = cut ? cut.set : [...own, ...common.flatMap((source) => source.set)];
  const found = best(offered, shown) ?? best(sources.flatMap((source) => source.set), shown);
  return found?.url ?? null;
}
