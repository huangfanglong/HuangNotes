import { call } from '../../api';
import { noteIcon } from '../../icons';
import type { Found } from '../../types';

/** A line in a Picker. */
export interface Choice {
  id: string;
  title: string;
  detail?: string;
  icon: string | null;
  /** Chosen before, so choosing it again does nothing new. */
  taken?: boolean;
}

/** Notes by title, or the last edited ones while nothing is typed. */
export async function findNotes(text: string): Promise<Choice[]> {
  const found = await call<Found[]>('search.titles', { query: text, limit: 40 });
  return found
    .filter((note) => note.title)
    .map((note) => ({
      id: note.id,
      title: note.title,
      detail: note.path.map((above) => above.title || 'Protected note').join(' / '),
      icon: noteIcon(note) ?? 'file-text',
    }));
}
