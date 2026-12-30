/** What can be done from the keyboard, the bar at the side and the switcher. */
import { call } from './api';
import { library } from './state/library.svelte';
import { sessions } from './state/session.svelte';
import { settings } from './state/settings.svelte';
import { theme } from './state/theme.svelte';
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

/** Where a new note goes: into a note that holds others, otherwise next to it. */
function target(): { parent: string; after?: string } {
  const id = workspace.noteId;
  if (!id) return { parent: library.shelf };
  const session = sessions.get(id);
  // After a chapter comes the next one, even if it has scenes.
  if (session?.note?.kind === 'book' || (!session?.chapter && library.find(id)?.hasChildren)) return { parent: id };
  const parent = workspace.selected?.split('/').at(-2) ?? session?.note?.places[0]?.at(-1)?.id;
  return { parent: parent ?? 'root', after: id };
}

const make = (kind: Kind) => () => {
  const { parent, after } = target();
  return attempt(() => workspace.create(parent, kind, after));
};

const inBook = () => workspace.book !== null;
const onNote = () => workspace.pane.view.name === 'note';
const onText = () => onNote() && sessions.get(workspace.noteId!)?.note?.kind === 'text';

async function newInside(): Promise<void> {
  await attempt(() => workspace.create(workspace.noteId ?? library.shelf));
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
  const [first] = sessions.waiting;
  await attempt(async () => {
    await call('protect.lock');
    if (!first) return;
    const name = first.title ? `“${first.title}”` : 'A note without a title';
    toasts.show(`${name} isn't saved yet. ${first.failed ?? ''} It will be once you unlock your notes again.`);
  });
}

export const actions = {
  newNote: { label: 'New note', icon: 'note-pencil', shortcut: 'Mod+N', words: 'create page chapter scene', run: make('text') },
  newInside: { label: 'New note inside this one', icon: 'plus', shortcut: 'Mod+Shift+N', words: 'child create', run: newInside },
  newSheet: { label: 'New spreadsheet', icon: 'table', words: 'table create', run: make('sheet') },
  newMindmap: { label: 'New mind map', icon: 'tree-structure', words: 'create', run: make('mindmap') },
  newSketch: { label: 'New sketch', icon: 'scribble-loop', words: 'drawing diagram create', run: make('sketch') },
  newMap: { label: 'New relation map', icon: 'graph', words: 'connections characters create', run: make('map') },
  newBook: { label: 'New book', icon: 'book', words: 'novel manuscript create', run: () => ask.newBook() },
  importFiles: { label: 'Import', icon: 'download-simple', words: 'files word docx epub markdown html manuscript', run: () => ask.importFiles() },
  goTo: { label: 'Go to a note', icon: 'paper-plane-tilt', shortcut: 'Mod+K', words: 'open jump', run: () => (workspace.switcher = true) },
  search: { label: 'Search all text', icon: 'magnifying-glass', shortcut: 'Mod+Shift+F', words: 'find', run: () => ask.search() },
  recent: { label: 'Recent notes', icon: 'clock', words: 'start home last edited', run: () => workspace.visit({ name: 'recent' }) },
  // Browsers keep the usual keys for their own tabs.
  newTab: { label: 'New tab', icon: 'tabs', run: () => workspace.add() },
  closeTab: { label: 'Close this tab', icon: 'x', run: () => workspace.shut() },
  reopenTab: { label: 'Open the closed tab again', icon: 'arrow-u-up-left', when: () => workspace.reopens, run: () => workspace.reopen() },
  nextTab: { label: 'Next tab', icon: 'arrow-right', when: () => workspace.tabs.length > 1, run: () => workspace.cycle(1) },
  lastTab: { label: 'Previous tab', icon: 'arrow-left', when: () => workspace.tabs.length > 1, run: () => workspace.cycle(-1) },
  back: { label: 'Back', icon: 'arrow-left', shortcut: 'Alt+ArrowLeft', run: () => workspace.pane.step('back') },
  forward: { label: 'Forward', icon: 'arrow-right', shortcut: 'Alt+ArrowRight', run: () => workspace.pane.step('forward') },
  replace: {
    label: 'Find and replace in this book',
    icon: 'arrows-clockwise',
    shortcut: 'Mod+Shift+R',
    words: 'rename character',
    when: inBook,
    run: () => workspace.show({ name: 'find', id: workspace.book!.id }),
  },
  read: { label: 'Read this book', icon: 'book-open-text', shortcut: 'Mod+Shift+E', words: 'preview', when: inBook, run: () => workspace.show({ name: 'read', id: workspace.book!.id }) },
  exportBook: { label: 'Export this book', icon: 'export', words: 'epub word pdf print', when: inBook, run: () => ask.exportNote(workspace.book!.id) },
  exportNote: { label: 'Export this note', icon: 'export', words: 'word markdown html pdf print', when: onText, run: () => ask.exportNote(workspace.noteId!) },
  connections: { label: 'Show connections', icon: 'graph', words: 'map graph relations links', when: onNote, run: () => workspace.show({ name: 'graph', id: workspace.noteId! }) },
  keep: { label: 'Keep a version', icon: 'clock-counter-clockwise', shortcut: 'Mod+S', words: 'save history snapshot', when: onNote, run: keepVersion },
  text: {
    label: 'Typeface, size and page width of this note',
    icon: 'text-aa',
    words: 'font text look wide full lines spacing paragraphs',
    when: () => !workspace.focus && (onText() || (onNote() && sessions.get(workspace.noteId!)?.note?.kind === 'book')),
    // The list this was chosen from closes first.
    run: () => requestAnimationFrame(() => document.getElementById(`text-${workspace.pane.number}`)?.showPopover()),
  },
  focus: { label: 'Focus mode', icon: 'corners-out', shortcut: 'F11', words: 'only the page full screen distraction', when: onNote, run: () => (workspace.focus = !workspace.focus) },
  dim: { label: 'Dim other paragraphs', icon: 'article', words: 'focus', run: () => settings.set('dim', !settings.all.dim) },
  typewriter: { label: 'Typewriter scrolling', icon: 'arrows-in-line-vertical', words: 'hold the line in place', run: () => settings.set('typewriter', !settings.all.typewriter) },
  tree: {
    label: 'Show or hide the tree',
    icon: 'sidebar-simple',
    shortcut: 'Mod+B',
    words: 'sidebar',
    when: () => !document.activeElement?.closest('.ProseMirror'),
    run: () => settings.set('sidebar', !settings.all.sidebar),
  },
  aside: { label: 'Show or hide the side panel', icon: 'info', shortcut: 'Mod+Alt+B', words: 'details history links comments', run: () => settings.set('aside', !settings.all.aside) },
  dark: { label: 'Dark mode', icon: 'moon', words: 'theme night colours', when: () => !theme.dark, run: () => theme.toggle() },
  light: { label: 'Light mode', icon: 'sun', words: 'theme day colours', when: () => theme.dark, run: () => theme.toggle() },
  sync: { label: 'Sync now', icon: 'arrows-clockwise', when: () => library.remotes.length > 0, run: () => attempt(() => call('sync.now')) },
  lock: { label: 'Lock protected notes', icon: 'lock-simple', when: () => library.protection === 'unlocked', run: lockNotes },
  unlock: { label: 'Unlock protected notes', icon: 'lock-simple-open', when: () => library.protection === 'locked', run: () => ask.unlock() },
  trash: { label: 'Trash', icon: 'trash', run: () => workspace.visit({ name: 'trash' }) },
  settings: { label: 'Settings', icon: 'gear-six', shortcut: 'Mod+,', words: 'preferences sync telegram proton fonts', run: () => workspace.visit({ name: 'settings' }) },
} satisfies Record<string, Command>;

export const commands: Command[] = Object.values(actions);
