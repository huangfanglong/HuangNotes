import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

/** @param {string} path */
const read = (path) => `\n${readFileSync(new URL(path, import.meta.url), 'utf8')}`;

/** The custom properties of the first rule that opens like this. @param {string} css @param {string} opening */
function values(css, opening) {
  const at = css.indexOf(opening);
  if (at < 0) throw new Error(`no ${opening}`);
  const body = css.slice(at, css.indexOf('}', at));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(([, name = '', value = '']) => [name, value]));
}

const own = read('../src/style.css');
const light = values(own, '\n:root {');
const dark = values(own, '\n  :root {');
const tokens = read('../../ui/src/styles/tokens.css');
const accents = read('../../ui/src/styles/accents.css');

it('has the colours and sizes of HuangNotes', () => {
  const day = { ...values(tokens, '\n:root {'), ...values(tokens, "\n[data-theme='light'] {"), ...values(accents, "\n[data-accent='pine'] {") };
  const night = { ...values(tokens, "\n[data-theme='dark'] {"), ...values(accents, "\n[data-theme='dark'] [data-accent='pine'] {") };
  // The greys of the app take their hue from its accent.
  const hue = day['--h'] ?? '';
  for (const colors of [day, night]) {
    for (const [name, value] of Object.entries(colors)) colors[name] = value.replace('var(--h)', hue);
  }
  // The typeface of the app stays with the app.
  const { '--sans': sans, ...rest } = light;
  expect(`'Archivo Variable', ${sans}`).toBe(day['--sans']);
  expect(day).toMatchObject(rest);
  expect(night).toMatchObject(dark);
});

it('says the same in the corner of a page', () => {
  const notice = read('../src/page/notice.js');
  for (const [theme, from] of /** @type {const} */ ([['LIGHT', light], ['DARK', dark]])) {
    const line = notice.slice(notice.indexOf(`const ${theme} =`)).split('\n')[0] ?? '';
    const colors = Object.fromEntries([...line.matchAll(/(\w+): '([^']+)'/g)].map(([, name = '', value = '']) => [name, value]));
    expect(colors).toEqual({ page: from['--page'], ink: from['--ink'], line: from['--line-strong'], bad: from['--bad'] });
  }
});

/** @param {string | undefined} color */
function luminance(color) {
  const [l = 0, c = 0, h = 0] = (/oklch\(([\d.]+) ([\d.]+) ([\d.]+)\)/.exec(color ?? '') ?? []).slice(1).map(Number);
  const a = c * Math.cos((h * Math.PI) / 180);
  const b = c * Math.sin((h * Math.PI) / 180);
  const [L = 0, M = 0, S = 0] = [l + 0.3963377774 * a + 0.2158037573 * b, l - 0.1055613458 * a - 0.0638541728 * b, l - 0.0894841775 * a - 1.291485548 * b].map((x) => x ** 3);
  const clip = (/** @type {number} */ x) => Math.min(1, Math.max(0, x));
  return (
    0.2126 * clip(4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S) +
    0.7152 * clip(-1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S) +
    0.0722 * clip(-0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S)
  );
}

it.each([['light', light], ['dark', { ...light, ...dark }]])('is readable when it is %s', (_, colors) => {
  for (const [ink, ground] of [
    ['--ink', '--page'], ['--ink-2', '--page'], ['--ink-3', '--page'], ['--ink-3', '--panel'], ['--ink-2', '--panel'],
    ['--ink', '--tint'], ['--ink-2', '--tint'], ['--good', '--good-tint'], ['--bad', '--bad-tint'], ['--bad', '--page'],
    ['--solid-ink', '--solid'], ['--solid-ink', '--solid-over'], ['--accent', '--page'],
  ]) {
    const [lighter = 0, darker = 0] = [luminance(colors[ink ?? '']), luminance(colors[ground ?? ''])].sort((a, b) => b - a);
    expect((lighter + 0.05) / (darker + 0.05), `${ink} on ${ground}`).toBeGreaterThanOrEqual(4.5);
  }
});
