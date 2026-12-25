import { call } from '../api';

/** The one colour of the interface. */
export const ACCENTS = { pine: 'Pine', slate: 'Slate', ink: 'Ink blue', mulberry: 'Mulberry', graphite: 'Graphite' } as const;
export type Accent = keyof typeof ACCENTS;

/** Colours of covers without a picture. */
export const CLOTHS = {
  pine: 'Pine',
  ink: 'Ink blue',
  oxblood: 'Oxblood',
  mulberry: 'Mulberry',
  umber: 'Umber',
  slate: 'Slate',
  sage: 'Sage',
  clay: 'Clay',
  linen: 'Linen',
} as const;
export type Cloth = keyof typeof CLOTHS;

/** The cover of a book; one without a colour is bound in slate. */
export function clothOf(name: unknown): Cloth {
  return typeof name === 'string' && Object.hasOwn(CLOTHS, name) ? (name as Cloth) : 'slate';
}

export const FACES = {
  literata: { name: 'Literata', css: "'Literata Variable'", scale: 1 },
  source: { name: 'Source Serif', css: "'Source Serif 4 Variable'", scale: 1.03 },
  garamond: { name: 'EB Garamond', css: "'EB Garamond Variable'", scale: 1.12 },
  gentium: { name: 'Gentium Book', css: "'Gentium Book Plus'", scale: 1.05 },
  vollkorn: { name: 'Vollkorn', css: "'Vollkorn Variable'", scale: 1.04 },
  archivo: { name: 'Archivo', css: "'Archivo Variable'", scale: 0.95 },
  courier: { name: 'Courier', css: "'Courier New', Courier", scale: 1 },
} as const;
export type Face = keyof typeof FACES;

export interface Settings {
  theme: 'system' | 'light' | 'dark';
  accent: Accent;
  face: Face;
  /** Size of the manuscript in pixels. */
  size: number;
  leading: number;
  /** Characters in a line. */
  measure: number;
  /** Where the first line of a paragraph is indented. Elsewhere there is space between paragraphs. */
  indent: 'books' | 'everywhere' | 'nowhere';
  justify: boolean;
  quotes: 'curly' | 'german' | 'french' | 'cjk' | 'straight';
  dashes: boolean;
  spelling: boolean;
  /** Dims everything but the paragraph being written. */
  dim: boolean;
  /** Keeps the line being written at the same height. */
  typewriter: boolean;
  /** Words a day, or 0. */
  dailyGoal: number;
  sidebarWidth: number;
  sidebar: boolean;
  aside: boolean;
  asideTab: 'details' | 'links' | 'history' | 'comments';
  unfolded: string[];
  /** The note the tree is narrowed to, or `root`. */
  shelf: string;
  /** The notes in the tabs, and which tab is in front. */
  tabs: string[];
  tab: number;
}

const DEFAULTS: Settings = {
  theme: 'system',
  accent: 'pine',
  face: 'literata',
  size: 19,
  leading: 1.7,
  measure: 66,
  indent: 'books',
  justify: false,
  quotes: 'curly',
  dashes: true,
  spelling: true,
  dim: false,
  typewriter: false,
  dailyGoal: 0,
  sidebarWidth: 276,
  sidebar: true,
  aside: false,
  asideTab: 'details',
  unfolded: [],
  shelf: 'root',
  tabs: [],
  tab: 0,
};

/** Choices for this device. Changes are stored a moment later. */
class SettingsStore {
  all = $state<Settings>({ ...DEFAULTS });
  #pending: ReturnType<typeof setTimeout> | undefined;

  async load(): Promise<void> {
    const saved = await call<Partial<Settings> | null>('local.get', { key: 'interface' });
    // Settings of an older version that are no longer in use are dropped.
    const known = Object.entries(saved ?? {}).filter(([name]) => name in DEFAULTS);
    this.all = { ...DEFAULTS, ...Object.fromEntries(known) };
  }

  /** How paragraphs are told apart in a text of this kind. */
  paragraphs(inBook: boolean): 'indent' | 'space' {
    const { indent } = this.all;
    return indent === 'everywhere' || (indent === 'books' && inBook) ? 'indent' : 'space';
  }

  set<K extends keyof Settings>(name: K, value: Settings[K]): void {
    this.all[name] = value;
    clearTimeout(this.#pending);
    this.#pending = setTimeout(() => void this.flush(), 400);
  }

  async flush(): Promise<void> {
    clearTimeout(this.#pending);
    this.#pending = undefined;
    await call('local.set', { key: 'interface', value: $state.snapshot(this.all) });
  }
}

export const settings = new SettingsStore();
