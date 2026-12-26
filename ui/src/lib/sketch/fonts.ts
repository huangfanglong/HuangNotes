/**
 * The fonts of the app and of the user's computers, for the drawing tool. It
 * numbers its own few. All others are added to its lists by name, and a text in a
 * sketch names its font in the same way.
 */
import { FACES, faceCss, fonts, packedFace, type Face, type OwnFace } from '../faces';

/** One of the tool's own by number, any other by name. */
export type FontId = number | string;

interface Entry {
  metadata: {
    metrics: { unitsPerEm: number; ascender: number; descender: number; lineHeight: number };
    deprecated?: true;
    serverSide?: true;
    fallback?: true;
  };
  fontFaces: { fontFace: FontFace; toCSS(text: string): Promise<string> }[];
}

/** What the tool knows about fonts. */
export interface Lists {
  /** The names that styles have for them. */
  families: Record<string, FontId>;
  registered: Map<FontId, Entry>;
}

interface Drawn {
  type: string;
  fontFamily?: FontId;
}

/** A font of which only the name is known. */
const named = (name: string): OwnFace => ({ name, scale: 1, sans: false, loose: false, files: [] });

/**
 * While a text is written, the tool compares names of fonts without their quotes.
 * So they go without where a name can do that.
 */
function bare(css: string): string {
  return css.replace(/(["'])(.*?)\1/g, (quoted, _, name: string) => (/^[a-z_\u0080-\uffff][\w\u0080-\uffff-]*( [a-z_\u0080-\uffff][\w\u0080-\uffff-]*)*$/i.test(name) ? name : quoted));
}

let pen: CanvasRenderingContext2D | null = null;

/** How far the letters of a font reach up and down, as the browser knows it. */
function measure(css: string): Entry['metadata']['metrics'] {
  pen ??= document.createElement('canvas').getContext('2d')!;
  pen.font = `1000px ${css}`;
  const { fontBoundingBoxAscent: up, fontBoundingBoxDescent: down } = pen.measureText('x');
  // Fonts for formulas claim the height of several lines.
  const lineHeight = Math.min(2, Math.max(1.15, Math.round((up + down) / 10) / 100));
  return { unitsPerEm: 1000, ascender: up, descender: -down, lineHeight };
}

/** Fonts that were added, for all sketches: the tool has one list for them, too. */
const added = new Map<FontId, { face: Face; css: string }>();

export class SketchFonts {
  /** Those that the tool brings along and still offers. */
  readonly own: OwnFace[];

  constructor(readonly lists: Lists) {
    const offered = ({ metadata }: Entry) => !metadata.deprecated && !metadata.serverSide && !metadata.fallback;
    this.own = Object.entries(lists.families)
      .filter(([, id]) => typeof id === 'number' && lists.registered.has(id) && offered(lists.registered.get(id)!))
      .map(([name]) => named(name));
  }

  /** Makes a font known to the tool. */
  add(face: Face): FontId {
    const name = typeof face === 'string' ? face : face.name;
    const { families, registered } = this.lists;
    // It may be installed here as well.
    if (typeof families[name] === 'number') return families[name];
    const before = added.get(name);
    // The list of this computer doesn't know that the font was copied before.
    if (before && typeof face === 'object' && !face.files.length) return name;
    if (before) delete families[before.css];
    const css = bare(faceCss(face));
    added.set(name, { face, css });
    families[css] = name;
    registered.set(name, {
      // Measured when it is asked for, because the font may still be on its way.
      metadata: { get metrics() { return measure(css); } },
      // For SVG files that the tool exports. It also adds these fonts to the page if
      // they aren't there, so one is named that is.
      fontFaces: [...document.fonts].slice(0, 1).map((fontFace) => ({ fontFace, toCSS: (text) => packedFace(face, text) })),
    });
    return name;
  }

  /**
   * Adds what these elements name and nobody has described: a text can be pasted, or
   * come from a version of the app that didn't know this. Resolves when all their
   * fonts can be used.
   */
  async learn(elements: readonly Drawn[]): Promise<void> {
    const ids = new Set(elements.map((one) => (one.type === 'text' ? one.fontFamily : undefined)).filter((id) => typeof id === 'string'));
    for (const id of ids) if (!added.has(id)) this.add(Object.hasOwn(FACES, id) ? (id as Face) : named(id));
    const lacking = this.used(elements).filter((face) => !face.files.length);
    if (lacking.length) void this.#find(lacking).catch(() => {});
    await Promise.all([...ids].map((id) => this.ready(id)));
  }

  /** Looks for the files of fonts, in other notes and then on this computer. */
  async #find(faces: OwnFace[]): Promise<void> {
    const [used, installed] = await Promise.all([fonts.used(), fonts.installed()]);
    for (const { name } of faces) {
      const here = installed.find((font) => font.name === name);
      const found = used.find((face) => face.name === name) ?? (here && (await fonts.take(here)));
      if (found) await this.ready(this.add(found));
    }
  }

  /** Resolves when texts can be measured in the font, or it turned out not to be here. */
  async ready(id: FontId): Promise<void> {
    const css = added.get(id)?.css;
    if (css) await document.fonts.load(`10px ${css}`).catch(() => {});
  }

  face(id: FontId): Face {
    const own = () => Object.entries(this.lists.families).find(([, one]) => one === id)?.[0];
    return added.get(id)?.face ?? named(own() ?? String(id));
  }

  /** The fonts of these elements that another device may not have. */
  used(elements: readonly Drawn[]): OwnFace[] {
    const faces = new Set(elements.map((one) => (one.type === 'text' ? added.get(one.fontFamily!)?.face : undefined)));
    return [...faces].filter((face) => typeof face === 'object');
  }
}
