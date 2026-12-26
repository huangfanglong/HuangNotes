/** The drawing tool itself, with the fonts of the app in its panel. */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocNode } from '../types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), call: core.call, desktop: true, mediaUrl: (hash: string) => `media:${hash}` }));
vi.mock('@excalidraw/excalidraw/index.css', () => ({}));
vi.mock('canvas-roundrect-polyfill', () => ({}));

import { openSketch, type Sketch } from './excalidraw';

const traits = { scale: 1.02, sans: false, loose: false };
const file = { file: 'a'.repeat(64), weight: [400, 400], italic: false };
const georgia = { name: 'Georgia', ...traits, files: [file] };
const candara = { name: 'Candara', ...traits, files: [{ ...file, file: 'c'.repeat(64) }] };

const text = (id: string, words: string, fontFamily: unknown) =>
  ({ id, type: 'text', x: 0, y: 0, width: 200, height: 25, text: words, originalText: words, fontSize: 20, fontFamily, lineHeight: 1.25, version: 2 }) as unknown as DocNode;
const sketchOf = (...elements: DocNode[]): DocNode => ({ type: 'sketch', elements });

let at: HTMLElement;
let sketch: Sketch;
const onedit = vi.fn<(read: () => DocNode) => void>();
/** What would be saved now. */
const saved = () => onedit.mock.lastCall![0]() as DocNode & { elements: DocNode[] };
const edited = () => vi.waitFor(() => expect(onedit).toHaveBeenCalled());
const pause = (ms = 0) => new Promise((done) => setTimeout(done, ms));
const press = (key: string, more: KeyboardEventInit = {}) => at.querySelector('.excalidraw')!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, ...more }));
const field = () => at.querySelector<HTMLElement>('.App-menu__left .face')!;
const list = () => at.querySelector<HTMLElement>('[popover]')!;
const toggle = (state: string) => list().dispatchEvent(Object.assign(new Event('beforetoggle'), { newState: state }));
const option = (name: string) => [...list().querySelectorAll<HTMLElement>('[role=option]')].find((one) => one.textContent!.trim() === name)!;

async function open(content: DocNode, meanwhile?: DocNode) {
  at = document.body.appendChild(document.createElement('div'));
  sketch = await openSketch(at, content, false, onedit);
  if (meanwhile) await sketch.show(meanwhile);
  await vi.waitFor(() => expect(at.querySelector('canvas.interactive')).toBeTruthy());
  await pause(30);
}

/** Selects all texts. The panel of the tool shows then. */
async function select(font: string) {
  press('a', { ctrlKey: true });
  await vi.waitFor(() => expect(field()?.textContent?.trim()).toBe(font));
}

async function look() {
  toggle('open');
  await vi.waitFor(() => expect(option('Georgia')).toBeTruthy());
}

function paste(...elements: DocNode[]) {
  const words = JSON.stringify({ type: 'excalidraw/clipboard', elements });
  const clipboardData = { getData: (type: string) => (type === 'text/plain' ? words : ''), types: ['text/plain'], files: [], items: [] };
  at.querySelector<HTMLElement>('.excalidraw')!.focus();
  document.dispatchEvent(Object.assign(new Event('paste', { bubbles: true, cancelable: true }), { clipboardData }));
}

beforeAll(() => {
  // Neither letters nor sizes exist here.
  const pen = { measureText: (words: string) => ({ width: words.length * 10, fontBoundingBoxAscent: 900, fontBoundingBoxDescent: 300 }) } as Record<string, unknown>;
  HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement) {
    return new Proxy(pen, { get: (known, name: string) => (name === 'canvas' ? this : (known[name] ?? (() => undefined))) });
  } as never;
  const page = new Set();
  Object.assign(page, { check: () => true, load: async () => [], addEventListener() {}, removeEventListener() {} });
  Object.defineProperty(document, 'fonts', { value: page });
  vi.stubGlobal('FontFace', class {
    status = 'loaded';
    style = 'normal';
    weight = '400';
    unicodeRange = 'U+0-10FFFF';
    constructor(readonly family: string) {}
    load = async () => this;
  });
  Object.defineProperties(HTMLElement.prototype, { clientWidth: { get: () => 1200 }, clientHeight: { get: () => 900 } });
  HTMLElement.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 1200, 900);
  document.elementFromPoint = () => at.querySelector('canvas.interactive');
  HTMLElement.prototype.hidePopover = function () {
    this.dispatchEvent(Object.assign(new Event('beforetoggle'), { newState: 'closed' }));
  };
});

beforeEach(() => {
  onedit.mockClear();
  core.call.mockImplementation(async (command: string, { name }: { name?: string } = {}) => {
    if (command === 'font.list') return [candara, georgia].map(({ files: _, ...font }) => font);
    if (command === 'font.take') return [georgia, candara].find((one) => one.name === name)!.files;
    return [];
  });
});

afterEach(() => {
  sketch.close();
  at.remove();
});

describe('the fonts of a sketch', () => {
  it('are all that texts have', async () => {
    await open(sketchOf(text('a', 'Harbour', 5)));
    await select('Excalifont');
    await look();
    expect([...list().querySelectorAll('p')].map((p) => p.textContent)).toEqual(['Included', 'On this computer']);
    expect([...list().querySelectorAll('[role=option]')].map((one) => one.textContent!.trim())).toEqual(
      ['Excalifont', 'Nunito', 'Lilita One', 'Comic Shanns', 'Literata', 'Source Serif', 'EB Garamond', 'Gentium Book', 'Vollkorn', 'Archivo', 'Courier', 'Candara', 'Georgia'],
    );
    option('Georgia').click();
    await edited();
    expect(saved().elements[0]).toMatchObject({ fontFamily: 'Georgia', lineHeight: 1.2 });
    // The font travels with the sketch.
    expect(saved()).toMatchObject({ fonts: [georgia], files: [file.file] });
    await vi.waitFor(() => expect(field().textContent?.trim()).toBe('Georgia'));
  });

  it('are not saved while they are only looked at', async () => {
    await open(sketchOf(text('a', 'Harbour', 5)));
    await select('Excalifont');
    await look();
    option('Candara').dispatchEvent(new MouseEvent('pointermove', { movementX: 3, bubbles: true }));
    await pause(220);
    toggle('closed');
    await pause(60);
    expect(onedit).not.toHaveBeenCalled();
    press('ArrowRight');
    await edited();
    expect(saved()).toMatchObject({ fonts: [], files: [] });
    expect(saved().elements[0]).toMatchObject({ fontFamily: 5, x: 1 });
  });

  it('are found again if only their names came along', async () => {
    // An older version of the app keeps the names and drops the rest.
    await open(sketchOf(text('a', 'Quay', 'Candara'), text('b', 'Sea', 'garamond'), text('c', 'Fog', 'Nowhere')));
    await select('Several');
    press('ArrowRight');
    await edited();
    expect(saved().elements.map((one) => one.fontFamily)).toEqual(['Candara', 'garamond', 'Nowhere']);
    expect(saved().fonts).toEqual([candara, { name: 'Nowhere', scale: 1, sans: false, loose: false, files: [] }]);
  });
});

describe('a sketch', () => {
  it('is saved from the first change on, and not for being opened', async () => {
    await open(sketchOf());
    expect(onedit).not.toHaveBeenCalled();
    paste(text('p', 'Pasted', 6));
    await edited();
    expect(saved().elements).toMatchObject([{ text: 'Pasted' }]);
  });

  it('keeps a background that is all that was changed', async () => {
    await open({ ...sketchOf(text('a', 'Harbour', 5)), background: '#f8f9fa' });
    await sketch.show({ ...sketchOf(text('a', 'Harbour', 5)), background: '#fdf8f6' });
    await pause(30);
    expect(onedit).not.toHaveBeenCalled();
    at.querySelector<HTMLElement>('.dropdown-menu-button')!.click();
    await vi.waitFor(() => expect(at.querySelector('.color-picker__button.active')?.getAttribute('title')).toBe('#fdf8f6'));
    at.querySelector<HTMLElement>('.color-picker__button[title="#f5faff"]')!.click();
    await edited();
    expect(saved().background).toBe('#f5faff');
  });

  it('takes what another device wrote while it was opening', async () => {
    await open(sketchOf(text('a', 'Old', 5)), sketchOf(text('a', 'New', 5)));
    await select('Excalifont');
    press('ArrowRight');
    await edited();
    expect(saved().elements).toMatchObject([{ text: 'New' }]);
  });

  it('is never replaced by the empty page that the tool shows after an error', async () => {
    const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
    await open({ type: 'sketch', elements: [null as unknown as DocNode] });
    paste(text('p', 'Pasted', 6));
    await pause(60);
    expect(onedit).not.toHaveBeenCalled();
    errors.mockRestore();
  });
});
