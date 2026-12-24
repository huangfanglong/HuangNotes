/** Turns typewriter characters into the printed ones while writing. */
import { Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import type { Settings } from '../state/settings.svelte';

export type Quotes = Settings['quotes'];

const PAIRS: Record<Exclude<Quotes, 'straight'>, { double: [string, string]; single: [string, string] }> = {
  curly: { double: ['“', '”'], single: ['‘', '’'] },
  german: { double: ['„', '“'], single: ['‚', '‘'] },
  french: { double: ['«\u202f', '\u202f»'], single: ['‹\u202f', '\u202f›'] },
  cjk: { double: ['「', '」'], single: ['『', '』'] },
};

const LETTER = /[\p{L}\p{N}]/u;
/** After one of these a quote opens. */
const OPENS = /[\s([{<\u2014\u2013\-/“„«「『‘‚‹\ufffc]/u;

const DASH = /[\u2014\u2013-]/;

/**
 * What to insert instead of `typed`, and how many characters before the caret
 * it replaces. `before` is the text of the paragraph up to the caret.
 */
export function printed(typed: string, before: string, quotes: Quotes, dashes: boolean): { text: string; back: number } | null {
  const last = before.at(-1) ?? '';
  if ((typed === '"' || typed === "'") && quotes !== 'straight') {
    // An apostrophe stays one in every style: don't, l’été.
    if (typed === "'" && LETTER.test(last)) return { text: '’', back: 0 };
    const [open, close] = PAIRS[quotes][typed === '"' ? 'double' : 'single'];
    // Speech that breaks off ends with a dash: “Couldn’t you—”
    const speaking = before.lastIndexOf(open) > before.lastIndexOf(close);
    if (DASH.test(last) && speaking) return { text: close, back: 0 };
    return { text: last === '' || OPENS.test(last) ? open : close, back: 0 };
  }
  if (!dashes) return null;
  // Hyphens alone at the start of a line are on the way to a scene break.
  if (typed === '-' && last === '-' && !/^-+$/.test(before)) return { text: '—', back: 1 };
  if (typed === '.' && before.endsWith('..') && !before.endsWith('...')) return { text: '…', back: 2 };
  return null;
}

/**
 * The same for text that arrives in one piece, from dictation or a keyboard
 * that finishes words. Null when nothing in it changes.
 */
export function printedAll(typed: string, before: string, quotes: Quotes, dashes: boolean): { text: string; back: number } | null {
  let out = '';
  let back = 0;
  let changed = false;
  for (const c of typed) {
    const better = printed(c, before.slice(0, before.length - back) + out, quotes, dashes);
    if (!better) {
      out += c;
      continue;
    }
    changed = true;
    const inside = Math.min(better.back, out.length);
    back += better.back - inside;
    out = out.slice(0, out.length - inside) + better.text;
  }
  return changed ? { text: out, back } : null;
}

export const Typing = Extension.create<{ quotes: () => Quotes; dashes: () => boolean }>({
  name: 'typing',
  addOptions() {
    return { quotes: () => 'curly', dashes: () => true };
  },
  addProseMirrorPlugins() {
    const { quotes, dashes } = this.options;
    return [
      new Plugin({
        key: new PluginKey('typing'),
        props: {
          handleDOMEvents: {
            // Dictation can hand over several lines at once. Chromium puts them
            // in, but then miscounts where the caret goes.
            beforeinput(view, event) {
              const text = event.inputType === 'insertText' ? event.data : null;
              if (!text?.includes('\n') || view.composing) return false;
              event.preventDefault();
              setTimeout(() => view.isDestroyed || view.pasteText(text));
              return true;
            },
          },
          handleTextInput(view, from, to, text) {
            if (view.composing) return false;
            const { state } = view;
            const $from = state.doc.resolve(from);
            const code = state.schema.marks.code;
            if ($from.parent.type.spec.code || (code && $from.marks().some((m) => m.type === code))) return false;
            const before = $from.parent.textBetween(0, $from.parentOffset, undefined, '\ufffc');
            const better = printedAll(text, before, quotes(), dashes());
            if (!better) return false;
            view.dispatch(state.tr.insertText(better.text, from - better.back, to).scrollIntoView());
            return true;
          },
        },
      }),
    ];
  },
});
