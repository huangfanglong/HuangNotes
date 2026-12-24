<script lang="ts" module>
  declare global {
    interface Window {
      EXCALIDRAW_ASSET_PATH?: string;
    }
  }
  // The fonts of the drawing tool come from this app. It reads this while it is
  // being loaded, and without it would ask a server on the web for them.
  window.EXCALIDRAW_ASSET_PATH = '/excalidraw/';
</script>

<script lang="ts">
  import { reason } from '../api';
  import type { DocNode } from '../types';
  import type { Sketch } from './excalidraw';

  interface Props {
    content: DocNode;
    version: number;
    readonly: boolean;
    onedit: (read: () => DocNode) => void;
  }
  let { content, version, readonly, onedit }: Props = $props();

  let sketch: Sketch | undefined;
  let shown = -1;
  let problem = $state('');
  let ready = $state(false);

  /** The drawing tool is large, so it is loaded when a sketch is opened. */
  function start(element: HTMLElement) {
    let gone = false;
    import('./excalidraw')
      .then(async ({ openSketch }) => {
        if (gone) return;
        shown = version;
        sketch = await openSketch(element, content, readonly, (read) => onedit(read));
        ready = true;
      })
      .catch((e) => (problem = reason(e)));
    return () => {
      gone = true;
      sketch?.close();
      sketch = undefined;
    };
  }

  $effect(() => {
    if (!ready || version === shown) return;
    shown = version;
    void sketch?.show(content);
  });
</script>

<div class="sketch" {@attach start}></div>
{#if problem}<p>The drawing tool couldn't be loaded. {problem}</p>{/if}

<style>
  .sketch {
    position: absolute;
    inset: 0;
  }
  /*
   * The drawing tool in the colours of the app. Its windows hang on the body, so
   * this can't be kept to the element above; the class is repeated to come out
   * ahead of the tool's own rules for light and dark.
   */
  :global(.excalidraw.excalidraw.excalidraw) {
    --ui-font: var(--sans);
    --color-primary: var(--accent);
    --color-primary-darker: var(--accent);
    --color-primary-darkest: var(--accent);
    --color-primary-light: var(--tint);
    --color-surface-primary-container: var(--tint);
    --color-on-primary-container: var(--ink);
    --color-brand-hover: var(--accent);
    --color-selection: var(--accent);
    --island-bg-color: var(--page);
    --default-bg-color: var(--page);
    --color-surface-low: var(--panel);
    --color-surface-high: var(--well);
    --button-hover-bg: var(--well);
    --default-border-color: var(--line);
    --border-radius-lg: var(--r-3);
    --border-radius-md: var(--r-2);
    --shadow-island: 0 0 0 1px var(--line);
    --modal-shadow: var(--shadow);
    --input-bg-color: var(--page);
    --popup-bg-color: var(--page);
  }
  :global(.excalidraw .Modal__background) {
    background: var(--veil);
  }
  /* Shape libraries, embedded pages, a language for charts and links to the
     project: all of it leads to websites or needs parts that this app leaves out. */
  :global(.excalidraw :is(.sidebar-trigger, .HelpDialog__header, .dropdown-menu [data-testid='toolbar-embeddable'], .dropdown-menu div[style*='margin: 6px 0'])) {
    display: none;
  }
  p {
    padding: 24px;
    color: var(--bad);
  }
</style>
