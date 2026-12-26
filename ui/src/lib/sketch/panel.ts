/** Parts of the app in the panel of the drawing tool, which is made with React. */
import type { Action, ActionName } from '@excalidraw/excalidraw/actions/types';
import type App from '@excalidraw/excalidraw/components/App';
import type { ExcalidrawElement } from '@excalidraw/excalidraw/element/types';
import type { ExcalidrawImperativeAPI } from '@excalidraw/excalidraw/types';
import { createElement, Fragment, useLayoutEffect, useRef, type ReactElement } from 'react';
import { mount, unmount, type Component } from 'svelte';
import FontField, { type Given } from './FontField.svelte';
import type { SketchFonts } from './fonts';
import FrameFields from './FrameFields.svelte';
import { fits, isFrame, lineOf, PLAIN, type FrameChange, type Frames } from './frames';

/**
 * The tool shows its inside only to its actions. Each of them may look at every
 * key that is pressed, so one is told of a key that means nothing.
 */
export function inside(api: ExcalidrawImperativeAPI, element: HTMLElement): App | undefined {
  const name = 'look inside' as ActionName;
  let found: App | undefined;
  api.registerAction({
    name,
    label: '',
    trackEvent: false,
    perform: () => false,
    keyTest(_event, _state, _elements, app) {
      found = app as App;
      return false;
    },
  });
  element.querySelector('.excalidraw')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Unidentified', bubbles: true }));
  if (found) Reflect.deleteProperty(found.actionManager.actions, name);
  return found;
}

interface PartProps<Now> {
  part: Component<Record<string, unknown>, { update(now: Now): void }>;
  props?: Record<string, unknown>;
  now: Now;
}

function Part<Now>({ part, props = {}, now }: PartProps<Now>) {
  const at = useRef<HTMLDivElement>(null);
  const shown = useRef<{ update(now: Now): void }>(null);
  useLayoutEffect(() => {
    const mounted = mount(part, { target: at.current!, props });
    shown.current = mounted;
    return () => void unmount(mounted);
  }, []);
  useLayoutEffect(() => shown.current!.update(now));
  return createElement('div', { ref: at });
}

const part = <Now>(props: PartProps<Now>) => createElement(Part<Now>, props);

/** Keeps all that the tool does when a font is chosen or looked at, and replaces its list of four. */
export function withAllFonts(action: Action, fonts: SketchFonts): Action {
  const Panel = action.PanelComponent!;
  return {
    ...action,
    PanelComponent(props) {
      const { children } = (Panel(props) as ReactElement<{ children: [ReactElement, ReactElement<Given>] }>).props;
      return createElement('fieldset', null, children[0], part({ part: FontField as never, props: { fonts }, now: children[1].props }));
    },
  };
}

/** What is chosen for several shapes at once goes for the frames among them, too. */
export function alsoForFrames(action: Action, read: (value: never) => FrameChange | undefined, changed: (elements: readonly ExcalidrawElement[], part: FrameChange) => ExcalidrawElement[]): Action {
  return {
    ...action,
    perform(elements, appState, value, app) {
      const result = action.perform(elements, appState, value, app);
      const part = read(value as never);
      if (!part || !result || result instanceof Promise || !result.elements) return result;
      return { ...result, elements: changed(result.elements, part) };
    },
  };
}

/**
 * The tool has nothing to choose for a frame but its opacity. So what else there is
 * goes above that: the colours that other shapes have, the thickness, and the fit.
 */
export function withFrames({ changeOpacity, changeStrokeColor }: Record<ActionName, Action>, frames: Frames, change: (part: FrameChange, done: boolean) => void): Action {
  const Opacity = changeOpacity.PanelComponent!;
  const Colour = changeStrokeColor.PanelComponent!;
  return {
    ...changeOpacity,
    PanelComponent(props) {
      const { app, appState, elements } = props;
      const chosen = app.scene.getSelectedElements(appState);
      const all = chosen.filter(isFrame);
      const own = createElement(Opacity, props);
      if (chosen.length ? all.length < chosen.length : appState.activeTool.type !== 'frame') return own;

      const line = all[0] ? lineOf(all[0]) : (frames.next ?? PLAIN);
      const colours = createElement(Colour, {
        ...props,
        elements: elements.map((one) => (isFrame(one) ? { ...one, strokeColor: lineOf(one).color } : one)),
        appState: { ...appState, currentItemStrokeColor: line.color },
        updateData(value?: unknown) {
          const { currentItemStrokeColor: color } = value as { currentItemStrokeColor?: string };
          if (color) change({ color }, true);
          // It also opens and closes the window with all colours in this way.
          else (app as App).actionManager.executeAction(changeStrokeColor, 'ui', value);
        },
      });
      const fields = part({ part: FrameFields as never, now: { width: line.width, fit: all.length ? all.every(fits) : null, change } });
      return createElement(Fragment, null, createElement('div', null, colours), fields, own);
    },
  };
}
