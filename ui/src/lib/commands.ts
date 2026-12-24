/** What the writer can do from the keyboard and the switcher. */
import { call } from './api';
import { library } from './state/library.svelte';
import { sessions } from './state/session.svelte';
import { settings } from './state/settings.svelte';
import { attempt, toasts } from './state/toasts.svelte';
import { workspace } from './state/workspace.svelte';
import type { Kind } from './types';
import { ask } from './ui/dialogs.svelte';

export interface Command {
  label: string;
  icon: string;
  shortcut?: string;
  /** Other words people may look for. */
  words?: string;
  when?: () => boolean;
  run: () => unknown;
}

/** Where a new note goes: next to a page of text, inside anything that holds notes. */
function target(): { parent: string; after?: string } {
  const id = workspace.noteId;
  if (!id) return { parent: settings.all.shelf };
  const session = sessions.get(id);
  if (session?.note?.kind === 'book') return { parent: id };
  const parent = workspace.selected?.split('/').at(-2) ?? session?.note?.places[0]?.at(-1)?.id;
  return { parent: parent ?? 'root', after: id };
}

const make = (kind: Kind) => () => {
  const { parent, after } = kind === 'book' ? { parent: 'root', after: undefined } : target();
  return attempt(() => workspace.create(parent, kind, after));
};

const inBook = () => workspace.book !== null;
const onNote = () => workspace.pane.view.name === 'note';

export async function newInside(): Promise<void> {
  await attempt(() => workspace.create(workspace.noteId ?? settings.all.shelf));
}

/** Stores the text as it is now under a name of its own. */
async function keepVersion(): Promise<void> {
  const id = workspace.noteId;
  if (!id) return;
  await sessions.get(id)?.flush();
  await attempt(async () => {
    await call('history.keep', { id });
    toasts.show('Version kept.', {
      label: 'Name it',
      run: () => {
        settings.set('aside', true);
        settings.set('asideTab', 'history');
      },
    });
  });
}

/** What is still unsaved has to be encrypted before the key goes. */
export async function lockNotes(): Promise<void> {
  await sessions.flushAll();
  await attempt(() => call('protect.lock'));
}

export function toggleFocus(): void {
  workspace.focus = !workspace.focus;
}

export const commands: Command[] = [
  { label: 'New note', icon: 'note-pencil', shortcut: 'Mod+N', words: 'chapter scene create', run: make('text') },
  { label: 'New note inside this one', icon: 'plus', shortcut: 'Mod+Shift+N', words: 'child scene', run: newInside },
  { label: 'New book', icon: 'book', words: 'novel manuscript create', run: () => ask.newBook() },
  { label: 'New spreadsheet', icon: 'table', run: make('sheet') },
  { label: 'New mind map', icon: 'tree-structure', run: make('mindmap') },
  { label: 'New sketch', icon: 'scribble-loop', words: 'drawing diagram', run: make('sketch') },
  { label: 'New relation map', icon: 'graph', words: 'characters connections', run: make('map') },
  { label: 'Import a manuscript or notes', icon: 'download-simple', words: 'word docx epub markdown', run: () => ask.importFiles() },
  { label: 'Go to a note', icon: 'magnifying-glass', shortcut: 'Mod+K', run: () => (workspace.switcher = true) },
  { label: 'Search all text', icon: 'magnifying-glass', shortcut: 'Mod+Shift+F', words: 'find', run: () => ask.search() },
  {
    label: 'Find and replace in this book',
    icon: 'arrows-clockwise',
    shortcut: 'Mod+Shift+R',
    words: 'rename character',
    when: inBook,
    run: () => workspace.show({ name: 'find', id: workspace.book!.id }),
  },
  { label: 'Read this book', icon: 'book-open-text', shortcut: 'Mod+Shift+E', words: 'preview', when: inBook, run: () => workspace.show({ name: 'read', id: workspace.book!.id }) },
  { label: 'Export this book', icon: 'export', words: 'epub word pdf print', when: inBook, run: () => ask.exportNote(workspace.book!.id) },
  { label: 'Only the page', icon: 'corners-out', shortcut: 'F11', words: 'focus full screen distraction', when: onNote, run: toggleFocus },
  { label: 'Dim other paragraphs', icon: 'article', words: 'focus', run: () => settings.set('dim', !settings.all.dim) },
  { label: 'Hold the line in place', icon: 'arrows-in-line-vertical', words: 'typewriter', run: () => settings.set('typewriter', !settings.all.typewriter) },
  { label: 'Keep a version', icon: 'clock-counter-clockwise', shortcut: 'Mod+S', words: 'save history snapshot', when: onNote, run: keepVersion },
  { label: 'Show connections', icon: 'graph', words: 'graph relations links', when: onNote, run: () => workspace.show({ name: 'graph', id: workspace.noteId! }) },
  { label: 'Side panel', icon: 'sidebar-simple', shortcut: 'Mod+Alt+B', words: 'details history links comments', run: () => settings.set('aside', !settings.all.aside) },
  { label: 'Tree', icon: 'sidebar-simple', shortcut: 'Mod+B', words: 'sidebar', when: () => !document.activeElement?.closest('.ProseMirror'), run: () => settings.set('sidebar', !settings.all.sidebar) },
  { label: 'Back', icon: 'arrow-left', shortcut: 'Alt+ArrowLeft', run: () => workspace.pane.step('back') },
  { label: 'Forward', icon: 'arrow-right', shortcut: 'Alt+ArrowRight', run: () => workspace.pane.step('forward') },
  { label: 'Sync now', icon: 'arrows-clockwise', when: () => library.remotes.length > 0, run: () => attempt(() => call('sync.now')) },
  { label: 'Lock protected notes', icon: 'lock-simple', when: () => library.protection === 'unlocked', run: lockNotes },
  { label: 'Unlock protected notes', icon: 'lock-simple-open', when: () => library.protection === 'locked', run: () => ask.unlock() },
  { label: 'Trash', icon: 'trash', run: () => workspace.show({ name: 'trash' }) },
  { label: 'Settings', icon: 'gear-six', shortcut: 'Mod+,', words: 'preferences sync telegram proton fonts', run: () => workspace.show({ name: 'settings' }) },
];
