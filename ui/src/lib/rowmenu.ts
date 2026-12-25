/** Everything that can be done with a note from the tree. */
import { call } from './api';
import { EXPORTS, exportDrawn } from './export';
import { CLOTHS, clothOf } from './state/settings.svelte';
import { library } from './state/library.svelte';
import { attempt, toasts } from './state/toasts.svelte';
import { workspace } from './state/workspace.svelte';
import type { Kind, Row } from './types';
import { ask } from './ui/dialogs.svelte';
import type { MenuEntry } from './ui/menu.svelte';
import { STATUSES } from './ui/StatusMark.svelte';
import { plural } from './words';

const KINDS: { kind: Kind; label: string; icon: string }[] = [
  { kind: 'text', label: 'Note', icon: 'note-pencil' },
  { kind: 'sheet', label: 'Spreadsheet', icon: 'table' },
  { kind: 'mindmap', label: 'Mind map', icon: 'tree-structure' },
  { kind: 'sketch', label: 'Sketch', icon: 'scribble-loop' },
  { kind: 'map', label: 'Relation map', icon: 'graph' },
];

/** The kinds of notes to choose from. There are no books inside a book. */
export function kindsMenu(parent: string, after: string | undefined, inBook: boolean): MenuEntry[] {
  const kinds: MenuEntry[] = KINDS.map(({ kind, label, icon }) => ({
    label,
    icon,
    run: () => attempt(() => workspace.create(parent, kind, after)),
  }));
  return inBook ? kinds : [...kinds, { label: 'Book', icon: 'book', run: () => ask.newBook(parent, after) }];
}

/** What can go inside the note on this line of the tree. */
export function insideMenu(row: Row, key: string): MenuEntry[] {
  return kindsMenu(row.id, undefined, row.kind === 'book' || library.inBook(key));
}

/** What can be added to the tree as it is shown, with all notes or only one branch. */
export function addMenu(): MenuEntry[] {
  const { shelf, top } = library;
  return [
    { heading: top ? `New in “${top.locked ? 'Protected note' : top.title || 'Untitled'}”` : 'New' },
    ...kindsMenu(shelf, undefined, library.inBook(`${shelf}/`)),
    'line',
    { label: 'Import', icon: 'download-simple', run: () => ask.importFiles(shelf) },
  ];
}

export async function removeRow(row: Row): Promise<void> {
  await attempt(async () => {
    const { trashed, inside } = await workspace.remove(row);
    const title = row.title || 'The note';
    const undo = trashed
      ? () => call('trash.restore', { id: row.id })
      : () => call('note.place', { id: row.id, parent: row.parent });
    const text = !trashed
      ? `“${title}” was taken out here. It stays in its other places.`
      : inside
        ? `“${title}” and ${plural(inside, 'note')} inside it are in the trash.`
        : `“${title}” is in the trash.`;
    toasts.show(text, { label: 'Undo', run: () => attempt(undo) });
  });
}

export async function protectRow(row: Pick<Row, 'id' | 'protected' | 'hasChildren'>): Promise<void> {
  const apply = () =>
    attempt(async () => {
      await call('protect.note', { id: row.id, on: !row.protected, inside: row.hasChildren });
      if (!row.protected) toasts.show('Encrypted. It opens with your password for protected notes.');
    });
  if (library.protection === 'unlocked') await apply();
  else ask.unlock(apply);
}

export function rowMenu(row: Row, key: string, rename: () => void): MenuEntry[] {
  const meta = (changes: Parameters<typeof library.setMeta>[1]) => () => attempt(() => library.setMeta(row.id, changes));
  const book = row.kind === 'book';
  const inBook = library.inBook(key);
  const top = library.shelf === row.id;
  const prose = row.kind === 'text';
  return [
    { label: 'New inside', icon: 'plus', items: insideMenu(row, key) },
    { label: 'New below', icon: 'arrows-in-line-vertical', items: kindsMenu(row.parent, row.id, inBook) },
    'line',
    { label: 'Open in a new tab', icon: 'tabs', run: () => workspace.open(row.id, { where: 'tab', key }) },
    { label: 'Open beside', icon: 'square-split-horizontal', run: () => workspace.open(row.id, { where: 'beside', key }) },
    'line',
    { label: 'Rename', icon: 'pencil-simple', shortcut: 'F2', disabled: row.locked, run: rename },
    {
      label: 'Icon',
      icon: 'selection-all',
      run: () => ask.icon(row.icon, (icon) => meta({ icon })()),
    },
    ...(prose && (inBook || row.status)
      ? [
          {
            label: 'Status',
            icon: 'flag',
            items: [
              ...STATUSES.map(({ value, label }) => ({ label, checked: row.status === value, run: meta({ status: value }) })),
              { label: 'No status', checked: !row.status, run: meta({ status: null }) },
            ],
          },
        ]
      : []),
    ...(book
      ? [
          {
            label: 'Cover',
            icon: 'palette',
            items: Object.entries(CLOTHS).map(([cloth, label]) => ({ label, checked: clothOf(row.color) === cloth, run: meta({ color: cloth }) })),
          },
        ]
      : []),
    ...(inBook
      ? [
          {
            label: row.outside ? 'Take into the manuscript' : 'Keep out of the manuscript',
            icon: row.outside ? 'eye' : 'eye-slash',
            run: meta({ include: row.outside ? null : false }),
          },
        ]
      : []),
    ...(row.hasChildren
      ? [
          {
            label: top ? 'Show the whole tree' : 'Show only this branch',
            icon: 'crosshair-simple',
            run: () => attempt(() => library.narrow(top ? 'root' : row.id)),
          },
        ]
      : []),
    'line',
    {
      label: 'Move to',
      icon: 'arrow-right',
      run: () =>
        ask.pick(`Move “${row.title || 'Untitled'}”`, 'Move here', [row.id], (to) =>
          attempt(() => call('note.move', { id: row.id, from: row.parent, to })),
        ),
    },
    {
      label: 'Also show it in',
      icon: 'copy-simple',
      run: () =>
        ask.pick(`Show “${row.title || 'Untitled'}” in a second place`, 'Show it here', [row.id], (parent) =>
          attempt(() => call('note.place', { id: row.id, parent })),
        ),
    },
    { label: 'Duplicate', icon: 'copy', disabled: row.locked, run: () => attempt(() => call('note.duplicate', { id: row.id, parent: row.parent })) },
    { label: 'Import into it', icon: 'download-simple', run: () => ask.importFiles(row.id) },
    ...(prose || book
      ? [{ label: 'Export', icon: 'export', disabled: row.locked, run: () => ask.exportNote(row.id) }]
      : EXPORTS[row.kind]
        ? [{ label: EXPORTS[row.kind]!, icon: 'export', disabled: row.locked, run: () => exportDrawn(row.id) }]
        : []),
    {
      label: row.protected ? 'Remove protection' : 'Protect with password',
      icon: row.protected ? 'lock-simple-open' : 'lock-simple',
      run: () => protectRow(row),
    },
    'line',
    {
      label: row.places > 1 ? 'Take it out here' : 'Move to trash',
      icon: 'trash',
      danger: true,
      shortcut: 'Delete',
      run: () => removeRow(row),
    },
  ];
}
