/** Getting the pictures of a clipping. */

const MEGABYTE = 1 << 20;

/** HuangNotes takes 96 MB at once, and Base64 makes files a third larger. */
export const LIMITS = { each: 15 * MEGABYTE, all: 60 * MEGABYTE, count: 80, atOnce: 6 };

/**
 * @typedef {object} Picture
 * @property {string} url      what the note calls it
 * @property {string} [other]  where it may be if it isn't there
 */

/**
 * Why there is no file: another site keeps it to itself, there is no room left
 * for it, it is too large, or it can't be had.
 * @typedef {'barred' | 'many' | 'large' | 'gone'} Lack
 */

/** @typedef {{ data: string, size: number, type: string }} File  Base64, and the bytes it stands for */

/** @param {Uint8Array} bytes */
function isPicture(bytes) {
  const start = String.fromCharCode(...bytes.subarray(0, 16));
  return /^(\x89PNG|\xff\xd8\xff|GIF8|BM|RIFF[^]{4}WEBP|[^]{4}ftyp(avi|hei|mif))/.test(start);
}

/** @param {Blob} blob @returns {Promise<string>} */
function base64(blob) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).replace(/^[^,]*,/, ''));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

/**
 * Gets a picture byte for byte, so that what moves in it still moves.
 * @param {string} url
 * @param {number} most  in bytes
 * @param {RequestInit} [init]
 * @returns {Promise<File | Lack>}
 */
export async function getPicture(url, most, init) {
  const signal = AbortSignal.timeout(30_000);
  // What the browser kept from showing the picture may lack the server's leave
  // to read it. Asking again brings that along.
  const response = await fetch(url, { signal, ...init })
    .catch(() => fetch(url, { signal, cache: 'reload', ...init }))
    .catch(() => null);
  if (!response) return 'barred';
  if (!response.ok || !response.body) return 'gone';
  if (Number(response.headers.get('content-length')) > most) return 'large';
  const chunks = [];
  let size = 0;
  const reader = response.body.getReader();
  try {
    for (let step = await reader.read(); !step.done; step = await reader.read()) {
      chunks.push(step.value);
      size += step.value.length;
      if (size > most) {
        await reader.cancel();
        return 'large';
      }
    }
  } catch {
    return 'gone';
  }
  // Instead of a missing picture some servers send a page that says so.
  const said = response.headers.get('content-type')?.split(';')[0] ?? '';
  const type = said.startsWith('image/') ? said : isPicture(chunks[0] ?? new Uint8Array()) ? 'image/png' : '';
  if (!size || !type) return 'gone';
  return { data: await base64(new Blob(chunks)), size, type };
}

/**
 * Gets as many pictures as fit, several at a time and in the order of the page.
 * @param {Picture[]} wanted
 * @param {(picture: Picture) => Promise<File | Lack>} get
 * @param {(done: number, of: number) => void} [tell]
 * @param {number} [room]  in bytes
 * @returns {Promise<{ images: { url: string, data: string }[], lacking: Lack[] }>}
 */
export async function gather(wanted, get, tell, room = LIMITS.all) {
  /** @type {{ url: string, data: string }[]} */
  const images = [];
  const chosen = wanted.slice(0, LIMITS.count);
  /** @type {Lack[]} */
  const lacking = wanted.slice(LIMITS.count).map(() => 'many');
  const queue = chosen.values();
  let done = 0;
  const work = async () => {
    for (const picture of queue) {
      const file = room > 0 ? await get(picture).catch(() => /** @type {Lack} */ ('gone')) : 'many';
      if (typeof file === 'string') {
        lacking.push(file);
      } else if (file.size > room) {
        lacking.push('many');
      } else {
        room -= file.size;
        images.push({ url: picture.url, data: file.data });
      }
      tell?.(++done, chosen.length);
    }
  };
  await Promise.all(Array.from({ length: LIMITS.atOnce }, work));
  return { images, lacking };
}

/**
 * What to say once a clipping is saved.
 * @param {Lack[]} lacking
 */
export function outcome(lacking) {
  if (!lacking.length) return 'Saved to HuangNotes.';
  const one = lacking.length === 1;
  const links = one ? 'One picture stays a link' : `${lacking.length} pictures stay links`;
  if (lacking.includes('barred')) {
    return `Saved. ${links}: pictures from other sites are copied only if you allow it in the clipper's settings.`;
  }
  if (lacking.includes('many')) {
    return `Saved. ${links}: a clipping holds ${LIMITS.count} pictures and ${LIMITS.all / MEGABYTE} MB at most.`;
  }
  if (lacking.includes('large')) {
    return `Saved. ${links}: a picture may have ${LIMITS.each / MEGABYTE} MB at most.`;
  }
  return `Saved. ${links} because ${one ? 'it' : 'they'} couldn't be copied.`;
}
