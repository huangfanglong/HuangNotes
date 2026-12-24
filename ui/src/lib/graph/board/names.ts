/** How notes are called on maps. */
import type { Kind } from '../../types';

export function nameOf(note: { title: string; locked?: boolean }): string {
  return note.locked ? 'Protected note' : note.title || 'Untitled';
}

export const KINDS: Record<Kind, string> = {
  root: '',
  text: 'Text',
  book: 'Book',
  sheet: 'Spreadsheet',
  mindmap: 'Mind map',
  sketch: 'Sketch',
  map: 'Relation map',
};
