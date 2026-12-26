/** Typefaces for texts: those that come with the app, and fonts from the user's computers. */
import { call, dataUrl, desktop, mediaUrl } from './api';

export const FACES = {
  literata: { name: 'Literata', css: "'Literata Variable'", scale: 1 },
  source: { name: 'Source Serif', css: "'Source Serif 4 Variable'", scale: 1.03 },
  garamond: { name: 'EB Garamond', css: "'EB Garamond Variable'", scale: 1.12 },
  gentium: { name: 'Gentium Book', css: "'Gentium Book Plus'", scale: 1.05 },
  vollkorn: { name: 'Vollkorn', css: "'Vollkorn Variable'", scale: 1.04 },
  archivo: { name: 'Archivo', css: "'Archivo Variable'", scale: 0.95 },
  courier: { name: 'Courier', css: "'Courier New', Courier", scale: 1 },
} as const;

/** One style of a font: a file in the library, and the weights it can show. */
export interface FontFile {
  file: string;
  weight: [number, number];
  italic: boolean;
}

/**
 * A font from one of the user's computers. Its files are in the library, so every
 * device can show it. One without files can't be copied, and shows only where it
 * is installed.
 */
export interface OwnFace extends Traits {
  name: string;
  files: FontFile[];
}

interface Traits {
  /** Makes fonts look about as large as each other at the same size. */
  scale: number;
  /** Without serifs. */
  sans: boolean;
  /** Has loose accents but not the Vietnamese letters made with them; see styles/letters.css. */
  loose: boolean;
}

export type Face = keyof typeof FACES | OwnFace;

/** A font of this computer, before anything is set in it. */
export interface Installed extends Traits {
  name: string;
  /** Its name in its own script. */
  native?: string;
}

/** A typeface out of the library, or null if this version can't make sense of it. */
export function readFace(value: unknown): Face | null {
  if (typeof value === 'string') return Object.hasOwn(FACES, value) ? (value as keyof typeof FACES) : null;
  const { name, scale, sans, loose, files } = (value ?? {}) as Partial<OwnFace>;
  if (typeof name !== 'string' || !name.trim()) return null;
  return {
    name,
    scale: typeof scale === 'number' && scale >= 0.5 && scale <= 2 ? scale : 1,
    sans: sans === true,
    loose: loose === true,
    files: Array.isArray(files) ? files.filter(isFile) : [],
  };
}

function isFile(value: unknown): value is FontFile {
  const { file, weight } = (value ?? {}) as Partial<FontFile>;
  return typeof file === 'string' && /^[0-9a-f]{64}$/.test(file) && Array.isArray(weight) && weight.length === 2 && weight.every((w) => w >= 1 && w <= 1000);
}

export const faceName = (face: Face): string => (typeof face === 'string' ? FACES[face].name : face.name);
export const faceScale = (face: Face): number => (typeof face === 'string' ? FACES[face].scale : face.scale);
export const sameFace = (a: Face, b: Face): boolean => typeof a === typeof b && faceName(a) === faceName(b);

/** What stands in for a font that isn't here, and for letters it doesn't have. */
export const substitute = (face: OwnFace) => FACES[face.sans ? 'archivo' : 'literata'];

/** The value for `font-family`. */
export function faceCss(face: Face): string {
  if (typeof face === 'string') return FACES[face].css;
  const { name, css } = substitute(face);
  return [
    ...(face.loose ? [`'${name} Vietnamese'`] : []),
    ...(face.files.length ? [`"${stored(face.files)}"`] : []),
    // The font itself may be installed here as well, and is, where it has no files.
    `"${face.name.replace(/["\\\n\r\f]/g, ' ')}"`,
    css,
  ].join(', ');
}

export const ownFace = ({ name, scale, sans, loose }: Installed, files: FontFile[] = []): OwnFace => ({ name, scale, sans, loose, files });

/** The files of fonts that the page knows about, by the name they have in styles. */
const known = new Map<string, { file: FontFile; font: FontFace }[]>();

function fontFace(family: string, { file, weight, italic }: FontFile): FontFace {
  const style = italic ? 'italic' : 'normal';
  // Until it is there, the text shows in the next font of the list.
  const font = new FontFace(family, `url("${mediaUrl(file)}")`, { weight: weight.join(' '), style, display: 'swap' });
  document.fonts.add(font);
  return font;
}

/** Tells the page about the files of a font. It gets each one when a text first needs it. */
function stored(files: FontFile[]): string {
  const family = `note-font-${files.map(({ file }) => file.slice(0, 8)).join('-')}`;
  if (!known.has(family) && typeof FontFace !== 'undefined') {
    known.set(family, files.map((file) => ({ file, font: fontFace(family, file) })));
  }
  return family;
}

/** A file with upright letters of a normal weight. */
interface Letters {
  family: string;
  url: string;
  /** Which letters it has, as styles say it. */
  range: string;
}

const ALL = 'U+0-10FFFF';

/** The files of a typeface that comes with the app. Only its styles know them. */
function included(family: string): Letters[] {
  const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules].map((rule) => ({ rule, base: sheet.href ?? location.href })));
  return rules.flatMap(({ rule, base }) => {
    if (!(rule instanceof CSSFontFaceRule)) return [];
    const read = (name: string) => rule.style.getPropertyValue(name).replace(/^["']|["']$/g, '');
    const [from = 400, to = from] = read('font-weight').split(' ').map(Number);
    const url = /url\(["']?(.*?)["']?\)/.exec(read('src'))?.[1];
    if (read('font-family') !== family || read('font-style') === 'italic' || from > 400 || to < 400 || !url) return [];
    return [{ family, url: new URL(url, base).href, range: read('unicode-range') || ALL }];
  });
}

function filesOf(face: Face): Letters[] {
  const named = ({ css }: { css: string }) => included(css.slice(1, -1));
  if (typeof face === 'string') return named(FACES[face]);
  const upright = face.files.filter(({ italic }) => !italic);
  const file = upright.find(({ weight: [from, to] }) => from <= 400 && to >= 400) ?? upright[0] ?? face.files[0];
  if (!file) return named(substitute(face));
  const own = { family: stored(face.files), url: mediaUrl(file.file), range: ALL };
  return [...(face.loose ? included(`${substitute(face).name} Vietnamese`) : []), own];
}

function has(range: string, letter: string): boolean {
  const code = letter.codePointAt(0)!;
  return range.split(',').some((part) => {
    const [from, to = from] = part.trim().slice(2).split('-').map((number) => parseInt(number, 16));
    return code >= from! && code <= to!;
  });
}

/** Styles that hold a typeface themselves, for a picture that is shown outside of the app. */
export async function packedFace(face: Face, text: string): Promise<string> {
  const files = filesOf(face).filter(({ range }) => [...text].some((letter) => has(range, letter)));
  const rules = files.map(async ({ family, url, range }) => {
    const response = await fetch(url);
    if (!response.ok) return '';
    return `@font-face { font-family: '${family}'; unicode-range: ${range}; src: url(${await dataUrl(await response.blob())}); }`;
  });
  return (await Promise.all(rules)).join('\n');
}

/** Asks once more for files that weren't on this device yet when a text needed them. */
export function retryFonts(): void {
  for (const [family, styles] of known) {
    for (const style of styles.filter(({ font }) => font.status === 'error')) {
      document.fonts.delete(style.font);
      style.font = fontFace(family, style.file);
      // A sketch draws its texts itself, so the page wouldn't know that they need it.
      style.font.load().catch(() => {});
    }
  }
}

/** Whether a page can show a font. Windows is content with files that a browser refuses. */
async function readable(files: FontFile[]): Promise<boolean> {
  const family = stored(files);
  const styles = known.get(family) ?? [];
  const done = await Promise.allSettled(styles.map(({ font }) => font.load()));
  if (done.every(({ status }) => status === 'fulfilled')) return true;
  for (const { font } of styles) document.fonts.delete(font);
  known.delete(family);
  return false;
}

export const fonts = {
  /** What is installed here. A page in a browser isn't told. */
  installed: (): Promise<Installed[]> => (desktop ? call<Installed[]>('font.list') : Promise.resolve([])),

  /** Fonts that came into the library with some note, perhaps from another computer. */
  async used(): Promise<OwnFace[]> {
    const faces = (await call<unknown[]>('font.used')).map(readFace);
    const byName = new Map(faces.filter((face) => face && typeof face === 'object').map((face) => [faceName(face!), face as OwnFace]));
    return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name));
  },

  /** Copies an installed font into the library, if its maker allows it and other devices could show it. */
  async take(font: Installed): Promise<OwnFace> {
    const files = await call<FontFile[]>('font.take', { name: font.name });
    return ownFace(font, files.length && (await readable(files)) ? files : []);
  },
};
