/** The drawing tool itself, with the fonts of the app in its panel. */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocNode } from '../types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), call: core.call, desktop: true, mediaUrl: (hash: string) => `media:${hash}` }));
vi.mock('@excalidraw/excalidraw/index.css', () => ({}));
vi.mock('canvas-roundrect-polyfill', () => ({}));

import { Bench, pause, picture, sketchOf, standIns, text } from './testing';

const traits = { scale: 1.02, sans: false, loose: false };
const file = { file: 'a'.repeat(64), weight: [400, 400], italic: false };
const georgia = { name: 'Georgia', ...traits, files: [file] };
const candara = { name: 'Candara', ...traits, files: [{ ...file, file: 'c'.repeat(64) }] };

const bench = new Bench();
const { onedit, saved, edited } = bench;
const field = () => bench.at.querySelector<HTMLElement>('.App-menu__left .face')!;
const list = () => bench.at.querySelector<HTMLElement>('[popover]')!;
const toggle = (state: string) => list().dispatchEvent(Object.assign(new Event('beforetoggle'), { newState: state }));
const option = (name: string) => [...list().querySelectorAll<HTMLElement>('[role=option]')].find((one) => one.textContent!.trim() === name)!;

/** Selects all texts. The panel of the tool shows then. */
async function select(font: string) {
  bench.press('a', { ctrlKey: true });
  await vi.waitFor(() => expect(field()?.textContent?.trim()).toBe(font));
}

async function look() {
  toggle('open');
  await vi.waitFor(() => expect(option('Georgia')).toBeTruthy());
}

beforeAll(standIns);
beforeEach(() => {
  core.call.mockImplementation(async (command: string, { name }: { name?: string } = {}) => {
    if (command === 'font.list') return [candara, georgia].map(({ files: _, ...font }) => font);
    if (command === 'font.take') return [georgia, candara].find((one) => one.name === name)!.files;
    return [];
  });
});
afterEach(() => bench.close());

describe('the fonts of a sketch', () => {
  it('are all that texts have', async () => {
    await bench.open(sketchOf(text('a', 'Harbour', 5)));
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
    await bench.open(sketchOf(text('a', 'Harbour', 5)));
    await select('Excalifont');
    await look();
    option('Candara').dispatchEvent(new MouseEvent('pointermove', { movementX: 3, bubbles: true }));
    await pause(220);
    toggle('closed');
    await pause(60);
    expect(onedit).not.toHaveBeenCalled();
    bench.press('ArrowRight');
    await edited();
    expect(saved()).toMatchObject({ fonts: [], files: [] });
    expect(saved().elements[0]).toMatchObject({ fontFamily: 5, x: 1 });
  });

  it('are found again if only their names came along', async () => {
    // An older version of the app keeps the names and drops the rest.
    await bench.open(sketchOf(text('a', 'Quay', 'Candara'), text('b', 'Sea', 'garamond'), text('c', 'Fog', 'Nowhere')));
    await select('Several');
    bench.press('ArrowRight');
    await edited();
    expect(saved().elements.map((one) => one.fontFamily)).toEqual(['Candara', 'garamond', 'Nowhere']);
    expect(saved().fonts).toEqual([candara, { name: 'Nowhere', scale: 1, sans: false, loose: false, files: [] }]);
  });
});

describe('a sketch', () => {
  it('is saved from the first change on, and not for being opened', async () => {
    await bench.open(sketchOf());
    expect(onedit).not.toHaveBeenCalled();
    bench.paste(text('p', 'Pasted', 6));
    await edited();
    expect(saved().elements).toMatchObject([{ text: 'Pasted' }]);
  });

  it('keeps a background that is all that was changed', async () => {
    await bench.open({ ...sketchOf(text('a', 'Harbour', 5)), background: '#f8f9fa' });
    await bench.sketch.show({ ...sketchOf(text('a', 'Harbour', 5)), background: '#fdf8f6' });
    await pause(30);
    expect(onedit).not.toHaveBeenCalled();
    bench.at.querySelector<HTMLElement>('.dropdown-menu-button')!.click();
    await vi.waitFor(() => expect(bench.at.querySelector('.color-picker__button.active')?.getAttribute('title')).toBe('#fdf8f6'));
    bench.at.querySelector<HTMLElement>('.color-picker__button[title="#f5faff"]')!.click();
    await edited();
    expect(saved().background).toBe('#f5faff');
  });

  it('takes what another device wrote while it was opening', async () => {
    await bench.open(sketchOf(text('a', 'Old', 5)), sketchOf(text('a', 'New', 5)));
    await select('Excalifont');
    bench.press('ArrowRight');
    await edited();
    expect(saved().elements).toMatchObject([{ text: 'New' }]);
  });

  it('gets its pictures when the tool is there to take them', async () => {
    const there: boolean[] = [];
    vi.stubGlobal('fetch', async (url: string) => {
      if (url === 'media:photo') there.push(!!bench.at?.querySelector('canvas.interactive'));
      return new Response(new Blob(['x']));
    });
    await bench.open({ ...sketchOf(picture('a', 0, 0, 480, 320)), images: { photo: { hash: 'photo', mime: 'image/png' } } });
    await vi.waitFor(() => expect(there).toEqual([true]));
  });

  it('is never replaced by the empty page that the tool shows after an error', async () => {
    const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
    await bench.open({ type: 'sketch', elements: [null as unknown as DocNode] });
    bench.paste(text('p', 'Pasted', 6));
    await pause(60);
    expect(onedit).not.toHaveBeenCalled();
    errors.mockRestore();
  });
});
