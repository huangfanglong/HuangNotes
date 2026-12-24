/** What the keys do, as people know it from Excel. */
import * as commands from './commands';
import type { Direction } from './selection';
import type { SheetView } from './view.svelte';

export type Key = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

const ARROWS: Record<string, Direction> = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' };

/** Handles a key and says whether it did. What it leaves goes to the text field, and on to the app. */
export function press(view: SheetView, event: Key): boolean {
  return view.entry.open ? whileTyping(view, event) : onGrid(view, event);
}

function whileTyping(view: SheetView, event: Key): boolean {
  const { entry } = view;
  const { key, shiftKey: shift, altKey: alt } = event;
  const mod = event.ctrlKey || event.metaKey;
  switch (key) {
    case 'Escape':
      entry.cancel();
      return true;
    case 'Enter':
      if (alt) entry.insert('\n');
      else if (mod) entry.commit(true);
      else {
        entry.commit();
        view.advance('row', shift);
      }
      return true;
    case 'Tab':
      if (mod || alt) return false;
      entry.commit();
      view.advance('col', shift);
      return true;
    case 'F2':
      entry.quick = !entry.quick;
      return true;
    case 'F4':
      entry.toggleFixed();
      return true;
  }
  if (mod && !alt && !shift && key.toLowerCase() === 'b') {
    commands.toggleBold(view);
    return true;
  }
  if (!entry.quick || alt) return false;
  const arrow = ARROWS[key];
  if (arrow && entry.points) {
    entry.pointWith(arrow, { extend: shift, jump: mod });
    return true;
  }
  // Vietnamese input methods select with Shift+Left what they are about to replace.
  if (shift || !(arrow || /^(Home|End|Page(Up|Down))$/.test(key))) return false;
  entry.commit();
  return onGrid(view, event);
}

function onGrid(view: SheetView, event: Key): boolean {
  const { shiftKey: shift, altKey: alt } = event;
  const mod = event.ctrlKey || event.metaKey;
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  const arrow = ARROWS[key];
  if (arrow) {
    // Alt with an arrow goes back to the note before.
    if (alt) return false;
    view.go(arrow, { extend: shift, jump: mod });
    return true;
  }
  if (mod) return !alt && withControl(view, key, shift);
  switch (key) {
    case 'Enter':
      if (alt) return false;
      view.advance('row', shift);
      return true;
    case 'Tab':
      // Escape lets go of Tab, so that the keyboard can leave the sheet.
      if (alt || view.released) return false;
      view.advance('col', shift);
      return true;
    case 'Escape':
      view.released = !view.cut;
      if (view.released) return false;
      view.cut = null;
      return true;
    case 'Home':
    case 'End':
      view.goToEnd(key === 'End', false, shift);
      return true;
    case 'PageUp':
    case 'PageDown':
      if (alt) view.page(key === 'PageUp' ? 'left' : 'right', shift);
      else view.page(key === 'PageUp' ? 'up' : 'down', shift);
      return true;
    case ' ':
      if (!shift) return false;
      view.selectWhole(view.selection.whole === 'columns' ? 'all' : 'rows');
      return true;
  }
  if (view.readonly) return false;
  switch (key) {
    case 'F2':
      view.entry.begin(null, false);
      return true;
    case 'Delete':
    case 'Backspace':
      commands.clear(view);
      return true;
  }
  return false;
}

function withControl(view: SheetView, key: string, shift: boolean): boolean {
  switch (key) {
    case 'a':
      view.selectAll();
      return true;
    case ' ':
      view.selectWhole(view.selection.whole === 'rows' ? 'all' : 'columns');
      return true;
    case 'Home':
    case 'End':
      view.goToEnd(key === 'End', true, shift);
      return true;
  }
  if (view.readonly) return false;
  switch (key) {
    case 'z':
      if (shift) view.redo();
      else view.undo();
      return true;
    case 'y':
      view.redo();
      return true;
    case 'b':
      if (shift) return false;
      commands.toggleBold(view);
      return true;
    case 'd':
    case 'r':
      // Ctrl+Shift+R replaces in the whole book.
      if (shift) return false;
      commands.fillFrom(view, key === 'd' ? 'row' : 'col');
      return true;
    case ';':
      commands.typeToday(view);
      return true;
  }
  return false;
}
