/** Find and replace in the open text. */
import { Extension } from '@tiptap/core';
import type { Node as ProseNode } from '@tiptap/pm/model';
import { Plugin, PluginKey, TextSelection, type EditorState } from '@tiptap/pm/state';
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view';

export interface Search {
  text: string;
  case: boolean;
  word: boolean;
}

export interface Range {
  from: number;
  to: number;
}

interface FindState {
  search: Search | null;
  hits: Range[];
  at: number;
  marks: DecorationSet;
}

const key = new PluginKey<FindState>('find');
const LETTER = /[\p{L}\p{N}]/u;
const CJK = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;

/** Matches in one string. Follows crates/doc/src/find.rs. */
export function matchesIn(text: string, search: Search): [number, number][] {
  const fold = (s: string) => (search.case ? s : [...s].map((c) => (c.toLowerCase().length === c.length ? c.toLowerCase() : c)).join(''));
  const needle = fold(search.text);
  if (!needle) return [];
  const hay = fold(text);
  const letter = (c: string | undefined) => c !== undefined && LETTER.test(c) && !CJK.test(c);
  const out: [number, number][] = [];
  for (let at = hay.indexOf(needle); at >= 0; ) {
    const end = at + needle.length;
    const joined = (letter(text[at - 1]) && letter(text[at])) || (letter(text[end]) && letter(text[end - 1]));
    if (search.word && joined) {
      at = hay.indexOf(needle, at + 1);
    } else {
      out.push([at, end]);
      at = hay.indexOf(needle, end);
    }
  }
  return out;
}

function findAll(doc: ProseNode, search: Search | null): Range[] {
  if (!search?.text) return [];
  const out: Range[] = [];
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    const text = node.textBetween(0, node.content.size, undefined, '\ufffc');
    for (const [from, to] of matchesIn(text, search)) out.push({ from: pos + 1 + from, to: pos + 1 + to });
    return false;
  });
  return out;
}

function decorate(doc: ProseNode, hits: Range[], at: number): DecorationSet {
  return DecorationSet.create(
    doc,
    hits.map((hit, i) => Decoration.inline(hit.from, hit.to, { class: i === at ? 'found current' : 'found' })),
  );
}

export const Find = Extension.create({
  name: 'find',
  addProseMirrorPlugins() {
    return [
      new Plugin<FindState>({
        key,
        state: {
          init: () => ({ search: null, hits: [], at: 0, marks: DecorationSet.empty }),
          apply(tr, before) {
            const change = tr.getMeta(key) as Partial<FindState> | undefined;
            if (!change && !tr.docChanged) return before;
            const search = change?.search !== undefined ? change.search : before.search;
            if (!search?.text) return { search, hits: [], at: 0, marks: DecorationSet.empty };
            const hits = tr.docChanged || change?.search !== undefined ? findAll(tr.doc, search) : before.hits;
            const at = Math.max(0, Math.min(change?.at ?? before.at, hits.length - 1));
            return { search, hits, at, marks: decorate(tr.doc, hits, at) };
          },
        },
        props: { decorations: (state) => key.getState(state)?.marks },
      }),
    ];
  },
});

export function findState(state: EditorState): FindState | undefined {
  return key.getState(state);
}

/** Starts a search at the hit nearest below the caret. */
export function search(view: EditorView, what: Search | null): void {
  const hits = findAll(view.state.doc, what);
  const next = hits.findIndex((hit) => hit.from >= view.state.selection.from);
  view.dispatch(view.state.tr.setMeta(key, { search: what, at: Math.max(0, next) }));
  if (what?.text) show(view);
}

export function step(view: EditorView, by: number): void {
  const state = findState(view.state);
  if (!state?.hits.length) return;
  const at = (state.at + by + state.hits.length) % state.hits.length;
  view.dispatch(view.state.tr.setMeta(key, { at }));
  show(view);
}

function show(view: EditorView): void {
  const state = findState(view.state);
  const hit = state?.hits[state.at];
  if (!hit) return;
  view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, hit.from, hit.to)));
  const { node } = view.domAtPos(hit.from);
  const element = node instanceof HTMLElement ? node : node.parentElement;
  element?.scrollIntoView({ block: 'center' });
}

export function replaceOne(view: EditorView, text: string): void {
  const state = findState(view.state);
  const hit = state?.hits[state.at];
  if (!state || !hit) return;
  view.dispatch(view.state.tr.insertText(text, hit.from, hit.to));
  const next = findState(view.state)?.hits.findIndex((h) => h.from >= hit.from + text.length) ?? -1;
  view.dispatch(view.state.tr.setMeta(key, { at: Math.max(0, next) }));
  show(view);
}

export function replaceAll(view: EditorView, text: string): number {
  const hits = findState(view.state)?.hits ?? [];
  const tr = view.state.tr;
  for (const hit of [...hits].reverse()) tr.insertText(text, hit.from, hit.to);
  if (hits.length) view.dispatch(tr);
  return hits.length;
}
