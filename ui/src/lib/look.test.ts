import { readFileSync } from 'node:fs';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Note } from './types';

const core = vi.hoisted(() => ({ call: vi.fn() }));
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), call: core.call }));

import { faceCss, fonts, readFace, sameFace, type OwnFace } from './faces';
import { lookStyle, measureFor, readLook, textWidth, widest, type Look } from './look';
import { NoteSession } from './state/session.svelte';
import { settings } from './state/settings.svelte';

const hash = (digit: string) => digit.repeat(64);
const georgia: OwnFace = {
  name: 'Georgia',
  scale: 1.02,
  sans: false,
  loose: true,
  files: [
    { file: hash('a'), weight: [400, 400], italic: false },
    { file: hash('b'), weight: [700, 700], italic: false },
  ],
};

describe('a typeface', () => {
  it('is taken from the library only if it makes sense', () => {
    expect(readFace('garamond')).toBe('garamond');
    expect(readFace(georgia)).toEqual(georgia);
    for (const odd of ['comic', 'toString', '', null, undefined, 7, [], {}, { name: ' ' }, { files: [] }]) expect(readFace(odd)).toBeNull();
    // What is wrong with it is left out, and its name still counts.
    const odd = { name: 'Georgia', scale: 90, files: [{ file: '../library.db', weight: [400, 400] }, { file: hash('a'), weight: [0, 400] }, 'x'] };
    expect(readFace(odd)).toEqual({ name: 'Georgia', scale: 1, sans: false, loose: false, files: [] });
  });

  it('shows from the library first, then where it is installed, then in one of ours', () => {
    const plain = { scale: 1, sans: false, loose: false, files: [] };
    expect(faceCss('courier')).toBe("'Courier New', Courier");
    expect(faceCss({ ...georgia, loose: false })).toBe(`"note-font-aaaaaaaa-bbbbbbbb", "Georgia", 'Literata Variable'`);
    expect(faceCss({ ...plain, name: 'Private', sans: true })).toBe(`"Private", 'Archivo Variable'`);
    // Accents that would end up beside their letters.
    expect(faceCss({ ...georgia, files: [] })).toBe(`'Literata Vietnamese', "Georgia", 'Literata Variable'`);
    // A name from elsewhere can't get out of its quotes.
    expect(faceCss({ ...plain, name: 'x"; color: red \\' })).toBe(`"x ; color: red  ", 'Literata Variable'`);
  });

  it('is the same with or without its files', () => {
    expect(sameFace(georgia, { ...georgia, files: [] })).toBe(true);
    expect(sameFace({ ...georgia, name: 'Literata' }, 'literata')).toBe(false);
  });

  it('stays on its computer when a page can not show all of it', async () => {
    const page = new Set<unknown>();
    vi.stubGlobal('document', { fonts: page });
    vi.stubGlobal('FontFace', class {
      constructor(readonly family: string, readonly source: string) {}
      load = async () => {
        if (this.source.includes(hash('d'))) throw new Error('refused');
      };
    });
    const files = [...georgia.files, { file: hash('d'), weight: [400, 400] as [number, number], italic: true }];
    core.call.mockResolvedValueOnce(georgia.files).mockResolvedValueOnce(files).mockResolvedValueOnce([]);
    expect(await fonts.take(georgia)).toEqual(georgia);
    expect(core.call).toHaveBeenLastCalledWith('font.take', { name: 'Georgia' });
    expect(page.size).toBe(2);
    // One of three can't be read, so the page forgets all three.
    expect((await fonts.take(georgia)).files).toEqual([]);
    expect(page.size).toBe(2);
    // Its maker said no.
    expect((await fonts.take(georgia)).files).toEqual([]);
    vi.unstubAllGlobals();
  });

  it('is listed once, even if two computers brought it along', async () => {
    core.call.mockResolvedValueOnce([georgia, { ...georgia, files: [{ file: hash('c'), weight: [400, 400], italic: false }] }, 'x', { ...georgia, name: 'Cambria' }]);
    expect((await fonts.used()).map((face) => face.name)).toEqual(['Cambria', 'Georgia']);
  });
});

describe('text settings', () => {
  it('keep to their limits, whatever another device sends', () => {
    expect(readLook({ size: 900, leading: 0, measure: '66', justify: 'yes', paragraphs: 'none', face: 'x', inside: true })).toEqual({ size: 32, leading: 1.3, inside: true });
    expect(readLook(null)).toEqual({});
    expect([5, 120, 9999, 'full', 'wide', NaN].map((measure) => readLook({ measure }).measure)).toEqual([45, 120, 1000, 'full', undefined, undefined]);
  });

  it('become styles', () => {
    expect(lookStyle({ face: 'garamond', size: 20, leading: 1.5, measure: 60, paragraphs: 'space', justify: false })).toBe(
      "--face: 'EB Garamond Variable'; --text-size: 22.4px; --leading: 1.5; --measure: 60",
    );
  });
});

describe('the page width', () => {
  const look = (more: Partial<Look> = {}): Look => ({ face: 'literata', size: 20, leading: 1.7, measure: 66, paragraphs: 'space', justify: false, ...more });

  it('ends at the edges of the page', () => {
    // 1000 pixels less 50 at both sides, and letters of 9.36.
    expect(widest(1000, look())).toBe(96);
    expect(widest(1000, look({ size: 32 }))).toBe(60);
    // On a large page the edges stop growing, on a small one they stay.
    expect([widest(2400, look()), widest(400, look())]).toEqual([242, 36]);
  });

  it('is known in pixels', () => {
    expect([textWidth(1000, look()), textWidth(2000, look())].map(Math.round)).toEqual([618, 618]);
    expect([textWidth(1000, look({ measure: 'full' })), textWidth(1000, look({ measure: 500 }))]).toEqual([900, 900]);
  });

  it('follows an edge that is dragged', () => {
    const drag = (by: number, from: Partial<Look> = {}) => measureFor(textWidth(1000, look(from)) + 2 * by, 1000, look(from));
    expect(drag(0)).toBeCloseTo(66, 9);
    // Both edges move, so 46.8 pixels are 10 characters.
    expect([drag(46.8), drag(-46.8)].map(Math.round as (n: unknown) => number)).toEqual([76, 56]);
    expect([drag(141), drag(900)]).toEqual(['full', 'full']);
    expect(drag(-500)).toBe(45);
    // From the full width the text gets narrower at once.
    expect(Math.round(drag(-46.8, { measure: 'full' }) as number)).toBe(86);
  });

  it('goes by the same numbers as the styles', () => {
    const css = readFileSync(new URL('../styles/manuscript.css', import.meta.url), 'utf8');
    expect(css).toContain('--edge: clamp(28px, 5cqw, 64px);');
    expect(css).toContain('--gutter: max(var(--edge), (100cqw - var(--column)) / 2);');
    expect(css).toContain('--column: calc(var(--measure, 66) * 0.468em);');
    expect(lookStyle(look({ measure: 'full' }))).toContain('--measure: 9999');
  });
});

describe('a note', () => {
  const crumb = (id: string, look?: object, kind = 'text') => ({ id, title: id, kind, hasChildren: true, icon: null, color: null, outside: false, look });
  const open = async (more: object) => {
    core.call.mockResolvedValueOnce({ id: 'n', title: 'N', kind: 'text', meta: {}, places: [[]], locked: false, trashed: false, content: {}, hash: 'h', ...more } as unknown as Note);
    const session = new NoteSession('n');
    await session.load();
    return session;
  };

  beforeEach(() => {
    vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} });
    core.call.mockReset();
    core.call.mockResolvedValue(null);
    Object.assign(settings.all, { face: 'literata', size: 19, leading: 1.7, measure: 66, indent: 'books', justify: false });
  });

  it('looks as in the settings until it is given its own', async () => {
    const session = await open({});
    expect(session.look).toEqual({ face: 'literata', size: 19, leading: 1.7, measure: 66, paragraphs: 'space', justify: false });
    expect([session.own, session.model]).toEqual([{}, null]);
    settings.all.size = 22;
    expect(session.look.size).toBe(22);

    await session.setLook({ size: 16, justify: true });
    expect(core.call).toHaveBeenLastCalledWith('note.meta', { id: 'n', changes: { look: { size: 16, justify: true } } });
    settings.all.size = 24;
    expect([session.look.size, session.look.justify, session.look.leading]).toEqual([16, true, 1.7]);

    // One thing is as usual again, then all of it.
    await session.setLook({ size: undefined });
    expect([session.look.size, session.look.justify]).toEqual([24, true]);
    await session.setLook({ justify: undefined });
    expect(core.call).toHaveBeenLastCalledWith('note.meta', { id: 'n', changes: { look: null } });
  });

  it('follows the nearest note above that has a say', async () => {
    const places = [[crumb('Book', { size: 21, face: georgia, paragraphs: 'space' }, 'book'), crumb('Part', { size: 17, inside: true }), crumb('Chapter')]];
    const session = await open({ places, meta: { look: { leading: 1.4 } } });
    expect(session.look).toMatchObject({ face: georgia, size: 17, leading: 1.4, measure: 66, paragraphs: 'space' });
    expect(session.model?.title).toBe('Part');
  });

  it('is set as a book inside one', async () => {
    expect((await open({ places: [[crumb('Book', undefined, 'book')]] })).look.paragraphs).toBe('indent');
    expect((await open({ kind: 'book' })).look.paragraphs).toBe('indent');
    // People and places in a book are ordinary notes.
    expect((await open({ places: [[crumb('Book', undefined, 'book')]], meta: { include: false } })).look.paragraphs).toBe('space');
  });

  it('shows what is being tried out and forgets it again', async () => {
    const session = await open({ meta: { look: { size: 16 } } });
    session.trying = { size: 30, face: 'vollkorn' };
    expect([session.look.size, session.look.face]).toEqual([30, 'vollkorn']);
    expect(session.own).toEqual({ size: 16 });
    session.trying = null;
    expect([session.look.size, session.look.face]).toEqual([16, 'literata']);
  });
});

describe('the typeface of all notes', () => {
  beforeEach(() => core.call.mockReset());

  it('goes along to the other devices', async () => {
    vi.useFakeTimers();
    core.call.mockResolvedValue(null);
    await settings.setFace(georgia);
    expect(core.call).toHaveBeenLastCalledWith('setting.set', { key: 'typeface', value: georgia });
    vi.useRealTimers();
  });

  it('comes from the device that chose last', async () => {
    const answers: Record<string, unknown> = { 'local.get': { face: 'garamond', size: 23, gone: 1 }, 'setting.get': null };
    core.call.mockImplementation(async (command: string) => answers[command]);
    await settings.load();
    expect([settings.all.face, settings.all.size, 'gone' in settings.all]).toEqual(['garamond', 23, false]);
    answers['setting.get'] = georgia;
    await settings.followFace();
    expect(settings.all.face).toEqual(georgia);
    // A newer version may know typefaces that this one doesn't.
    answers['setting.get'] = 'baskerville';
    await settings.followFace();
    expect(settings.all.face).toEqual(georgia);
  });
});
