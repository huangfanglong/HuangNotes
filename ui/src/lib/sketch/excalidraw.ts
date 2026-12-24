/** Excalidraw, wrapped so that the rest of the app needs no React. */
import '@excalidraw/excalidraw/index.css';
import type { ExcalidrawElement, FileId } from '@excalidraw/excalidraw/element/types';
import type { AppState, BinaryFileData, BinaryFiles, DataURL, ExcalidrawImperativeAPI } from '@excalidraw/excalidraw/types';
import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { mediaUrl, upload } from '../api';
import type { DocNode } from '../types';

interface Picture {
  hash: string;
  mime: string;
}

export interface Sketch {
  show(content: DocNode): Promise<void>;
  close(): void;
}

/** Without a colour of its own a sketch lies on the page. */
const PAGE = 'transparent';

const dark = () => document.documentElement.dataset.theme === 'dark';

export async function openSketch(
  element: HTMLElement,
  content: DocNode,
  readonly: boolean,
  onedit: (read: () => DocNode) => void,
): Promise<Sketch> {
  const { Excalidraw, MainMenu, CaptureUpdateAction, exportToSvg, getSceneVersion, restoreElements } = await import('@excalidraw/excalidraw');
  const pictures = new Map<string, Picture>(Object.entries((content.images ?? {}) as Record<string, Picture>));
  let api: ExcalidrawImperativeAPI | undefined;
  let latest: { elements: readonly ExcalidrawElement[]; state: AppState } | undefined;
  let preview = String(content.preview ?? '');
  let shown = 0;
  let previewTimer: ReturnType<typeof setTimeout> | undefined;

  const elementsOf = (from: DocNode) => restoreElements((from.elements ?? []) as ExcalidrawElement[], null);

  function read(): DocNode {
    const elements = (latest?.elements ?? []).filter((e) => !e.isDeleted);
    const used = new Set(elements.flatMap((e) => (e.type === 'image' && e.fileId ? [e.fileId as string] : [])));
    const images = Object.fromEntries([...pictures].filter(([id]) => used.has(id)));
    return {
      type: 'sketch',
      elements: elements as unknown as DocNode[],
      background: latest?.state.viewBackgroundColor ?? PAGE,
      images,
      files: Object.values(images).map((p) => p.hash),
      preview,
    };
  }

  /** Pictures live with all other files of the library, not inside the note. */
  async function keepPictures(files: BinaryFiles): Promise<void> {
    for (const [id, file] of Object.entries(files)) {
      if (pictures.has(id)) continue;
      pictures.set(id, { hash: '', mime: file.mimeType });
      const info = await upload(await (await fetch(file.dataURL)).blob(), 'Picture in a sketch');
      pictures.set(id, { hash: info.hash, mime: info.mime });
      onedit(read);
    }
  }

  async function loadPictures(): Promise<void> {
    const files = await Promise.all(
      [...pictures].map(async ([id, { hash, mime }]) => {
        const response = await fetch(mediaUrl(hash));
        if (!response.ok) return null;
        const bytes = await response.blob();
        const dataURL = await new Promise<string>((done) => {
          const reader = new FileReader();
          reader.onload = () => done(String(reader.result));
          reader.readAsDataURL(bytes);
        });
        return { id: id as FileId, dataURL: dataURL as DataURL, mimeType: mime, created: Date.now() } as BinaryFileData;
      }),
    );
    api?.addFiles(files.filter((f) => f !== null));
  }

  async function drawPreview(): Promise<void> {
    if (!latest) return;
    const svg = await exportToSvg({
      elements: latest.elements.filter((e) => !e.isDeleted && e.type !== 'image') as Parameters<typeof exportToSvg>[0]['elements'],
      appState: { exportBackground: false, exportWithDarkMode: false },
      files: null,
      exportPadding: 12,
      skipInliningFonts: true,
    });
    preview = svg.outerHTML;
    onedit(read);
  }

  function change(elements: readonly ExcalidrawElement[], state: AppState, files: BinaryFiles): void {
    latest = { elements, state };
    // Moving the pointer and scrolling call this too.
    const now = getSceneVersion(elements);
    if (now === shown) return;
    const first = shown === 0;
    shown = now;
    if (first) return;
    onedit(read);
    void keepPictures(files);
    clearTimeout(previewTimer);
    previewTimer = setTimeout(() => void drawPreview(), 1200);
  }

  const root = createRoot(element);
  // Its own menu leads to the project's pages on the web.
  const { SaveAsImage, SearchMenu, ClearCanvas, ChangeCanvasBackground } = MainMenu.DefaultItems;
  const menu = createElement(
    MainMenu,
    null,
    ...[SaveAsImage, SearchMenu, ClearCanvas, ChangeCanvasBackground].map((item) => createElement(item, { key: item.displayName })),
  );
  const draw = () =>
    root.render(
      createElement(
        Excalidraw,
        {
          excalidrawAPI: (given: ExcalidrawImperativeAPI) => (api = given),
          initialData: {
            elements: elementsOf(content),
            appState: { viewBackgroundColor: String(content.background ?? PAGE) },
            scrollToContent: true,
          },
          onChange: change,
          viewModeEnabled: readonly,
          theme: dark() ? 'dark' : 'light',
          // Everything that would reach the web or save outside the library.
          UIOptions: { canvasActions: { loadScene: false, saveToActiveFile: false, toggleTheme: false } },
          aiEnabled: false,
          validateEmbeddable: false,
        },
        menu,
      ),
    );
  draw();
  if (pictures.size) setTimeout(() => void loadPictures());

  // Follows the theme of the app.
  const theme = new MutationObserver(draw);
  theme.observe(document.documentElement, { attributeFilter: ['data-theme'] });

  return {
    async show(next) {
      const elements = elementsOf(next);
      shown = getSceneVersion(elements);
      for (const [id, picture] of Object.entries((next.images ?? {}) as Record<string, Picture>)) pictures.set(id, picture);
      api?.updateScene({ elements, captureUpdate: CaptureUpdateAction.NEVER });
      await loadPictures();
    },
    close() {
      clearTimeout(previewTimer);
      theme.disconnect();
      // React complains when it is taken down while it is drawing.
      setTimeout(() => root.unmount());
    },
  };
}
