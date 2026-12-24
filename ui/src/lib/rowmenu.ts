/** Everything that can be done with a note from the tree. */
import { call } from './api';
import { EXPORTS, exportDrawn } from './export';
import { CLOTHS, clothOf, settings } from './state/settings.svelte';
import { library } from './state/library.svelte';
import { attempt, toasts } from './state/toasts.svelte';
import { workspace } from './state/workspace.svelte';
import type { Kind, Row } from './types';
import { ask } from './ui/dialogs.svelte';
import type { MenuEntry } from './ui/menu.svelte';
import { STATUSES } from './ui/StatusMark.svelte';
import { plural } from './words';

const KINDS: { kind: Kind; label: string; icon: string }[] = [
  { kind: 'text', label: 'Text', icon: 'note-pencil' },
  { kind: 'sheet', label: 'Spreadsheet', icon: 'table' },
  { kind: 'mindmap', label: 'Mind map', icon: 'tree-structure' },
  { kind: 'sketch', label: 'Sketch', icon: 'scribble-loop' },
  { kind: 'map', label: 'Relation map', icon: 'graph' },
];

export function kindsMenu(parent: string, after?: string): MenuEntry[] {
  return KINDS.map(({ kind, label, icon }) => ({
    label,
    icon,
    run: () => attempt(() => workspace.create(parent, kind, after)),
  }));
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
  const hidden = settings.all.shelf === row.id;
  const prose = row.kind === 'text';
  return [
    { label: 'Open beside', icon: 'square-split-horizontal', run: () => workspace.open(row.id, { beside: true, key }) },
    { label: 'New inside', icon: 'plus', items: kindsMenu(row.id) },
    { label: 'New below', icon: 'arrows-in-line-vertical', items: kindsMenu(row.parent, row.id) },
    'line',
    { label: 'Rename', icon: 'pencil-simple', shortcut: 'F2', disabled: row.locked, run: rename },
    {
      label: 'Icon',
      icon: 'selection-all',
      run: () => ask.icon(row.icon, (icon) => meta({ icon })()),
    },
    ...(prose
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
          {
            label: hidden ? 'Show all notes' : 'Show only this book',
            icon: 'books',
            run: async () => {
              const next = hidden ? 'root' : row.id;
              await library.load([next]);
              settings.set('shelf', next);
            },
          },
        ]
      : [
          {
            label: row.outside ? 'Take into the manuscript' : 'Keep out of the manuscript',
            icon: row.outside ? 'eye' : 'eye-slash',
            run: meta({ include: row.outside ? null : false }),
          },
        ]),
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
