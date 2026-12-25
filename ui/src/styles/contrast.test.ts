import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

/** Reads the custom properties of the rule with exactly this selector. */
function rule(css: string, selector: string): Record<string, string> {
  const at = css.indexOf(`\n${selector} {`);
  if (at < 0) throw new Error(`no rule for ${selector}`);
  const body = css.slice(at, css.indexOf('\n}', at));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2]]));
}

function luminance(color: string): number {
  const [l, c, h] = color.match(/oklch\(([\d.]+) ([\d.]+) ([\d.]+)\)/)!.slice(1).map(Number) as [number, number, number];
  const a = c * Math.cos((h * Math.PI) / 180);
  const b = c * Math.sin((h * Math.PI) / 180);
  const L = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const M = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const S = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const clip = (x: number) => Math.min(1, Math.max(0, x));
  const red = clip(4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S);
  const green = clip(-1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S);
  const blue = clip(-0.0041960863 * L - 0.7034186147 * M + 1.7076147010 * S);
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p) as [number, number];
  return (x + 0.05) / (y + 0.05);
}

const read = (name: string) => `\n${readFileSync(new URL(name, import.meta.url), 'utf8')}`;
const tokens = read('./tokens.css');
const accents = read('./accents.css');
const cloths = read('./cloth.css');
const names = (css: string, kind: string) => [...css.matchAll(new RegExp(`^\\[data-${kind}='(\\w+)'\\] \\{`, 'gm'))].map((m) => m[1]!);

const themes = [
  { theme: 'light', rules: ["[data-theme='light']"], prefix: '' },
  { theme: 'dark', rules: ["[data-theme='light']", "[data-theme='dark']"], prefix: "[data-theme='dark'] " },
];

describe.each(themes)('$theme theme', ({ rules, prefix }) => {
  /** Every colour on screen with this accent. */
  function colours(accent: string): (name: string) => string {
    const all = Object.assign({}, ...rules.map((r) => rule(tokens, r)), rule(accents, `[data-accent='${accent}']`), rule(accents, `${prefix}[data-accent='${accent}']`));
    return (name) => all[name]!.replace('var(--h)', all['--h']!);
  }

  it.each(names(accents, 'accent'))('%s is readable', (accent) => {
    const colour = colours(accent);
    const readable = (ink: string, ground: string) =>
      expect(contrast(colour(ink), colour(ground)), `${ink} on ${ground}`).toBeGreaterThanOrEqual(4.5);
    for (const ground of ['--page', '--panel', '--well', '--side', '--side-over', '--label']) {
      for (const ink of ['--ink', '--ink-2', '--ink-3']) readable(ink, ground);
    }
    for (const ground of ['--page', '--panel', '--well']) {
      for (const ink of ['--good', '--warn', '--bad', '--accent']) readable(ink, ground);
    }
    for (const ground of ['--mark-1', '--mark-2', '--mark-3', '--mark-4', '--tint']) readable('--ink', ground);
    for (const ink of ['--ink-2', '--accent']) readable(ink, '--tint');
    for (const kind of ['good', 'bad']) readable(`--${kind}`, `--${kind}-tint`);
    for (const ground of ['--solid', '--solid-over']) readable('--solid-ink', ground);
    readable('--leave-ink', '--leave');
  });

  it.each(names(cloths, 'cloth'))('a cover in %s is readable', (name) => {
    const cover = { ...rule(cloths, `[data-cloth='${name}']`), ...(prefix && rule(cloths, `${prefix}[data-cloth='${name}']`)) };
    expect(contrast(cover['--cloth-ink']!, cover['--cloth']!)).toBeGreaterThanOrEqual(4.5);
    // As a line or a dot, three to one is enough.
    expect(contrast(cover['--cloth-mark']!, colours('pine')('--page'))).toBeGreaterThanOrEqual(3);
  });
});
