import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { settings } from '../state/settings.svelte';
import { Pane } from '../state/workspace.svelte';
import type { DocNode } from '../types';
import TextEditor from './TextEditor.svelte';

const text = (words: string, ...comments: string[]): DocNode => ({
  type: 'text',
  text: words,
  ...(comments.length && { marks: comments.map((text) => ({ type: 'comment', attrs: { id: `id of ${text}`, text, at: 1 } })) }),
});
const footnote = (text: string): DocNode => ({ type: 'footnote', attrs: { text } });

let pane: Pane;
let page: Record<string, unknown>;

/** Opens a text with one paragraph. */
function open(...line: DocNode[]) {
  pane = new Pane();
  page = mount(TextEditor, {
    target: document.body,
    props: {
      id: 'n',
      content: { type: 'doc', content: [{ type: 'paragraph', content: line }] },
      version: 1,
      readonly: false,
      look: settings.look(false),
      onedit: () => {},
      get editor() {
        return pane.editor;
      },
      set editor(made) {
        pane.editor = made;
      },
    },
  });
  flushSync();
}
afterEach(async () => {
  await unmount(page);
  vi.useRealTimers();
});

/** The paragraph, with footnotes in brackets and comments in braces behind their words. */
function written(): string {
  const line = (pane.editor!.getJSON() as DocNode).content![0]!.content ?? [];
  return line.map((n) => (n.type === 'footnote' ? `[${n.attrs!.text}]` : n.text + (n.marks ?? []).map((m) => `{${m.attrs!.text}}`).join(''))).join('');
}

/** What the editor makes of a click. Nothing has a place on a simulated page, so it is told where. */
function click(inside: number, pos = inside) {
  const { view } = pane.editor!;
  const { node: dom, offset } = view.domAtPos(pos);
  const event = { target: dom.nodeType === 3 ? dom.parentElement : dom.childNodes[offset] } as unknown as MouseEvent;
  const node = view.state.doc.nodeAt(inside)!;
  if (!view.someProp('handleClickOn', (handle) => handle(view, pos, node, inside, event, true))) {
    view.someProp('handleClick', (handle) => handle(view, pos, event));
  }
  flushSync();
}

const press = (key: string, more: KeyboardEventInit = {}) => {
  document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...more }));
  flushSync();
};
const comment = (from: number, to: number) => {
  pane.editor!.view.focus();
  pane.editor!.commands.setTextSelection({ from, to });
  press('m', { code: 'KeyM', ctrlKey: true, altKey: true });
};

const field = () => document.querySelector<HTMLTextAreaElement>('.note textarea');
/** Types where the caret is, which has to be the field. */
function write(words: string) {
  expect(document.activeElement).toBe(field());
  field()!.value = words;
  field()!.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

describe('a comment', () => {
  it('is written beside its words, which stay', () => {
    open(text('She counted the lamps.'));
    comment(5, 12);
    write('Which lamps?');
    expect(written()).toBe('She counted{Which lamps?} the lamps.');
    // What is typed next must not take the place of the words.
    press('Escape');
    expect(field()).toBeNull();
    expect(pane.editor!.state.selection).toMatchObject({ from: 12, to: 12 });
  });

  it('opens with its own words, straight from another one too', () => {
    open(text('She '), text('read', 'First.'), text(' and '), text('burned', 'Second.'), text(' it.'));
    click(6);
    expect(field()!.value).toBe('First.');
    // The words may have been clicked to change them, so the caret stays there.
    expect(document.activeElement).not.toBe(field());
    click(15);
    expect(field()!.value).toBe('Second.');
    field()!.focus();
    write('Second, changed.');
    expect(written()).toBe('She read{First.} and burned{Second, changed.} it.');
  });

  it('can be the second one on the same words', () => {
    open(text('She '), text('read', 'First.'), text(' it.'));
    comment(5, 9);
    expect(field()!.value).toBe('');
    write('Second.');
    expect(written()).toBe('She read{First.}{Second.} it.');
  });

  it('goes if it is left empty, but not while the writer is in another window', () => {
    open(text('She counted the lamps.'));
    comment(5, 12);
    field()!.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(written()).toBe('She counted{} the lamps.');
    field()!.blur();
    flushSync();
    expect(field()).toBeNull();
    expect(written()).toBe('She counted the lamps.');
  });
});

describe('a footnote', () => {
  it('opens on either side of its number', () => {
    open(text('At six'), footnote('A'), text(' and nine'), footnote('B'), text('.'));
    for (const side of [0, 1]) {
      click(7, 7 + side);
      expect(field()!.value).toBe('A');
      click(17, 17 + side);
      expect(field()!.value).toBe('B');
    }
    write('B, changed');
    expect(written()).toBe('At six[A] and nine[B, changed].');
  });

  it('is undone in one step, however long it took to write', () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    open(text('She read it.'), footnote('Old.'));
    click(13);
    for (const words of ['A', 'A new', 'A new one.']) {
      vi.advanceTimersByTime(2000);
      write(words);
    }
    press('Escape');
    expect(written()).toBe('She read it.[A new one.]');
    pane.editor!.commands.undo();
    expect(written()).toBe('She read it.[Old.]');
  });

  it('goes if it is left empty, and nothing beside it', () => {
    open(text('At six'), footnote('A'), footnote('B'), text('.'));
    click(7);
    write('');
    press('Escape');
    expect(written()).toBe('At six[B].');
  });
});
