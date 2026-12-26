/** Excalidraw, wrapped so that the rest of the app needs no React. */
import '@excalidraw/excalidraw/index.css';
import type { ExcalidrawElement, FileId } from '@excalidraw/excalidraw/element/types';
import type { AppState, BinaryFileData, BinaryFiles, DataURL, ExcalidrawImperativeAPI } from '@excalidraw/excalidraw/types';
import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { dataUrl, mediaUrl, upload } from '../api';
import { readFace } from '../faces';
import type { DocNode } from '../types';
import { SketchFonts, type Lists } from './fonts';
import { Frames, isFrame, lineOf, PLAIN, plain, type FrameChange } from './frames';
import { alsoForFrames, inside, withAllFonts, withFrames } from './panel';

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
  const { Excalidraw, FONT_FAMILY, MainMenu, CaptureUpdateAction, exportToSvg, getCommonBounds, getSceneVersion, mutateElement, newElementWith, restoreElements } =
    await import('@excalidraw/excalidraw');
  const pictures = new Map<string, Picture>(Object.entries((content.images ?? {}) as Record<string, Picture>));
  const frames = new Frames({ getCommonBounds, mutateElement });
  let api: ExcalidrawImperativeAPI | undefined;
  let fonts: SketchFonts;
  let latest: { elements: readonly ExcalidrawElement[]; state: AppState } | undefined;
  let preview = String(content.preview ?? '');
  /** Otherwise the tool has an empty page, which is not the sketch. */
  let begun = false;
  let shown: string | undefined;
  /** When the frames were last looked after. */
  let followed = '';
  /** A font is only looked at, and the texts show it. */
  let trying = false;
  let previewTimer: ReturnType<typeof setTimeout> | undefined;

  const backgroundOf = (from: DocNode) => String(from.background ?? PAGE);
  /** Differs after every change of something that is saved. */
  const mark = (elements: readonly ExcalidrawElement[], background: string) => `${getSceneVersion(elements)} ${background}`;

  /** What a sketch consists of, as soon as its fonts can be used. */
  async function elementsOf(from: DocNode) {
    const elements = plain(restoreElements((from.elements ?? []) as ExcalidrawElement[], null));
    const faces = Array.isArray(from.fonts) ? from.fonts.map(readFace) : [];
    for (const face of faces) if (face) fonts.add(face);
    await fonts.learn(elements);
    return elements;
  }

  /** Called by the tool when it is there and has nothing to show yet. */
  async function begin() {
    const app = inside(api!, element);
    const lists = { families: FONT_FAMILY, registered: app?.fonts.registered ?? new Map() } as unknown as Lists;
    fonts = new SketchFonts(lists);
    if (app) {
      const { actionManager } = app;
      const { actions } = actionManager;
      api!.registerAction(withAllFonts(actions.changeFontFamily, fonts));
      api!.registerAction(withFrames(actions, frames, changeFrames));
      api!.registerAction(alsoForFrames(actions.changeStrokeColor, ({ currentItemStrokeColor: color }) => color && { color }, changedFrames));
      api!.registerAction(alsoForFrames(actions.changeStrokeWidth, (width) => ({ width }), changedFrames));
      const run = actionManager.executeAction.bind(actionManager);
      // The menu of the tool doesn't ask for another action, so this comes after its own.
      actionManager.executeAction = (action, ...more) => {
        const before = api!.getSceneElements();
        run(action, ...more);
        if (action.name === 'wrapSelectionInFrame') frames.wrapped(api!.getSceneElements(), before);
      };
    }
    let from: DocNode;
    let elements: ExcalidrawElement[];
    // Another device may change it while its fonts are being read.
    do elements = await elementsOf((from = content));
    while (from !== content);
    begun = true;
    // Any earlier the tool may not be there to take them.
    if (pictures.size) setTimeout(() => void loadPictures());
    return { elements, appState: { viewBackgroundColor: backgroundOf(content) }, scrollToContent: true };
  }

  /** The selected frames with another line, or as they are when they start or stop to fit. */
  function changedFrames(elements: readonly ExcalidrawElement[], { fit, ...line }: FrameChange): ExcalidrawElement[] {
    const { selectedElementIds } = api!.getAppState();
    const chosen = (one: ExcalidrawElement) => isFrame(one) && !!selectedElementIds[one.id];
    const first = elements.filter(isFrame).find(chosen);
    if (first && fit === undefined) frames.next = { ...lineOf(first), ...line };
    return elements.map((one) => (isFrame(one) && chosen(one) ? newElementWith(one, frames.changes(one, elements, { fit, ...line })) : one));
  }

  /** From the panel. It isn't final while a slider moves. */
  function changeFrames(part: FrameChange, done: boolean): void {
    const { fit, ...line } = part;
    // None is selected while the next one is to be drawn.
    if (fit === undefined) frames.next = { ...(frames.next ?? PLAIN), ...line };
    const elements = changedFrames(api!.getSceneElementsIncludingDeleted(), part);
    api!.updateScene({ elements, captureUpdate: done ? CaptureUpdateAction.IMMEDIATELY : CaptureUpdateAction.EVENTUALLY });
  }

  function read(): DocNode {
    const elements = (latest?.elements ?? []).filter((e) => !e.isDeleted);
    const used = new Set(elements.flatMap((e) => (e.type === 'image' && e.fileId ? [e.fileId as string] : [])));
    const images = Object.fromEntries([...pictures].filter(([id]) => used.has(id)));
    const faces = fonts.used(elements);
    return {
      type: 'sketch',
      elements: elements as unknown as DocNode[],
      background: latest?.state.viewBackgroundColor ?? PAGE,
      images,
      fonts: faces,
      files: [...Object.values(images).map((p) => p.hash), ...faces.flatMap((face) => face.files.map((f) => f.file))],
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
        const dataURL = (await dataUrl(await response.blob())) as DataURL;
        return { id: id as FileId, dataURL, mimeType: mime, created: Date.now() } as BinaryFileData;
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

  const fontOf = (e: ExcalidrawElement | undefined) => (e?.type === 'text' ? e.fontFamily : undefined);

  function change(elements: readonly ExcalidrawElement[], state: AppState, files: BinaryFiles): void {
    const looked = trying;
    trying = !!state.currentHoveredFontFamily;
    if (trying || !begun) return;
    // Moving the pointer and scrolling call this too.
    const moment = `${mark(elements, state.viewBackgroundColor)} ${state.selectedElementsAreBeingDragged} ${state.isResizing}`;
    if (moment !== followed && !readonly) {
      followed = moment;
      const selectedElementIds = frames.follow(elements, state);
      if (selectedElementIds) api!.updateScene({ appState: { selectedElementIds } });
    }
    const before = latest?.elements;
    latest = { elements, state };
    const now = mark(elements, state.viewBackgroundColor);
    if (now === shown) return;
    const first = shown === undefined;
    shown = now;
    // After a look at some fonts the texts are as before, only counted on.
    const same = looked && before?.length === elements.length && elements.every((e, i) => fontOf(e) === fontOf(before[i]));
    if (first || same) return;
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
          initialData: begin,
          onChange: change,
          // Also called when something is pasted. It may come from another sketch.
          onDuplicate: (elements) => void fonts.learn(elements),
          onPointerUp: () => begun && frames.released(api!.getSceneElements(), api!.getAppState()),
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

  // Follows the theme of the app.
  const theme = new MutationObserver(draw);
  theme.observe(document.documentElement, { attributeFilter: ['data-theme'] });

  return {
    async show(next) {
      content = next;
      for (const [id, picture] of Object.entries((next.images ?? {}) as Record<string, Picture>)) pictures.set(id, picture);
      if (!begun) return;
      const elements = await elementsOf(next);
      frames.forget();
      const viewBackgroundColor = backgroundOf(next);
      shown = mark(elements, viewBackgroundColor);
      api?.updateScene({ elements, appState: { viewBackgroundColor }, captureUpdate: CaptureUpdateAction.NEVER });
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
