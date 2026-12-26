import { svelte } from '@sveltejs/vite-plugin-svelte';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

// `npm run dev` talks to a local HuangNotes server; see the README.
const server = 'http://127.0.0.1:8470';

/**
 * What is different here in the code of the drawing tool, where it has no other way
 * in. The patterns fit the version that people can read as well as the short one.
 */
const changes = [
  // It names a public server as the second place to get its fonts from. They all
  // come with this app, so the address leads back here.
  { from: /`https:\/\/esm\.sh\//g, to: '`${location.origin}/excalidraw/' },
  // It draws all frames with the same line. One for which a line was chosen has that,
  // as thick as other shapes at every zoom. See src/lib/sketch/frames.ts.
  {
    from: /([\w$]+)\.translate\(\s*([\w$]+)\.x\s*\+\s*([\w$]+)\.scrollX,\s*\2\.y\s*\+\s*\3\.scrollY\s*\)([;,])\s*\1\.fillStyle\s*=\s*"rgba\(0, 0, 200, 0\.04\)"\4\s*\1\.lineWidth\s*=\s*([\w$]+)\.strokeWidth\s*\/\s*\3\.zoom\.value\4\s*\1\.strokeStyle\s*=\s*\5\.strokeColor/g,
    to: '$&$4$2.customData?.line&&($1.lineWidth=$2.strokeWidth,$1.strokeStyle=$2.strokeColor)',
  },
  // The same in an SVG.
  {
    from: /([\w$]+)\.setAttribute\("stroke",\s*([\w$]+)\.strokeColor\)([;,])\s*\1\.setAttribute\("stroke-width",\s*\2\.strokeWidth\.toString\(\)\)(?=\3\s*[\w$]+\(\1,\s*([\w$]+)\))/g,
    to: '$&$3$4.customData?.line&&($1.setAttribute("stroke",$4.strokeColor),$1.setAttribute("stroke-width",$4.strokeWidth))',
  },
];
const made = new Set<object>();

const drawingTool: Plugin = {
  name: 'drawing-tool',
  transform(code, id) {
    if (!id.includes('@excalidraw')) return;
    const fitting = changes.filter(({ from }) => code.search(from) >= 0);
    for (const change of fitting) made.add(change);
    return fitting.length ? { code: fitting.reduce((text, { from, to }) => text.replace(from, to), code), map: null } : undefined;
  },
  // An update of the tool can look different. That must not go unnoticed.
  generateBundle() {
    const missing = changes.filter((change) => !made.has(change));
    if (missing.length) this.error(`The drawing tool has changed where it is changed here: ${missing.map(({ from }) => from.source.slice(0, 60)).join(' and ')}`);
  },
};

export default defineConfig({
  plugins: [svelte({ configFile: false, compilerOptions: { runes: true } }), drawingTool],
  clearScreen: false,
  server: {
    port: 5178,
    strictPort: true,
    proxy: { '/api': server, '/media': server },
  },
  build: {
    target: 'es2023',
    // The sketch editor is one large chunk, loaded when a sketch is opened.
    chunkSizeWarningLimit: 2500,
    rolldownOptions: {
      // Its parts are marked for React servers, which means nothing here.
      onwarn: (warning, report) => warning.code === 'MODULE_LEVEL_DIRECTIVE' || report(warning),
    },
  },
  test: {
    projects: [
      { extends: true, test: { name: 'logic', include: ['src/**/*.test.ts'], exclude: ['src/**/*.page.test.ts'] } },
      // These open a page of the interface. That takes a document, and Svelte as browsers get it.
      {
        extends: true,
        resolve: { conditions: ['browser'] },
        test: {
          name: 'pages',
          include: ['src/**/*.page.test.ts'],
          environment: 'happy-dom',
          // The drawing tool is made for bundlers, so it goes through this one.
          server: { deps: { inline: [/excalidraw/] } },
        },
      },
    ],
  },
});
