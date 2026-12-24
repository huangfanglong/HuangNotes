// Copies the fonts of the drawing tool into the app, so that it never fetches
// them from the web. Its 13 MB handwriting font for Chinese is left out;
// Chinese text in a sketch uses a font of the system.
import { cp, rm } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const from = new URL('../../node_modules/@excalidraw/excalidraw/dist/prod/fonts/', import.meta.url);
const to = new URL('../public/excalidraw/fonts/', import.meta.url);

await rm(to, { recursive: true, force: true });
await cp(from, to, { recursive: true, filter: (path) => !path.includes('Xiaolai') });
console.log(`Sketch fonts are in ${fileURLToPath(to)}`);
