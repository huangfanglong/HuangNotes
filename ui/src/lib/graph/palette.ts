/** The colours and type of the page, for drawing on a canvas. */
import { shape } from '../icons';
import { CLOTHS } from '../state/settings.svelte';
import { pixels, token } from './board/type.svelte';

export interface Palette {
  page: string;
  well: string;
  strong: string;
  ink: string;
  ink2: string;
  ink3: string;
  accent: string;
  tint: string;
  /** Each cloth in the shade that can be seen on the page. */
  cloths: Record<string, string>;
  family: string;
  /** Sizes in pixels. */
  small: number;
  text: number;
}

export function readPalette(host: Element): Palette {
  const read = (name: string) => token(name, host);
  const probe = host.appendChild(document.createElement('i'));
  probe.hidden = true;
  const cloths: Record<string, string> = {};
  for (const name of Object.keys(CLOTHS)) {
    probe.dataset.cloth = name;
    cloths[name] = token('--cloth-mark', probe);
  }
  probe.remove();
  return {
    page: read('--page'),
    well: read('--well'),
    strong: read('--line-strong'),
    ink: read('--ink'),
    ink2: read('--ink-2'),
    ink3: read('--ink-3'),
    accent: read('--accent'),
    tint: read('--tint'),
    cloths,
    family: read('--sans'),
    small: pixels('--t-1'),
    text: pixels('--t-2'),
  };
}

/** Calls `run` when the theme or the accent changes. */
export function watchPalette(run: () => void): () => void {
  const watch = new MutationObserver(run);
  watch.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-accent'] });
  return () => watch.disconnect();
}

const paths = new Map<string, Path2D>();

/** An icon as a path in a square of 256. */
export function iconPath(name: string): Path2D {
  let path = paths.get(name);
  if (!path) {
    path = new Path2D([...shape(name).matchAll(/ d="([^"]+)"/g)].map((match) => match[1]).join(''));
    paths.set(name, path);
  }
  return path;
}
