import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LIMITS, gather, getPicture, outcome } from '../src/lib/pictures.js';

const MB = 1 << 20;
/** @param {number} count */
const wanted = (count) => Array.from({ length: count }, (_, i) => ({ url: `https://example.org/${i}.png` }));
/** @param {number} size @param {string} [data] */
const file = (size, data = '') => ({ data, size, type: 'image/png' });

describe('gather', () => {
  it('gets six at a time, 80 in all, in the order of the page', async () => {
    let running = 0;
    let most = 0;
    /** @type {string[]} */
    const asked = [];
    /** @type {number[]} */
    const told = [];
    const get = async (/** @type {{ url: string }} */ { url }) => {
      asked.push(url);
      most = Math.max(most, ++running);
      await new Promise((resolve) => setTimeout(resolve, 1));
      running--;
      return file(1);
    };
    const { images, lacking } = await gather(wanted(83), get, (done) => told.push(done));
    expect(most).toBe(6);
    expect(images).toHaveLength(80);
    expect(lacking).toEqual(['many', 'many', 'many']);
    expect(asked).toEqual(wanted(80).map(({ url }) => url));
    expect(told.at(-1)).toBe(80);
  });

  it('stops at 60 MB, but lets smaller ones through', async () => {
    const sizes = [15, 15, 15, 14, 14, 1];
    const { images, lacking } = await gather(wanted(6), async ({ url }) => file((sizes[Number(/(\d)\.png/.exec(url)?.[1])] ?? 0) * MB));
    expect(images.map(({ url }) => url.at(-5))).toEqual(['0', '1', '2', '3', '5']);
    expect(lacking).toEqual(['many']);
    // A page that carries pictures in its text has taken their room already.
    expect((await gather(wanted(1), async () => file(1), undefined, 0)).lacking).toEqual(['many']);
  });

  it('goes on after a failure', async () => {
    const { images, lacking } = await gather(wanted(3), async ({ url }) => {
      if (url.endsWith('0.png')) throw new Error('The page is gone.');
      return url.endsWith('1.png') ? 'barred' : file(1, 'AA==');
    });
    expect(images).toEqual([{ url: 'https://example.org/2.png', data: 'AA==' }]);
    expect(lacking.sort()).toEqual(['barred', 'gone']);
  });

  it('leaves room for Base64 and the text in what HuangNotes takes at once', () => {
    expect((LIMITS.all * 4) / 3).toBeLessThan(90 * MB);
  });
});

describe('getPicture', () => {
  const answer = vi.fn();
  beforeEach(() => {
    answer.mockReset();
    vi.stubGlobal('fetch', answer);
    vi.stubGlobal('FileReader', class {
      result = '';
      onload = () => {};
      async readAsDataURL(/** @type {Blob} */ blob) {
        this.result = `data:;base64,${Buffer.from(await blob.arrayBuffer()).toString('base64')}`;
        this.onload();
      }
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  const gif = Buffer.from('GIF89a, and it moves');
  it('keeps every byte', async () => {
    answer.mockResolvedValue(new Response(gif, { headers: { 'content-type': 'image/gif' } }));
    expect(await getPicture('https://example.org/a.gif', 100)).toEqual({ data: gif.toString('base64'), size: gif.length, type: 'image/gif' });
  });
  it('knows a picture that is sent as something else', async () => {
    answer.mockResolvedValue(new Response(gif, { headers: { 'content-type': 'application/octet-stream' } }));
    expect(await getPicture('https://example.org/a', 100)).toMatchObject({ size: gif.length });
  });
  it('refuses what is too large, announced or not', async () => {
    answer.mockResolvedValueOnce(new Response(gif, { headers: { 'content-type': 'image/gif', 'content-length': '101' } }));
    expect(await getPicture('https://example.org/a.gif', 100)).toBe('large');
    answer.mockResolvedValueOnce(new Response(Buffer.alloc(101), { headers: { 'content-type': 'image/png' } }));
    expect(await getPicture('https://example.org/a.png', 100)).toBe('large');
  });
  it('refuses pages that say there is no picture', async () => {
    answer.mockResolvedValueOnce(new Response('<h1>Sign in</h1>', { headers: { 'content-type': 'text/html' } }));
    expect(await getPicture('https://example.org/a.png', 100)).toBe('gone');
    answer.mockResolvedValueOnce(new Response('', { status: 404 }));
    expect(await getPicture('https://example.org/a.png', 100)).toBe('gone');
  });
  it('asks once more past the cache, then gives up', async () => {
    answer.mockRejectedValue(new TypeError('Failed to fetch'));
    expect(await getPicture('https://cdn.example.net/a.png', 100)).toBe('barred');
    expect(answer.mock.calls.map(([, init]) => init.cache)).toEqual([undefined, 'reload']);
  });
});

it('says what became of the pictures', () => {
  expect(outcome([])).toBe('Saved to HuangNotes.');
  expect(outcome(['gone'])).toBe("Saved. One picture stays a link because it couldn't be copied.");
  expect(outcome(['gone', 'gone'])).toBe("Saved. 2 pictures stay links because they couldn't be copied.");
  expect(outcome(['large', 'gone'])).toBe('Saved. 2 pictures stay links: a picture may have 15 MB at most.');
  expect(outcome(['many', 'large'])).toBe('Saved. 2 pictures stay links: a clipping holds 80 pictures and 60 MB at most.');
  expect(outcome(['gone', 'barred'])).toBe("Saved. 2 pictures stay links: pictures from other sites are copied only if you allow it in the clipper's settings.");
});
