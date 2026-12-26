import { svelte } from '@sveltejs/vite-plugin-svelte';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

// `npm run dev` talks to a local HuangNotes server; see the README.
const server = 'http://127.0.0.1:8470';

/**
 * The drawing tool names a public server as the second place to get its fonts
 * from. They all come with this app, so the address leads back here.
 */
const noFontServer: Plugin = {
  name: 'no-font-server',
  transform(code, id) {
    if (!id.includes('@excalidraw') || !code.includes('`https://esm.sh/')) return;
    return { code: code.replaceAll('`https://esm.sh/', '`${location.origin}/excalidraw/'), map: null };
  },
};

export default defineConfig({
  plugins: [svelte({ configFile: false, compilerOptions: { runes: true } }), noFontServer],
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
