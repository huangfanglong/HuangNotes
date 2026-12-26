import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), call: core.call, desktop: true, mediaUrl: (hash: string) => `media:${hash.slice(0, 1)}` }));

import { faceCss, packedFace, retryFonts, type Face, type OwnFace } from './faces';
import FaceField from './ui/FaceField.svelte';

const file = (digit: string, weight: [number, number], italic = false) => ({ file: digit.repeat(64), weight, italic });
const plain = { scale: 1, sans: false, loose: false };
const georgia: OwnFace = { ...plain, name: 'Georgia', files: [file('b', [700, 700]), file('i', [400, 400], true), file('a', [400, 400])] };

/** Fonts that the page has, with the address each came from. */
let page: Set<{ family: string; source: string; status: string; load(): Promise<unknown> }>;
let missing: string[];

beforeEach(() => {
  page = new Set();
  missing = [];
  Object.defineProperty(document, 'fonts', { value: page, configurable: true });
  vi.stubGlobal('FontFace', class {
    status = 'unloaded';
    constructor(readonly family: string, readonly source: string) {}
    async load() {
      this.status = missing.some((hash) => this.source.includes(`media:${hash}`)) ? 'error' : 'loaded';
      if (this.status === 'error') throw new Error('404');
      return this;
    }
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

describe('a typeface in a picture that leaves the app', () => {
  const fetched: string[] = [];

  beforeEach(() => {
    fetched.length = 0;
    vi.stubGlobal('fetch', async (url: string) => {
      fetched.push(url);
      return missing.some((hash) => url === `media:${hash}`) ? new Response('', { status: 404 }) : new Response(new Blob([url], { type: 'font/ttf' }));
    });
    // The styles of the app, as a browser tells them.
    class Rule {
      constructor(readonly values: Record<string, string>) {}
      style = { getPropertyValue: (name: string) => this.values[name] ?? '' };
    }
    vi.stubGlobal('CSSFontFaceRule', Rule);
    const rule = (family: string, name: string, letters: string, weight = '200 900', slant = 'normal') =>
      new Rule({ 'font-family': `"${family}"`, 'font-style': slant, 'font-weight': weight, src: `url("./${name}.woff2") format("woff2")`, 'unicode-range': letters });
    const cssRules = [
      { cssText: 'body { margin: 0 }' },
      rule('Literata Variable', 'latin', 'U+0-FF, U+131'),
      rule('Literata Variable', 'greek', 'U+370-3FF'),
      rule('Literata Variable', 'latin-italic', 'U+0-FF', '200 900', 'italic'),
      rule('Gentium Book Plus', 'book', 'U+0-FF', '400'),
      rule('Gentium Book Plus', 'bold', 'U+0-FF', '700'),
      rule('Literata Vietnamese', 'marks', 'U+1A0-1A1, U+1EA0-1EF9'),
    ];
    Object.defineProperty(document, 'styleSheets', { value: [{ href: 'https://app/index.css', cssRules }], configurable: true });
  });

  it('comes along with the upright letters that the text has', async () => {
    const css = await packedFace(georgia, 'Quay');
    expect(css).toMatch(/^@font-face \{ font-family: 'note-font-bbbbbbbb-iiiiiiii-aaaaaaaa'; .*src: url\(data:font\/ttf;base64,.+\); \}$/);
    expect(fetched).toEqual(['media:a']);
    await packedFace('literata', 'Quay');
    expect(fetched.splice(0)).toEqual(['media:a', 'https://app/latin.woff2']);
    await packedFace('literata', 'Quay αβγ');
    expect(fetched.splice(0)).toEqual(['https://app/latin.woff2', 'https://app/greek.woff2']);
    await packedFace('gentium', 'Quay');
    expect(fetched.splice(0)).toEqual(['https://app/book.woff2']);
    // Letters that would come out wrong are taken from another one, as in the app.
    await packedFace({ ...georgia, loose: true }, 'Đêm ấy');
    expect(fetched.splice(0)).toEqual(['https://app/marks.woff2', 'media:a']);
  });

  it('is the one that stands in if it can not be copied or has not arrived', async () => {
    await packedFace({ ...plain, name: 'Private', files: [] }, 'Quay');
    expect(fetched).toEqual(['https://app/latin.woff2']);
    missing = ['a'];
    expect(await packedFace(georgia, 'Quay')).toBe('');
  });
});

it('a font that arrives late is loaded, even if only a drawing needs it', async () => {
  const late: OwnFace = { ...plain, name: 'Late', files: [file('e', [400, 400])] };
  missing = ['e'];
  faceCss(late);
  await [...page][0]!.load().catch(() => {});
  retryFonts();
  await vi.waitFor(() => expect([...page].map((font) => font.status)).toEqual(['error']));
  missing = [];
  retryFonts();
  await vi.waitFor(() => expect([...page].map((font) => [font.family, font.status])).toEqual([['note-font-eeeeeeee', 'loaded']]));
});

describe('the list of typefaces', () => {
  let field: Record<string, unknown>;
  const ontry = vi.fn<(face: Face | null) => void>();
  const onopen = vi.fn<(open: boolean) => void>();

  const list = () => document.querySelector<HTMLElement>('[popover]')!;
  const toggle = (newState: string) => list().dispatchEvent(Object.assign(new Event('beforetoggle'), { newState }));
  const names = () => [...list().querySelectorAll('[role=option]')].map((one) => one.textContent!.trim());

  async function show(face: Face | null) {
    core.call.mockImplementation(async (command: string) => (command === 'font.list' ? [{ name: 'Georgia', ...plain }, { name: 'Garamond', ...plain }] : []));
    field = mount(FaceField, { target: document.body, props: { face, label: 'Font', more: [{ ...plain, name: 'Hand', files: [] }], ontry, onchoose: () => {}, onopen } });
    flushSync();
    toggle('open');
    await vi.waitFor(() => expect(names()).toContain('Georgia'));
  }

  beforeEach(() => void ontry.mockClear());
  afterEach(() => unmount(field));

  it('says when several are in use, and has those of its place first', async () => {
    await show(null);
    expect(document.querySelector('button')!.getAttribute('aria-label')).toBe('Font: several');
    expect(list().querySelector('[aria-selected=true]')).toBeNull();
    expect(names().slice(0, 2)).toEqual(['Hand', 'Literata']);
    expect(onopen).toHaveBeenLastCalledWith(true);
    toggle('closed');
    expect(onopen).toHaveBeenLastCalledWith(false);
  });

  it('shows what the pointer is on, also if a search has marked it already', async () => {
    await show('literata');
    const input = list().querySelector('input')!;
    input.value = 'geor';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(names()).toEqual(['Georgia']);
    const georgia = list().querySelector<HTMLElement>('[aria-selected=true]')!;
    for (let i = 0; i < 3; i++) georgia.dispatchEvent(new MouseEvent('pointermove', { movementX: 2, bubbles: true }));
    await vi.waitFor(() => expect(ontry).toHaveBeenCalled());
    expect(ontry.mock.calls).toEqual([[expect.objectContaining({ name: 'Georgia' })]]);
  });
});
