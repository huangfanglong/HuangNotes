/** The drawing tool itself in a test, on a page of 1200 by 900 without letters or colours. */
import { expect, vi } from 'vitest';
import type { DocNode } from '../types';
import type { Sketch } from './excalidraw';

export type Shape = DocNode & { type: string; customData?: object } & Record<'x' | 'y' | 'width' | 'height', number>;

export const pause = (ms = 0) => new Promise((done) => setTimeout(done, ms));

const shape = (id: string, type: string, box: number[], more: object) =>
  ({ id, type, x: box[0], y: box[1], width: box[2], height: box[3], version: 2, ...more }) as unknown as DocNode;
export const text = (id: string, words: string, fontFamily: unknown, box = [0, 0, 200, 25]) =>
  shape(id, 'text', box, { text: words, originalText: words, fontSize: 20, fontFamily, lineHeight: 1.25 });
export const picture = (id: string, ...box: number[]) => shape(id, 'image', box, { fileId: 'photo', status: 'saved' });
export const box = (id: string, ...at: number[]) => shape(id, 'rectangle', at, {});
export const sketchOf = (...elements: DocNode[]): DocNode => ({ type: 'sketch', elements });

/** Lines that were drawn on the page: their colour and thickness. */
export const strokes: string[] = [];

/** What a page has in a browser, and this one doesn't. */
export function standIns(): void {
  HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement) {
    const pen: Record<string, unknown> = {
      canvas: this,
      measureText: (words: string) => ({ width: words.length * 10, fontBoundingBoxAscent: 900, fontBoundingBoxDescent: 300 }),
      stroke: () => strokes.push(`${pen.strokeStyle} ${pen.lineWidth}`),
    };
    return new Proxy(pen, { get: (known, name: string) => known[name] ?? (() => undefined) });
  } as never;
  Object.defineProperty(document, 'fonts', {
    value: Object.assign(new Set(), { check: () => true, load: async () => [], addEventListener() {}, removeEventListener() {} }),
  });
  vi.stubGlobal('FontFace', class {
    status = 'loaded';
    style = 'normal';
    weight = '400';
    unicodeRange = 'U+0-10FFFF';
    constructor(readonly family: string) {}
    load = async () => this;
  });
  vi.stubGlobal('Path2D', class {});
  Object.defineProperties(HTMLElement.prototype, { clientWidth: { get: () => 1200 }, clientHeight: { get: () => 900 } });
  HTMLElement.prototype.getBoundingClientRect = function () {
    // The name above a frame can be clicked, but shouldn't be everywhere.
    return this.id.includes('frame-name') ? new DOMRect() : new DOMRect(0, 0, 1200, 900);
  };
  HTMLElement.prototype.hidePopover = function () {
    this.dispatchEvent(Object.assign(new Event('beforetoggle'), { newState: 'closed' }));
  };
  document.elementFromPoint = () => document.querySelector('canvas.interactive');
}

/** An open sketch. Places are those of the sketch, whose middle is the middle of the page. */
export class Bench {
  at!: HTMLElement;
  sketch!: Sketch;
  onedit = vi.fn<(read: () => DocNode) => void>();
  #middle = [0, 0];

  async open(content: DocNode, meanwhile?: DocNode): Promise<void> {
    // Only now, because the tool looks at the page while it is being loaded.
    const { openSketch } = await import('./excalidraw');
    const all = (content.elements ?? []) as Shape[];
    const middle = (from: 'x' | 'y', size: 'width' | 'height') =>
      all.length ? (Math.min(...all.map((one) => one?.[from])) + Math.max(...all.map((one) => one?.[from] + one?.[size]))) / 2 : 0;
    this.#middle = [middle('x', 'width'), middle('y', 'height')];
    this.at = document.body.appendChild(document.createElement('div'));
    this.sketch = await openSketch(this.at, content, false, this.onedit);
    if (meanwhile) await this.sketch.show(meanwhile);
    await vi.waitFor(() => expect(this.at.querySelector('canvas.interactive')).toBeTruthy());
    await pause(30);
  }

  close(): void {
    this.sketch.close();
    this.at.remove();
    this.onedit.mockReset();
    strokes.length = 0;
  }

  /** What would be saved now. */
  saved = () => this.onedit.mock.lastCall![0]() as DocNode & { elements: Shape[] };
  edited = () => vi.waitFor(() => expect(this.onedit).toHaveBeenCalled());

  press(key: string, more: KeyboardEventInit = {}): void {
    this.at.querySelector('.excalidraw')!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, ...more }));
  }

  /** Presses at the first place, goes to the others and lets go at the last. */
  async pointer(...places: [x: number, y: number][]): Promise<void> {
    const canvas = this.at.querySelector('canvas.interactive')!;
    const send = (type: string, [x, y]: [number, number]) => {
      const [clientX, clientY] = [x - this.#middle[0]! + 600, y - this.#middle[1]! + 450];
      canvas.dispatchEvent(new PointerEvent(type, { clientX, clientY, button: 0, buttons: 1, pointerId: 1, pointerType: 'mouse', bubbles: true }));
    };
    send('pointermove', places[0]!);
    send('pointerdown', places[0]!);
    await pause();
    for (const place of places.slice(1)) {
      send('pointermove', place);
      await pause(20);
    }
    send('pointerup', places.at(-1)!);
    await pause(20);
  }

  paste(...elements: DocNode[]): void {
    const words = JSON.stringify({ type: 'excalidraw/clipboard', elements });
    const clipboardData = { getData: (type: string) => (type === 'text/plain' ? words : ''), types: ['text/plain'], files: [], items: [] };
    this.at.querySelector<HTMLElement>('.excalidraw')!.focus();
    document.dispatchEvent(Object.assign(new Event('paste', { bubbles: true, cancelable: true }), { clipboardData }));
  }
}
