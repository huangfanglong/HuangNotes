/** Exports of notes that the interface knows better than the core. */
import { call, saveText } from './api';
import { sessions } from './state/session.svelte';
import { attempt, toasts } from './state/toasts.svelte';
import type { Kind, Note } from './types';

/** What a note of this kind becomes, for the menu. Text and books have a dialog of their own. */
export const EXPORTS: Partial<Record<Kind, string>> = { sheet: 'Export as CSV', mindmap: 'Export as a picture' };

export async function exportDrawn(id: string): Promise<void> {
  await sessions.flushAll();
  await attempt(async () => {
    const { kind, title, content } = await call<Note>('note.get', { id });
    if (!content) return;
    // Characters that Windows doesn't allow in names.
    const name = title.replace(/[\\/:*?"<>|]+/g, ' ').trim() || 'Untitled';
    // Without the mark at the start Excel takes the text for something other than UTF-8.
    if (kind === 'sheet') saveText(`${name}.csv`, 'text/csv', `\ufeff${(await import('./sheet/preview')).sheetToCsv(content)}`);
    else saveText(`${name}.svg`, 'image/svg+xml', (await import('./mindmap/preview')).mindmapPreview(content));
    toasts.show('Exported.');
  });
}
