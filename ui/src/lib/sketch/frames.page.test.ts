/** Frames in the drawing tool itself, drawn and moved with the pointer. */
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';

vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), call: async () => [], mediaUrl: (hash: string) => `media:${hash}` }));
vi.mock('@excalidraw/excalidraw/index.css', () => ({}));
vi.mock('canvas-roundrect-polyfill', () => ({}));

import { Bench, box, pause, picture, sketchOf, standIns, strokes, text, type Shape } from './testing';

const bench = new Bench();
const of = (type: string) => bench.saved().elements.filter((one) => one.type === type);
const place = ({ x, y, width, height }: Shape) => [x, y, width, height].map((side) => Math.round(side * 100) / 100);
const frames = () => of('frame').map(place);
const frame = () => of('frame')[0]!;

async function draw(...places: [number, number][]) {
  bench.press('f');
  await pause();
  await bench.pointer(...places);
}

/** A new frame is selected. A click beside everything ends that. */
const beside = () => bench.pointer([-150, -150]);

beforeAll(standIns);
afterEach(() => bench.close());

describe('a frame', () => {
  it('fits exactly around a picture that it was only roughly drawn around', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 480, 320)));
    await draw([-12, 9], [200, 200], [470, 333]);
    expect(frames()).toEqual([[0, 0, 480, 320]]);
    expect(frame().customData).toEqual({ fit: true });
    expect(of('image')[0]!.frameId).toBe(frame().id);
  });

  it('needs no more than a click on a picture or a text', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 200, 100), text('t', 'Harbour', 5, [300, 0, 70, 25])));
    await draw([90, 40]);
    await draw([330, 12]);
    // A text has a margin and half of the line.
    expect(frames()).toEqual([[0, 0, 200, 100], [287, -13, 96, 51]]);
  });

  it('stays as it is drawn around nothing, or a part of a picture', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 480, 320)));
    await draw([100, 100], [300, 200]);
    await draw([500, 0], [560, 80]);
    expect(frames()).toEqual([[100, 100, 200, 100], [500, 0, 60, 80]]);
    expect(of('image')[0]!.frameId).toBeNull();
  });

  it('goes along with the picture that fills it', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 200, 100)));
    await draw([90, 40]);
    await beside();
    await bench.pointer([60, 50], [90, 60], [360, 250]);
    expect([frames()[0], place(of('image')[0]!)]).toEqual([[300, 200, 200, 100], [300, 200, 200, 100]]);
    // By its corner, which keeps the proportions. The picture is what is still selected.
    await bench.pointer([501, 301], [480, 290], [451, 276]);
    const [, , width, height] = place(of('image')[0]!);
    expect(width! / height!).toBeCloseTo(2);
    expect(width).toBeLessThan(160);
    expect(frames()[0]).toEqual([300, 200, width, height]);
  });

  it('keeps the size that it is given by hand', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 200, 100), picture('b', 300, 0, 200, 100)));
    await draw([90, 40]);
    await bench.pointer([204, 104], [220, 120], [234, 144]);
    expect(frames()).toEqual([[0, 0, 230, 140]]);
    expect(frame().customData).toEqual({ fit: false });
    // Until it is to fit again.
    bench.at.querySelector<HTMLInputElement>('.fit input')!.click();
    await pause(20);
    expect(frames()).toEqual([[0, 0, 200, 100]]);
    // Over another picture it fits around both.
    await bench.pointer([204, 104], [300, 110], [510, 112]);
    expect(frames()).toEqual([[0, 0, 500, 100]]);
    expect(of('image').map((one) => one.frameId)).toEqual([frame().id, frame().id]);
  });

  it('lets one of several things go, and closes around the rest', async () => {
    await bench.open(sketchOf(box('a', 0, 0, 100, 60), picture('b', 200, 0, 200, 60)));
    await draw([-20, -20], [200, 40], [410, 70]);
    // The box has a margin, the picture has none.
    expect(frames()).toEqual([[-13, -13, 413, 86]]);
    await beside();
    await bench.pointer([300, 30], [330, 120], [340, 330]);
    expect(frames()).toEqual([[-13, -13, 126, 86]]);
    expect(of('image')[0]).toMatchObject({ y: 300, frameId: null });
  });

  it('does not cut off what leads out of it', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 200, 100), picture('b', 400, 0, 200, 100)));
    await draw([90, 40]);
    // An arrow to something else, a stroke across the edge, and one on the picture.
    for (const [tool, ...places] of [['a', [150, 50], [250, 50], [390, 50]], ['p', [50, 80], [60, 110], [70, 140]], ['p', [20, 20], [30, 30], [40, 40]]] as const) {
      bench.press(tool);
      await pause();
      await bench.pointer(...(places as unknown as [number, number][]));
    }
    expect(of('arrow')[0]!.frameId).toBeNull();
    expect(of('freedraw').map((one) => one.frameId)).toEqual([null, frame().id]);
    expect(frames()).toEqual([[0, 0, 200, 100]]);
  });

  it('keeps an arrow that was framed with the rest', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 200, 100), box('b', 400, 20, 100, 60)));
    bench.press('a');
    await pause();
    await bench.pointer([340, 50], [300, 50], [230, 50]);
    await draw([-5, -5], [200, 60], [370, 110]);
    await beside();
    expect(of('arrow')[0]!.frameId).toBe(frame().id);
    expect(frames()[0]![2]).toBeGreaterThan(340);
  });

  it('fits from the menu, too', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 200, 100)));
    await bench.pointer([90, 40]);
    bench.at.querySelector('canvas.interactive')!.dispatchEvent(new MouseEvent('contextmenu', { clientX: 600, clientY: 450, button: 2, bubbles: true, cancelable: true }));
    const entry = () => [...bench.at.querySelectorAll<HTMLElement>('.context-menu-item')].find((one) => one.textContent!.includes('Wrap selection in frame'));
    await vi.waitFor(() => expect(entry()).toBeTruthy());
    entry()!.click();
    await pause(30);
    expect(frames()).toEqual([[0, 0, 200, 100]]);
    expect(frame()).toMatchObject({ strokeColor: '#bbb', customData: { fit: true } });
  });

  it('is one step for undo', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 480, 320)));
    await draw([-12, 9], [200, 200], [470, 333]);
    bench.press('z', { ctrlKey: true });
    await pause(20);
    expect([frames(), of('image')[0]!.frameId]).toEqual([[], null]);
    bench.press('z', { ctrlKey: true, shiftKey: true });
    await pause(20);
    expect(frames()).toEqual([[0, 0, 480, 320]]);
  });
});

describe('the line of a frame', () => {
  const colour = (title: string) => bench.at.querySelector<HTMLElement>(`.panelColumn .color-picker__button[title="${title}"]`)!;
  const slider = () => bench.at.querySelector<HTMLInputElement>('.panelColumn .range-input')!;

  it('has the colour and the thickness that are chosen', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 480, 320)));
    await draw([200, 150]);
    strokes.length = 0;
    colour('#1971c2').click();
    await pause(20);
    slider().value = '9';
    slider().dispatchEvent(new Event('input', { bubbles: true }));
    slider().dispatchEvent(new Event('change', { bubbles: true }));
    await pause(20);
    expect(frame()).toMatchObject({ strokeColor: '#1971c2', strokeWidth: 9, customData: { fit: true, line: true } });
    expect(strokes).toContain('#1971c2 9');
    // Also where a note shows the sketch.
    await vi.waitFor(() => expect(bench.saved().preview).toMatch(/<rect [^>]*stroke="#1971c2" stroke-width="9"/), 2000);
  });

  it('can be chosen before the frame is drawn, and leaves other shapes alone', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 480, 320), box('b', 600, 0, 100, 60)));
    bench.press('f');
    await vi.waitFor(() => expect(colour('#e03131')).toBeTruthy());
    colour('#e03131').click();
    await pause(20);
    await bench.pointer([200, 150]);
    expect(frame()).toMatchObject({ strokeColor: '#e03131', strokeWidth: 2 });
    bench.press('r');
    await pause();
    await bench.pointer([600, 100], [650, 130], [700, 160]);
    expect(of('rectangle').map((one) => one.strokeColor)).toEqual(['#1e1e1e', '#1e1e1e']);
  });

  it('goes with the colour of shapes only if it is selected with them', async () => {
    await bench.open(sketchOf(picture('a', 0, 0, 480, 320), box('b', 600, 0, 100, 60)));
    // The box alone, by its edge.
    await bench.pointer([600, 30]);
    colour('#e03131').click();
    await pause(20);
    await draw([200, 150]);
    expect([of('rectangle')[0]!.strokeColor, frame().strokeColor, frame().customData]).toEqual(['#e03131', '#bbb', { fit: true }]);
    // Everything.
    bench.press('a', { ctrlKey: true });
    await pause(20);
    colour('#2f9e44').click();
    await pause(20);
    expect([of('rectangle')[0]!.strokeColor, frame().strokeColor]).toEqual(['#2f9e44', '#2f9e44']);
  });

  it('is the one of the tool as long as none is chosen', async () => {
    // As "Wrap selection in frame" made them before.
    const old = { ...box('f', 0, 0, 100, 60), type: 'frame', strokeColor: '#1e1e1e', strokeWidth: 2 };
    await bench.open(sketchOf(old));
    expect(strokes).toContain('#bbb 2');
    expect(strokes).not.toContain('#1e1e1e 2');
    expect(bench.onedit).not.toHaveBeenCalled();
  });
});
