// Copies the fonts of the drawing tool into the app, so that it never fetches
// them from the web. Two are left out: its 13 MB handwriting font for Chinese,
// for which a sketch uses a font of the system, and a Liberation Sans from 2009,
// whose license doesn't go together with the one of this app. Arial is as wide.
import { cp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const from = new URL('../../node_modules/@excalidraw/excalidraw/dist/', import.meta.url);
const to = new URL('../public/excalidraw/', import.meta.url);
const wanted = (path) => !/Xiaolai|Liberation/.test(path);

await rm(to, { recursive: true, force: true });
await cp(new URL('prod/fonts/', from), new URL('fonts/', to), { recursive: true, filter: wanted });

// Notes show sketches without the tool, so the page needs the same fonts as
// styles. Which file has which letters is only written in the code of the tool.
const code = await listOfFonts();
const part = (start, end) => code.slice(code.indexOf(start), code.indexOf(end));
const families = [...code.matchAll(/\binit\("([^"]+)", \.\.\.(\w+)\)/g)].map(([, name, files]) => `'${name}': ${files}`);
const fonts = new Function(`
  ${part('var GOOGLE_FONTS_RANGES', '// errors.ts')}
  ${part('// fonts/Cascadia/', '// fonts/Fonts.ts')}
  return { ${families.join()} };
`)();

const rules = Object.entries(fonts).flatMap(([family, files]) =>
  files
    .filter(({ uri }) => uri.endsWith('.woff2') && wanted(uri))
    .map(({ uri, descriptors: { weight = 400, unicodeRange = 'U+0-10FFFF' } = {} }) =>
      `@font-face { font-family: '${family}'; font-weight: ${weight}; font-display: swap; src: url('${uri}') format('woff2'); unicode-range: ${unicodeRange}; }`),
);
rules.push(`@font-face { font-family: 'Liberation Sans'; src: local('Arial'), local('Liberation Sans'), local('Helvetica'); }`);
await writeFile(new URL('fonts.css', to), `${rules.join('\n')}\n`);
console.log(`${rules.length} files with sketch fonts are in ${fileURLToPath(to)}`);

/** The code that lists the fonts, from the version of the tool that people can read. */
async function listOfFonts() {
  for (const name of await readdir(new URL('dev/', from))) {
    if (!name.endsWith('.js')) continue;
    const code = await readFile(new URL(`dev/${name}`, from), 'utf8');
    if (code.includes('// fonts/Fonts.ts')) return code;
  }
  throw new Error('The drawing tool lists its fonts somewhere else now.');
}
