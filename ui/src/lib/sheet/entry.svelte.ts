/** Typing into a cell, in the grid or in the bar above it. */
import { isCell, span, type Position, type Range } from './address';
import { reach, typeText } from './edits';
import { isFormula } from './lexer';
import { edge, step, type Direction, type Selection } from './selection';
import { mentioned, nameOf, takesReference, toggleFixed } from './typing';
import type { SheetView } from './view.svelte';

/** The text field that has the caret. The component provides it. */
export interface Field {
  readonly selectionStart: number;
  readonly selectionEnd: number;
  blur?(): void;
}

/** The reference that pointing at cells put into the formula last. */
interface Pointed extends Pick<Selection, 'anchor' | 'head' | 'whole'> {
  start: number;
  end: number;
}

export class Entry {
  #view: SheetView;
  /** The cell that is written to, or null. */
  cell = $state.raw<Position | null>(null);
  text = $state('');
  /** Begun by typing over a cell: arrow keys finish it instead of moving the caret. */
  quick = $state(false);
  pointed = $state.raw<Pointed | null>(null);
  /** Where the caret belongs after the text was changed from here. A new object each time. */
  caret = $state.raw<{ at: number } | null>(null);
  field: Field | null = null;
  /** An input method is still putting a word together. */
  composing = false;
  /** Unfinished text may have been stored, so how it ends has to be stored too. */
  #reported = false;

  constructor(view: SheetView) {
    this.#view = view;
  }

  get open(): boolean {
    return this.cell !== null;
  }

  /** Cells the formula mentions, for outlining them. */
  readonly mentioned: Range[] = $derived(this.cell ? mentioned(this.text) : []);

  /** Half a formula isn't worth keeping, but half a sentence is. */
  get unsaved(): (Position & { text: string }) | null {
    if (!this.cell || isFormula(this.text) || this.text === '=') return null;
    return { ...this.cell, text: this.text };
  }

  /** Starts writing, over the cell or with what it holds. */
  begin(text: string | null, quick: boolean): boolean {
    const view = this.#view;
    if (view.readonly || this.open) return false;
    const { active } = view.selection;
    this.cell = active;
    this.text = text ?? view.sheet.text(active.row, active.col);
    this.quick = quick;
    this.pointed = null;
    this.caret = text === null ? { at: this.text.length } : null;
    view.reveal(active);
    return true;
  }

  /** The field holds this text now. */
  write(text: string): void {
    this.text = text;
    this.pointed = null;
    if (!this.unsaved && !this.#reported) return;
    this.#reported = true;
    this.#view.report();
  }

  #put(text: string, caret: number): void {
    this.write(text);
    this.caret = { at: caret };
  }

  /** Puts something where the caret is, like a line break. */
  insert(text: string): void {
    const { selectionStart: start, selectionEnd: end } = this.#selection();
    this.#put(this.text.slice(0, start) + text + this.text.slice(end), start + text.length);
  }

  #selection(): Field {
    return this.field ?? { selectionStart: this.text.length, selectionEnd: this.text.length };
  }

  cancel(): void {
    if (this.#close()) this.#view.report();
  }

  /** Says whether anything of the entry was reported before. */
  #close(): boolean {
    const reported = this.#reported;
    this.cell = null;
    this.text = '';
    this.pointed = null;
    this.caret = null;
    this.#reported = false;
    return reported;
  }

  /** Keeps what was typed, together with what an input method still holds. */
  finish(): void {
    // It hands that over when the field loses the focus.
    if (this.composing) this.field?.blur?.();
    this.commit();
  }

  /** Keeps what was typed, in all selected cells if `everywhere` is set. */
  commit(everywhere = false): void {
    const view = this.#view;
    const { cell, text } = this;
    if (!cell) return;
    const reported = this.#close();
    const range = everywhere ? reach(view.sheet, view.range, view.selection.whole) : span(cell, cell);
    const same = isCell(range) && text === view.sheet.text(cell.row, cell.col);
    const changed = !same && view.change((draft) => typeText(draft, range, text, cell));
    if (!changed && reported) view.report();
  }

  /** Whether a click on a cell now means that cell and not the end of the entry. */
  get points(): boolean {
    return this.open && (this.pointed !== null || takesReference(this.text, this.#selection().selectionStart));
  }

  /** Puts the name of cells into the formula, in place of the one that was pointed at just before. */
  point(target: Pick<Selection, 'anchor' | 'head' | 'whole'>): void {
    const { selectionStart, selectionEnd } = this.#selection();
    const [start, end] = this.pointed ? [this.pointed.start, this.pointed.end] : [selectionStart, selectionEnd];
    const name = nameOf(target);
    this.#put(this.text.slice(0, start) + name + this.text.slice(end), start + name.length);
    this.pointed = { ...target, start, end: start + name.length };
  }

  /** Arrow keys point as well, starting from the cell that is written to. */
  pointWith(direction: Direction, { extend = false, jump = false } = {}): void {
    const view = this.#view;
    const from = this.pointed?.head ?? this.cell!;
    const head = jump ? edge(from, direction, view.ground) : step(from, direction, view.ground);
    this.point({ anchor: extend && this.pointed ? this.pointed.anchor : head, head, whole: null });
    view.reveal(head);
  }

  toggleFixed(): void {
    const next = toggleFixed(this.text, this.#selection().selectionStart);
    if (next) this.#put(next.text, next.caret);
  }
}
