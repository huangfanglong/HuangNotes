/** Marks the paragraph being written and can hold its line in place. */
import { Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';

export interface FocusOptions {
  typewriter: () => boolean;
}

/** How far down the page the line is held. */
const HEIGHT = 0.42;

function scroller(element: HTMLElement): HTMLElement | null {
  return element.closest<HTMLElement>('[data-scroller]');
}

export const FocusLine = Extension.create<FocusOptions>({
  name: 'focusLine',
  addOptions() {
    return { typewriter: () => false };
  },
  addProseMirrorPlugins() {
    const { typewriter } = this.options;
    let byKey = false;
    return [
      new Plugin({
        key: new PluginKey('focusLine'),
        props: {
          decorations(state) {
            const { $head } = state.selection;
            if ($head.depth === 0) return null;
            return DecorationSet.create(state.doc, [
              Decoration.node($head.before(1), $head.after(1), { class: 'now' }),
            ]);
          },
          handleDOMEvents: {
            keydown: () => ((byKey = true), false),
            // Under the pointer the text must stay where it is.
            mousedown: () => ((byKey = false), false),
          },
        },
        view: () => ({
          update(view, before) {
            const moved = !view.state.selection.eq(before.selection) || view.state.doc !== before.doc;
            if (!moved || !byKey || !typewriter() || !view.hasFocus()) return;
            const box = scroller(view.dom);
            if (!box) return;
            const frame = box.getBoundingClientRect();
            const line = view.coordsAtPos(view.state.selection.head);
            box.scrollTop += line.top - (frame.top + frame.height * HEIGHT);
          },
        }),
      }),
    ];
  },
});
