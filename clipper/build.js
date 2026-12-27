/** Builds the extension: dist/chrome for Chrome, Edge and Brave, dist/firefox for Firefox. */
import { cp, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';
import { manifest } from './manifest.js';

const here = dirname(fileURLToPath(import.meta.url));
const { version } = JSON.parse(await readFile(join(here, '../package.json'), 'utf8'));
const license = createRequire(import.meta.url).resolve('@mozilla/readability/LICENSE.md');

// What runs in a page has to be one plain script. The rest are modules that
// browsers load as they are.
const built = await build({
  configFile: false,
  root: here,
  logLevel: 'warn',
  build: {
    write: false,
    minify: false,
    target: 'es2022',
    lib: { entry: 'src/page/main.js', formats: ['iife'], name: 'clipper' },
  },
});
const page = /** @type {any} */ (built)[0].output[0].code;

for (const browser of /** @type {const} */ (['chrome', 'firefox'])) {
  const out = join(here, 'dist', browser);
  await rm(out, { recursive: true, force: true });
  await mkdir(out, { recursive: true });
  await cp(join(here, 'src'), out, { recursive: true, filter: (path) => path !== join(here, 'src', 'page') });
  await cp(join(here, 'icon'), join(out, 'icon'), { recursive: true });
  await cp(license, join(out, 'readability-license.md'));
  await cp(join(here, '../LICENSE'), join(out, 'license.txt'));
  await writeFile(join(out, 'page.js'), page);
  await writeFile(join(out, 'manifest.json'), `${JSON.stringify(manifest(browser, version), null, 2)}\n`);
  console.log(`clipper/dist/${browser}`);
}
